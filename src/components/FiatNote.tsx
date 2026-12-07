// 표시 통화 어림값 한 조각 — «≈ ₩1,234». 보일 게 없으면(테스트넷·시세 없음·잔액 가리기) 아무것도 그리지 않는다.

import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { useFiatText } from "@/lib/fiat";
import { usePrivacy } from "@/lib/privacy";

export function FiatNote({
  symbol,
  amount,
  inline = false,
  reserve = false,
  className,
}: {
  symbol: "USDC" | "SOL";
  /** 토큰 수량(십진 문자열). 아직 못 읽었으면 undefined. */
  amount: string | undefined;
  /** 한 줄 안에 끼워 넣을 때(span). 기본은 따로 선 한 줄(p). */
  inline?: boolean;
  /** 메인넷에서는 값이 아직 없어도 줄 높이를 잡아 둔다 — 시세가 도착할 때 아래 내용이 밀리지 않게. */
  reserve?: boolean;
  className?: string;
}) {
  const text = useFiatText(symbol, amount);
  const { hideBalances } = usePrivacy();
  const chain = useChain();
  if (hideBalances) return null;
  if (!text && !(reserve && !chain.testnet)) return null;
  const Tag = inline ? "span" : "p";
  return (
    <Tag className={cn("num text-[var(--color-ink-500)]", className)} aria-hidden={text ? undefined : true}>
      {text ?? "\u00a0"}
    </Tag>
  );
}
