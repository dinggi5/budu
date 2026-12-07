// 표시 통화(KRW · USD) — 잔액 옆의 «≈ ₩…» 보조 표시.
//
// 고른 통화와 시세는 백엔드(`rates.rs`)가 준다. 시세가 없으면(테스트넷·시세 서버 실패) 보조 표시만
// 사라지고 잔액·결제는 그대로다. 어림값이라 승인·송금 확인 창에는 쓰지 않는다 — 그 창은 정확한 토큰 금액만 보인다.
//
// 창마다 모듈 저장소 하나. 보는 컴포넌트가 있고 **창이 보이는 동안만** 5분마다 다시 읽고, 다른 창이 통화를 바꾸거나
// 이 창이 앞으로 돌아오면 바로 다시 읽는다(`lib/sync`). 숨은 창(메뉴바 팝오버)은 시세를 묻지 않는다.

import { useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useChain } from "./chain";
import { notifySync, onSync } from "./sync";

export type Currency = "KRW" | "USD";

/** 백엔드 `get_fiat` — 고른 통화와, 그 통화로 본 토큰 1개의 값(없으면 null). */
type FiatView = { currency: Currency; usdc: number | null; sol: number | null; retry?: boolean };
/** `at` = 이 값을 받은 시각(ms). 값이 없으면 0. */
type Fiat = FiatView & { at: number };

const REFRESH_MS = 5 * 60 * 1000;
/** 화면이 들고 있는 값을 쓰는 한계 — 홈을 오래 떠나 있었거나 창이 오래 숨어 있었으면 새로 받을 때까지 숨긴다. */
const MAX_AGE_MS = 10 * 60 * 1000;
/** 메인넷에서 시세를 못 받았을 때 한 번 더 묻기까지 — 백엔드가 실패 뒤 1분은 다시 나가지 않는다. */
const RETRY_MS = 65 * 1000;

let state: Fiat | null = null;
const watchers = new Set<() => void>();
let stop: (() => void) | null = null;
/** 가장 최근 요청만 반영한다 — 통화를 바꾼 직후 늦게 도착한 옛 응답이 화면을 되돌리지 않게. */
let seq = 0;
let retryTimer: number | null = null;

function publish(next: Fiat | null) {
  state = next;
  watchers.forEach((w) => w());
}

const noPrices = (currency: Currency): Fiat => ({ currency, usdc: null, sol: null, at: 0 });
const isStale = (f: Fiat) => Date.now() - f.at > MAX_AGE_MS;

function refresh() {
  // 숨은 창은 묻지 않는다 — 다시 보이면 `onSync` 가 부른다.
  if (document.hidden) return;
  const mine = ++seq;
  if (state && state.at !== 0 && isStale(state)) publish(noPrices(state.currency));
  // 통화는 파일만 읽어 바로 온다. 시세는 네트워크라 늦을 수 있어 따로 받는다(설정 줄이 시세를 기다리지 않게).
  invoke<Currency>("get_display_currency")
    .then((currency) => {
      if (mine !== seq || state?.currency === currency) return;
      publish(noPrices(currency));
    })
    .catch(() => {});
  invoke<FiatView>("get_fiat")
    .then(({ retry, ...v }) => {
      if (mine !== seq) return;
      publish({ ...v, at: Date.now() });
      if (retryTimer !== null) window.clearTimeout(retryTimer);
      retryTimer = retry && stop ? window.setTimeout(refresh, RETRY_MS) : null;
    })
    .catch(() => {
      // 명령 자체가 실패하면(있을 수 없지만) 통화 선택은 두고 금액만 숨긴다.
      if (mine === seq && state) publish(noPrices(state.currency));
    });
}

function subscribe(w: () => void): () => void {
  watchers.add(w);
  if (!stop) {
    refresh();
    const timer = window.setInterval(refresh, REFRESH_MS);
    const offSync = onSync(refresh);
    stop = () => {
      window.clearInterval(timer);
      if (retryTimer !== null) window.clearTimeout(retryTimer);
      retryTimer = null;
      offSync();
    };
  }
  return () => {
    watchers.delete(w);
    if (watchers.size === 0 && stop) {
      stop();
      stop = null;
    }
  };
}

function useFiatState(): Fiat | null {
  return useSyncExternalStore(subscribe, () => state);
}

/** 설정 화면용 — 지금 고른 통화(아직 못 읽었으면 null). */
export function useDisplayCurrency(): Currency | null {
  return useFiatState()?.currency ?? null;
}

/** 표시 통화를 바꾼다. 저장에 성공하면 이 창을 바로 고치고 다른 창에도 알린다. 실패는 그대로 던진다. */
export async function chooseDisplayCurrency(next: Currency): Promise<void> {
  await invoke("set_display_currency", { currency: next });
  seq++; // 저장 전에 떠난 읽기가 옛 통화를 들고 돌아와도 버린다
  if (state?.currency !== next) publish(noPrices(next));
  refresh();
  notifySync();
}

/** 버림 — 가진 것보다 많아 보이지 않게(잔액 표기와 같은 방향). */
function floorTo(v: number, digits: number): string {
  const f = 10 ** digits;
  // 1e-9 — 0.29 × 100 = 28.999… 같은 이진 오차로 한 칸 덜 보이지 않게.
  return (Math.floor(v * f + 1e-9) / f).toLocaleString("en-US", {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
}

/** 금액 → «≈ ₩1,234» · «≈ $1,234.56». 원은 1원, 달러는 1센트 단위로 버리고, 그보다 작은 양수는 «< ₩1» 꼴로 쓴다. */
export function fiatText(currency: Currency, value: number): string {
  const [sign, digits, least] = currency === "KRW" ? ["₩", 0, 1] : ["$", 2, 0.01];
  if (value > 0 && value < least) return `< ${sign}${floorTo(least, digits)}`;
  return `≈ ${sign}${floorTo(value, digits)}`;
}

/** 토큰 수량(십진 문자열) → 표시 통화 어림값. 보일 게 없으면 null — 부르는 쪽은 그 줄을 그리지 않는다.
 *  없는 경우: 테스트넷(값이 없는 토큰), 시세를 못 받았거나 받은 지 오래됨, 수량을 아직 못 읽음. */
export function useFiatText(symbol: "USDC" | "SOL", amount: string | undefined): string | null {
  const fiat = useFiatState();
  const chain = useChain();
  if (!fiat || chain.testnet || amount == null || isStale(fiat)) return null;
  const price = symbol === "USDC" ? fiat.usdc : fiat.sol;
  const n = Number(amount);
  if (price == null || !Number.isFinite(n) || n < 0) return null;
  return fiatText(fiat.currency, n * price);
}
