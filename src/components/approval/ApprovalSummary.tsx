// 승인 모달 최상단 2줄 핵심 요약 카드 — 예상 잔액 변화 · 수수료 · 잔여 일일 한도를 1초 안에 파악한다.

import { cn } from "@/lib/cn";
import { fmtExact } from "@/lib/format";
import { t } from "@/lib/i18n";
import type { LimitRoom } from "@/lib/types";

function formatBaseUnits(units: bigint, decimals: number): string {
  const neg = units < 0n;
  const abs = neg ? -units : units;
  const base = 10n ** BigInt(decimals);
  const int = abs / base;
  const frac = (abs % base).toString().padStart(decimals, "0").replace(/0+$/, "");
  const body = frac ? `${int}.${frac}` : `${int}`;
  return `${neg ? "-" : ""}${fmtExact(body)}`;
}

export function ApprovalSummary({
  amountText,
  token,
  needUnits,
  haveUnits,
  decimals,
  insufficient,
  balanceUnavailable = false,
  isX402Sign,
  room,
  roomError,
}: {
  amountText: string;
  token: string;
  needUnits: bigint | null;
  haveUnits: bigint | null;
  decimals: number;
  insufficient: boolean;
  balanceUnavailable?: boolean;
  isX402Sign: boolean;
  room: LimitRoom | null;
  roomError: string | null;
}) {
  const afterUnits =
    needUnits != null && haveUnits != null && haveUnits >= needUnits ? haveUnits - needUnits : null;

  const limitSummary = roomError
    ? t("한도 확인 불가", "Limit unavailable")
    : room == null
      ? t("한도 확인 중…", "Checking limit…")
      : room.daily
        ? t(`결제 후 오늘 잔여 ${fmtExact(room.left_after)} ${token}`, `${fmtExact(room.left_after)} ${token} left today after`)
        : t("일일 한도 없음", "No daily limit");

  return (
    <div className="mt-4 rounded-[var(--radius-card)] bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)] px-4 py-3">
      {/* 1줄: 지출 변화량 + 결제 후 예상 잔액 */}
      <div className="flex items-baseline justify-between gap-3">
        <span
          className={cn(
            "num text-md font-semibold",
            insufficient
              ? "text-[var(--color-danger)]"
              : "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]",
          )}
        >
          -{amountText} {token}
        </span>
        <span
          className={cn(
            "num text-sm truncate",
            insufficient ? "font-semibold text-[var(--color-danger)]" : "text-[var(--color-ink-500)]",
          )}
        >
          {insufficient
            ? t("잔액 부족", "Insufficient balance")
            : afterUnits != null
              ? t(`예상 잔액 ${formatBaseUnits(afterUnits, decimals)} ${token}`, `Est. balance ${formatBaseUnits(afterUnits, decimals)} ${token}`)
              : balanceUnavailable
                ? t("예상 잔액 확인 불가", "Est. balance unavailable")
                : t("잔액 확인 중", "Checking balance")}
        </span>
      </div>

      {/* 2줄: 네트워크 수수료 · 잔여 일일 한도 */}
      <div className="mt-1 flex flex-wrap items-center justify-between gap-x-3 gap-y-0.5 text-sm">
        <span className="num text-[var(--color-ink-500)]">
          {isX402Sign
            ? t("수수료 0 SOL (페이실리테이터 부담)", "Fee 0 SOL (facilitator)")
            : t("네트워크 수수료 별도", "Network fee applies")}
        </span>
        <span
          className={cn(
            "num",
            roomError ? "font-semibold text-[var(--color-danger)]" : "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]",
          )}
        >
          {limitSummary}
        </span>
      </div>
    </div>
  );
}
