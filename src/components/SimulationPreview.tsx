// 서명 전 트랜잭션 시뮬레이션(simulateTransaction) 미리보기 카드.
// 승인 모달 · 직접 송금 확인 · Squads v4 금고 충전 확인 세 곳에서 공통 사용한다.

import { AlertTriangle, Check, Loader2, RefreshCw } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import type { SimBalanceChange, SimPreview } from "@/lib/types";

function roleLabel(role: string): string {
  switch (role) {
    case "self":
      return t("내 지갑", "My wallet");
    case "vault":
      return t("회사 금고", "Company vault");
    case "recipient":
      return t("받는 주소", "Recipient");
    case "seller":
      return t("판매자", "Seller");
    default:
      return role;
  }
}

function ChangeRow({ item }: { item: SimBalanceChange }) {
  const isPos = item.delta.startsWith("+");
  const isNeg = item.delta.startsWith("-");
  return (
    <li className="flex items-center justify-between gap-2 text-sm">
      <span className="text-[var(--color-ink-500)] truncate">{roleLabel(item.role)}</span>
      <span
        className={cn(
          "num font-semibold shrink-0",
          isPos
            ? "text-[var(--color-ok)]"
            : isNeg
              ? "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]"
              : "text-[var(--color-ink-500)]",
        )}
      >
        {item.delta} {item.symbol}
      </span>
    </li>
  );
}

export function SimulationPreview({
  sim,
  loading,
  onRetry,
  className,
}: {
  sim: SimPreview | null;
  loading: boolean;
  onRetry?: () => void;
  className?: string;
}) {
  if (loading) {
    return (
      <div
        className={cn(
          "rounded-[var(--radius-card)] bg-[var(--color-ivory-200)]/70 dark:bg-[var(--color-night-800)] px-3.5 py-2.5 flex items-center gap-2 text-sm text-[var(--color-ink-500)]",
          className,
        )}
      >
        <Loader2 size={13} className="animate-spin shrink-0" />
        <span>{t("서명 전 시뮬레이션으로 실제 잔액 변화를 확인하는 중…", "Simulating transaction to verify balance changes…")}</span>
      </div>
    );
  }

  if (!sim) return null;

  if (sim.status === "ok") {
    return (
      <div
        className={cn(
          "rounded-[var(--radius-card)] bg-[var(--color-ivory-200)]/70 dark:bg-[var(--color-night-800)] px-3.5 py-2.5 space-y-1.5",
          className,
        )}
      >
        <div className="flex items-center justify-between gap-2 text-sm">
          <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--color-ok)]">
            <Check size={13} strokeWidth={2.5} className="shrink-0" />
            <span>{t("서명 전 시뮬레이션 통과", "Pre-sign simulation verified")}</span>
          </span>
          {sim.units_consumed != null && (
            <span className="num text-[var(--color-ink-500)] shrink-0">
              {sim.units_consumed.toLocaleString()} CU
            </span>
          )}
        </div>
        {sim.changes.length > 0 && (
          <ul className="space-y-1 pt-0.5">
            {sim.changes.map((c, idx) => (
              <ChangeRow key={`${c.role}-${c.symbol}-${idx}`} item={c} />
            ))}
          </ul>
        )}
      </div>
    );
  }

  if (sim.status === "failed" || sim.status === "mismatch") {
    return (
      <div
        role="alert"
        className={cn(
          "rounded-[var(--radius-card)] bg-[var(--color-danger)]/10 px-3.5 py-2.5 space-y-1.5 text-sm",
          className,
        )}
      >
        <div className="flex items-center justify-between gap-2">
          <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--color-danger)]">
            <AlertTriangle size={13} className="shrink-0" />
            <span>
              {sim.status === "mismatch"
                ? t("시뮬레이션 잔액 변화 불일치 — 서명 차단", "Simulated balance mismatch — signing blocked")
                : t("시뮬레이션 실패 — 서명 차단", "Simulation failed — signing blocked")}
            </span>
          </span>
          {onRetry && (
            <button
              type="button"
              onClick={onRetry}
              className="inline-flex items-center gap-1 text-sm text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)] shrink-0"
            >
              <RefreshCw size={11} />
              {t("다시 확인", "Retry")}
            </button>
          )}
        </div>
        {sim.error && (
          <p className="text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] break-words">
            {sim.error}
          </p>
        )}
        {sim.changes.length > 0 && (
          <ul className="space-y-1 pt-0.5">
            {sim.changes.map((c, idx) => (
              <ChangeRow key={`${c.role}-${c.symbol}-${idx}`} item={c} />
            ))}
          </ul>
        )}
      </div>
    );
  }

  // unavailable (네트워크·RPC 오류) — 백엔드가 서명 직전에 한 번 더 필수 검증한다.
  return (
    <div
      className={cn(
        "rounded-[var(--radius-card)] bg-[var(--color-ivory-200)]/70 dark:bg-[var(--color-night-800)] px-3.5 py-2.5 space-y-1 text-sm",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="inline-flex items-center gap-1.5 text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
          <AlertTriangle size={12} className="shrink-0 text-[var(--color-ink-500)]" />
          <span>{t("시뮬레이션 미리보기 불가 · 서명 직전 재검증", "Simulation preview unavailable · will re-verify before signing")}</span>
        </span>
        {onRetry && (
          <button
            type="button"
            onClick={onRetry}
            className="inline-flex items-center gap-1 text-sm text-[var(--color-ok)] hover:underline shrink-0"
          >
            <RefreshCw size={11} />
            {t("재시도", "Retry")}
          </button>
        )}
      </div>
      {sim.error && <p className="text-[var(--color-ink-500)] break-words">{sim.error}</p>}
    </div>
  );
}
