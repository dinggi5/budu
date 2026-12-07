// 홈 «토큰 추가» 창의 공식 스테이블코인 빠른 추가 목록 및 토큰 목록 표시 선호.
// 🔴 가짜 토큰 방지를 위해 발행사 공식 문서·솔라나 공식 레지스트리에서 확인한 메인넷 민트 주소만 넣는다.
//    데브넷은 발행사별 공식 민트가 제각각이라 빠른 추가 없이 민트 주소 직접 입력만 제공한다.

import { useCallback, useEffect, useState } from "react";

export type TokenPreset = {
  symbol: string;
  name: string;
  mint: string;
};

/** 기본 제공 토큰(제거 불가) — 토큰 추가 창 상단에 «추가 완료» 로 고정 표시. */
export const DEFAULT_TOKENS: readonly { symbol: string; name: string }[] = [
  { symbol: "SOL", name: "Solana" },
  { symbol: "USDC", name: "USD Coin" },
];

/** 솔라나 메인넷 주요 스테이블코인 공식 민트 목록 (대표 토큰 USDT 우선). */
export const MAINNET_STABLE_PRESETS: readonly TokenPreset[] = [
  {
    symbol: "USDT",
    name: "Tether USD",
    mint: "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB",
  },
  {
    symbol: "PYUSD",
    name: "PayPal USD",
    mint: "2b1kV6DkPAnxd5ixfnxCpjxmKwqjjaYmCZfHsFu24GXo",
  },
  {
    symbol: "EURC",
    name: "Euro Coin",
    mint: "HzwqbKZw8HxMN6bF2yFZNrht3c2iXXzpKcFu7uBEDKtr",
  },
  {
    symbol: "USDG",
    name: "Global Dollar",
    mint: "2u1tszSeqZ3qBWF3uNGPFc8TzMk2tdiwknnRMWGWjGWH",
  },
];

const HIDE_ZERO_KEY = "budu.hideZeroTokens";
const HIDE_ZERO_EVT = "budu:hideZeroTokens";
let memHideZero: boolean | null = null;

/** 체인·민트·심볼이 공식 프리셋(메인넷 스테이블코인)과 모두 일치하는지 판정 — 심볼·로고 사칭 방지에 쓴다. */
export function isOfficialPresetMint(chainId: number, mint: string, symbol: string): boolean {
  const sym = symbol.trim().toUpperCase();
  return chainId === 101 && MAINNET_STABLE_PRESETS.some((p) => p.mint === mint && p.symbol === sym);
}

/** 기본·공식 프리셋과 같은 심볼인지 판정 — 임의 민트가 같은 심볼을 쓰면 축약 주소를 함께 보여 구분한다. */
export function isOfficialSymbol(symbol: string): boolean {
  const s = symbol.trim().toUpperCase();
  return (
    DEFAULT_TOKENS.some((d) => d.symbol === s) ||
    MAINNET_STABLE_PRESETS.some((p) => p.symbol === s)
  );
}

function readHideZero(): boolean {
  if (memHideZero !== null) return memHideZero;
  try {
    return localStorage.getItem(HIDE_ZERO_KEY) === "1";
  } catch {
    return false;
  }
}

/** 홈 토큰 목록의 «잔액 0 토큰 숨기기» 선호 — 설정 «앱» 토글과 홈 화면을 즉시 동기화한다. */
export function useHideZeroTokens(): [boolean, () => void] {
  const [hideZero, setHideZero] = useState<boolean>(readHideZero);

  useEffect(() => {
    const onLocal = (e: Event) => {
      const detail = (e as CustomEvent<boolean>).detail;
      if (typeof detail === "boolean") {
        memHideZero = detail;
        setHideZero(detail);
      } else {
        setHideZero(readHideZero());
      }
    };
    const onStorage = (e: StorageEvent) => {
      if (e.key === HIDE_ZERO_KEY) {
        const val = e.newValue === "1";
        memHideZero = val;
        setHideZero(val);
      }
    };
    window.addEventListener(HIDE_ZERO_EVT, onLocal);
    window.addEventListener("storage", onStorage);
    return () => {
      window.removeEventListener(HIDE_ZERO_EVT, onLocal);
      window.removeEventListener("storage", onStorage);
    };
  }, []);

  const toggle = useCallback(() => {
    const next = !readHideZero();
    memHideZero = next;
    try {
      localStorage.setItem(HIDE_ZERO_KEY, next ? "1" : "0");
    } catch {
      /* 저장 못 해도 현재 창 세션에서는 메모리 값으로 유지한다 */
    }
    setHideZero(next);
    window.dispatchEvent(new CustomEvent<boolean>(HIDE_ZERO_EVT, { detail: next }));
  }, []);

  return [hideZero, toggle];
}

/** 십진 잔액 문자열("0", "0.000000" 등)이 0인지 판정. */
export function isZeroBalance(v: string | undefined): boolean {
  if (!v) return true;
  const s = v.trim();
  if (!s) return true;
  return /^0+(?:\.0+)?$/.test(s);
}
