// 유사 주소 경고 — 아는 주소와 앞뒤 글자만 닮은 **다른** 주소일 때의 경고와 글자 비교(주소 포이즈닝 대비).
// 세 곳이 같이 쓴다: 결제 승인 창(`approval/RiskWarnings.tsx` — 판정을 이미 받았으므로 `LookalikeBanner` 만),
// 보내기 확인 단계와 화이트리스트 등록(`LookalikeNotice` — 백엔드 `check_lookalike` 에 묻는다. 등록은 `useLookalikeGate` 로 한 번 멈춘다).
// 판정은 백엔드(`lookalike.rs`)가 한다. 이 파일은 그리기만 한다.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ShieldAlert } from "lucide-react";
import { useChain } from "@/lib/chain";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import type { Lookalike, LookalikeSource } from "@/lib/types";

/** 솔라나 주소의 최소 길이(32~44자) — 이보다 짧으면 주소 모양이 아니라 묻지 않는다. */
const ADDR_MIN = 32;
/** 등록 문이 멈춘 뒤 다시 누르기까지 두는 시간 — 연달아 누른 두 번째가 비교를 보지 않고 지나가지 않게. */
const GATE_HOLD_MS = 1000;

/** `a` 의 글자마다 `b` 와 다른가. 길이가 같으면 자리마다 비교하고, 다르면 앞에서 같은 만큼·뒤에서 같은 만큼만 같은 글자로 본다. */
export function diffMarks(a: string, b: string): boolean[] {
  if (a.length === b.length) return [...a].map((c, i) => c !== b[i]);
  const min = Math.min(a.length, b.length);
  let head = 0;
  while (head < min && a[head] === b[head]) head++;
  let tail = 0;
  while (tail < min - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  return [...a].map((_, i) => i >= head && i < a.length - tail);
}

function sourceLabel(source: LookalikeSource): string {
  switch (source) {
    case "own":
      return t("내 계정 주소", "One of your own accounts");
    case "vault":
      return t("연결한 금고 주소", "Your linked vault");
    case "trusted":
      return t("화이트리스트에 있는 주소", "An address on your whitelist");
    case "sent":
      return t("전에 보낸 주소", "An address you sent to before");
    default:
      return t("전에 결제한 주소", "An address you paid before");
  }
}

/** 주소 한 줄 — 상대 주소와 다른 글자를 굵은 빨간 글자로. */
function AddrLine({ label, addr, other }: { label: string; addr: string; other: string }) {
  const marks = diffMarks(addr, other);
  return (
    <div>
      <p className="text-[var(--color-ink-500)]">{label}</p>
      {/* 화면 낭독기에는 주소를 한 덩어리로 읽어 준다 — 글자마다 나뉜 표시는 눈으로 보는 용도다.
          낭독용 사본은 선택되지 않게 한다(주소 줄을 복사할 때 두 번 붙지 않게). */}
      <p className="font-mono break-all text-[var(--color-ink-500)]">
        <span className="sr-only select-none">{addr}</span>
        <span aria-hidden>
          {[...addr].map((c, i) => (
            <span key={i} className={marks[i] ? "font-semibold text-[var(--color-danger)]" : undefined}>
              {c}
            </span>
          ))}
        </span>
      </p>
    </div>
  );
}

/** 경고 문장 + 두 주소의 글자 비교. */
export function LookalikeBanner({
  addr,
  known,
  source,
  className,
}: {
  addr: string;
  known: string;
  source: LookalikeSource;
  className?: string;
}) {
  return (
    <div role="alert" className={cn("flex items-start gap-1.5 text-sm leading-snug text-[var(--color-danger)]", className)}>
      <ShieldAlert size={12} className="shrink-0 mt-px" />
      <div className="min-w-0 flex flex-col gap-1">
        <p>
          {t(
            "아는 주소와 앞뒤 글자가 비슷하지만 다른 주소입니다. 빨간 글자가 서로 다른 부분입니다. 맞는 주소인지 끝까지 비교하십시오.",
            "This address looks like one you know at the start and end, but it is a different address. Red characters differ — compare the whole address.",
          )}
        </p>
        <AddrLine label={t("이 주소", "This address")} addr={addr} other={known} />
        <AddrLine label={sourceLabel(source)} addr={known} other={addr} />
      </div>
    </div>
  );
}

/** 등록 문이 멈춰 세운 판정(`useLookalikeGate`) — 어느 네트워크의 어느 주소가 무엇과 닮았는지, 언제 멈췄는지. */
export type LookalikeStop = { addr: string; chain: number; found: Lookalike; at: number };

/** 주소를 적는 곳에 붙이는 경고 — 닮은 아는 주소가 있을 때만 보인다. 아는 주소는 네트워크마다 달라 네트워크가 바뀌면 다시 묻는다.
 *  `immediate` = 주소가 이미 정해진 화면(보내기 확인 단계) — 기다리지 않고 바로 묻는다(적는 중에는 잠깐 기다렸다 묻는다).
 *  `stop` = 등록 문이 이미 받은 판정 — 이 주소의 것이면 다시 묻지 않고 바로 그린다(멈춘 순간 비교가 화면에 있게). */
export function LookalikeNotice({
  addr,
  immediate = false,
  stop = null,
  className,
}: {
  addr: string;
  immediate?: boolean;
  stop?: LookalikeStop | null;
  className?: string;
}) {
  const chain = useChain();
  const a = addr.trim();
  const [hit, setHit] = useState<{ addr: string; chain: number; found: Lookalike } | null>(null);
  useEffect(() => {
    // 주소 모양이 될 때부터 묻는다(솔라나 주소는 32~44자).
    if (a.length < ADDR_MIN) return;
    let live = true;
    const id = setTimeout(
      () => {
        invoke<Lookalike | null>("check_lookalike", { to: a })
          .then((found) => live && setHit(found ? { addr: a, chain: chain.id, found } : null))
          .catch(() => {});
      },
      immediate ? 0 : 250,
    );
    return () => {
      live = false;
      clearTimeout(id);
    };
  }, [a, chain.id, immediate]);
  const shown = [stop, hit].find((h) => h && h.addr === a && h.chain === chain.id);
  if (!shown) return null;
  return <LookalikeBanner addr={a} known={shown.found.known} source={shown.found.source} className={className} />;
}

/** 등록 직전에 거는 문 — 닮은 주소면 멈춰 세우고(`pass` 가 false), 비교가 화면에 뜬 지 `GATE_HOLD_MS` 가 지난 뒤
 *  같은 주소로 다시 시도해야 지나간다(true). 경고는 적은 뒤 잠깐 있다가 뜨므로, 붙여 넣고 곧바로 «추가» 를 누르거나
 *  두 번 연달아 누르면 비교를 보기 전에 등록이 끝날 수 있다 — 그걸 막는다.
 *  `stop` 을 `LookalikeNotice` 에 넘기면 멈춘 순간 비교가 바로 그려진다. 주소를 고치거나 등록이 끝나면 `reset` 으로 지운다.
 *  주소 모양이 아니면 묻지 않고(등록 쪽이 형식 오류로 거절한다), 판정을 못 받으면(명령 실패) 막지 않는다. */
export function useLookalikeGate(): { pass: (addr: string) => Promise<boolean>; stop: LookalikeStop | null; reset: () => void } {
  const chain = useChain();
  const [stop, setStop] = useState<LookalikeStop | null>(null);
  const pass = async (addr: string) => {
    const a = addr.trim();
    if (a.length < ADDR_MIN) return true;
    if (stop && stop.addr === a && stop.chain === chain.id) return Date.now() - stop.at >= GATE_HOLD_MS;
    const found = await invoke<Lookalike | null>("check_lookalike", { to: a }).catch(() => null);
    if (!found) return true;
    setStop({ addr: a, chain: chain.id, found, at: Date.now() });
    return false;
  };
  return { pass, stop, reset: () => setStop(null) };
}
