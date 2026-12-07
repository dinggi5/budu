// 표시 통화 어림값 한 조각 — «≈ ₩1,234».
// 꺼짐·테스트넷·잔액 가리기 상태에서는 그리지 않고, 메인 잔액 자리(`showStatus`)에서는 시세 로딩·확인 불가 상태를 안내한다.

import { useDelayed } from "@/components/win";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { useDisplayCurrency, useFiatDisplay } from "@/lib/fiat";
import { t } from "@/lib/i18n";
import { usePrivacy } from "@/lib/privacy";

export function FiatNote({
  symbol,
  amount,
  inline = false,
  reserve = false,
  showStatus = false,
  className,
}: {
  symbol: "USDC" | "SOL";
  /** 토큰 수량(십진 문자열). 아직 못 읽었으면 undefined. */
  amount: string | undefined;
  /** 한 줄 안에 끼워 넣을 때(span). 기본은 따로 선 한 줄(p). */
  inline?: boolean;
  /** 메인넷에서 표시 통화가 켜져 있으면 값이 도착하기 전에도 줄 높이를 잡아 둔다. */
  reserve?: boolean;
  /** 메인 잔액 자리에서 시세 로딩·확인 불가 상태를 문구로 표시한다. 토큰 목록 각 줄에는 끄고 쓴다. */
  showStatus?: boolean;
  className?: string;
}) {
  const display = useFiatDisplay(symbol, amount);
  const currency = useDisplayCurrency();
  const { hideBalances } = usePrivacy();
  const chain = useChain();
  const loadingLate = useDelayed(showStatus && currency !== null && currency !== "OFF" && display.kind === "loading");

  if (hideBalances || chain.testnet || currency === "OFF") return null;

  const statusText =
    showStatus && display.kind === "unavailable"
      ? t("시세 확인 불가", "Prices unavailable")
      : showStatus && display.kind === "loading" && loadingLate
        ? t("시세 불러오는 중", "Loading prices")
        : null;

  const hasContent = display.kind === "value" || statusText !== null;
  const shouldReserve = reserve && currency !== null;
  if (!hasContent && !shouldReserve) return null;

  const Tag = inline ? "span" : "p";
  return (
    <Tag className={cn("num text-[var(--color-ink-500)]", className)} aria-hidden={hasContent ? undefined : true}>
      {display.kind === "value" ? (
        display.text
      ) : statusText !== null ? (
        <span className="text-sm font-normal">{statusText}</span>
      ) : (
        "\u00a0"
      )}
    </Tag>
  );
}
