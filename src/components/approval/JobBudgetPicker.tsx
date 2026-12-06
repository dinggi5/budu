import { cn } from "@/lib/cn";
import { inputBase } from "@/components/ui";
import { t } from "@/lib/i18n";
import { money } from "@/lib/ledger";
import type { JobView } from "@/lib/types";

export function JobBudgetPicker({
  budgetMode,
  onBudgetMode,
  budget,
  budgetUnits,
  budgetBad,
  budgetReset,
  openJob,
  busy,
  onBudgetChange,
}: {
  budgetMode: "once" | "job";
  onBudgetMode: (m: "once" | "job") => void;
  budget: string;
  budgetUnits: bigint | null;
  budgetBad: boolean;
  budgetReset: boolean;
  openJob: JobView | null;
  busy: boolean;
  onBudgetChange: (v: string) => void;
}) {
  return (
    <div className="mt-5">
      <div className="grid grid-cols-2 gap-2" role="radiogroup" aria-label={t("승인 범위", "Approval scope")}>
        {(["once", "job"] as const).map((m) => {
          const on = budgetMode === m;
          return (
            <button
              key={m}
              type="button"
              role="radio"
              aria-checked={on}
              disabled={busy}
              onClick={() => onBudgetMode(m)}
              className={cn(
                "text-left rounded-xl px-3.5 py-3 transition-colors duration-[var(--duration-fast)]",
                on
                  ? "bg-[var(--color-ok-tint)] shadow-[inset_0_0_0_1.5px_var(--color-ok)] dark:bg-[var(--color-ok)]/15"
                  : "shadow-[inset_0_0_0_1px_var(--color-ivory-400)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)] hover:bg-[var(--color-ivory-200)] dark:hover:bg-[var(--color-night-700)]",
              )}
            >
              <b className="block text-md font-semibold text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
                {m === "once" ? t("해당 결제만", "Just this one") : t("프로젝트 전체", "Whole project")}
              </b>
              <span
                className={cn(
                  "block mt-0.5 text-sm num",
                  m === "job" && on ? "text-[var(--color-ok)]" : "text-[var(--color-ink-500)]",
                )}
              >
                {m === "once"
                  ? openJob
                    ? t("이 결제만 승인 · 열린 예산 유지", "Approve only this · open budget stays")
                    : t("다음 결제도 다시 묻습니다", "Asks again next time")
                  : openJob
                    ? t(
                        `총 ${budgetUnits != null ? money(budget.trim()) : "—"} 까지 · 쓴 ${money(openJob.spent)} 포함`,
                        `${budgetUnits != null ? money(budget.trim()) : "—"} total · ${money(openJob.spent)} spent incl.`,
                      )
                    : t(`${budgetUnits != null ? money(budget.trim()) : "—"} USDC 까지`, `Up to ${budgetUnits != null ? money(budget.trim()) : "—"} USDC`)}
              </span>
            </button>
          );
        })}
      </div>
      {budgetMode === "job" && (
        <>
          <div className="mt-2.5 flex items-center gap-2">
            <input
              value={budget}
              onChange={(e) => onBudgetChange(e.target.value)}
              inputMode="decimal"
              disabled={busy}
              aria-label={t("프로젝트 예산", "Project budget")}
              className={cn(inputBase, "num text-right")}
            />
            <span className="shrink-0 text-sm text-[var(--color-ink-500)]">{t("USDC 까지", "USDC max")}</span>
          </div>
          {(budgetBad || budgetReset) && (
            <p className={cn("mt-1.5 text-sm leading-snug", budgetBad ? "text-[var(--color-danger)]" : "text-[var(--color-ink-500)]")}>
              {budgetBad
                ? openJob
                  ? t(
                      `이미 쓴 ${money(openJob.spent)} 와 이 결제를 합친 금액 이상을 넣어 주십시오.`,
                      `Enter at least what's already spent (${money(openJob.spent)}) plus this payment.`,
                    )
                  : t("이 결제 금액 이상인 USDC 금액을 넣어 주십시오.", "Enter a USDC amount at least this payment.")
                : t("그 사이 예산이 바뀌어 기본값으로 되돌렸습니다.", "The budget changed, so this was reset to the default.")}
            </p>
          )}
        </>
      )}
    </div>
  );
}
