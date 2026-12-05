// 홈 «토큰 추가» 창의 공식 스테이블코인 빠른 추가 목록.
// 🔴 가짜 토큰 방지를 위해 발행사 공식 문서·솔라나 공식 레지스트리에서 확인한 메인넷 민트 주소만 넣는다.
//    데브넷은 발행사별 공식 민트가 제각각이라 빠른 추가 없이 민트 주소 직접 입력만 제공한다.

export type TokenPreset = {
  symbol: string;
  name: string;
  mint: string;
};

/** 솔라나 메인넷 주요 스테이블코인 공식 민트 목록. */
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

/** 십진 잔액 문자열("0", "0.000000" 등)이 0인지 판정. */
export function isZeroBalance(v: string | undefined): boolean {
  if (!v) return true;
  const s = v.trim();
  if (!s) return true;
  return /^0+(?:\.0+)?$/.test(s);
}
