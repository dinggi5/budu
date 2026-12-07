// 승인 창의 안전장치 경고 — 늘 켜져 있는 장치(연타 차단 · 판매자 주소 고정)가 이 결제를 사람에게 넘긴 이유.
// 자율 결제 판정과 같은 백엔드 함수의 답을 그대로 그린다(`payment_risks`). 접히는 «상세 보기» 안에 두지 않는다.

import { AlertTriangle, ShieldAlert } from "lucide-react";
import { fmtExact } from "@/lib/format";
import type { PaymentRisk } from "@/lib/types";
import { t } from "@/lib/i18n";

const line = "flex items-start gap-1.5 text-sm leading-snug text-[var(--color-danger)]";

function RiskLine({ risk }: { risk: PaymentRisk }) {
  switch (risk.kind) {
    case "amount_changed": {
      const mins = Math.max(1, Math.round(risk.secs / 60));
      return (
        <p className={line}>
          <AlertTriangle size={12} className="shrink-0 mt-px" />
          <span>
            {t(
              `${mins}분 전에 같은 대상에 다른 금액(${fmtExact(risk.amount)} USDC)으로 결제했습니다. 금액만 바꾼 반복 요청일 수 있어 자동으로 결제하지 않았습니다.`,
              `${mins} min ago the same item was paid at a different amount (${fmtExact(risk.amount)} USDC). This may be a repeated request with only the amount changed, so it wasn't paid automatically.`,
            )}
          </span>
        </p>
      );
    }
    case "rapid":
      return (
        <p className={line}>
          <AlertTriangle size={12} className="shrink-0 mt-px" />
          <span>
            {t(
              `이 판매자에게 ${risk.mins}분 안에 ${risk.count}번 결제했습니다. 연속 결제라 자동으로 결제하지 않았습니다.`,
              `${risk.count} payments went to this seller within ${risk.mins} min. Because they came in quick succession, this one wasn't paid automatically.`,
            )}
          </span>
        </p>
      );
    case "pay_to_changed":
      return (
        <div className={line}>
          <ShieldAlert size={12} className="shrink-0 mt-px" />
          <div className="min-w-0">
            <p>
              {t(
                `${risk.host} 의 받는 주소가 바뀌었습니다. 판매자에게 확인한 뒤 승인하십시오.`,
                `The pay-to address for ${risk.host} has changed. Check with the seller before approving.`,
              )}
            </p>
            <p className="mt-0.5 text-[var(--color-ink-500)]">{t("전에 결제한 주소", "Paid before to")}</p>
            {risk.known.map((a) => (
              <p key={a} className="font-mono break-all text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
                {a}
              </p>
            ))}
          </div>
        </div>
      );
    case "unverified":
      return (
        <p className={line}>
          <AlertTriangle size={12} className="shrink-0 mt-px" />
          <span>
            {risk.what === "resource"
              ? t(
                  "결제 대상 주소(URL)를 읽을 수 없어 판매자를 확인하지 못했습니다. 자동으로 결제하지 않았습니다.",
                  "The item's URL couldn't be read, so the seller couldn't be checked. It wasn't paid automatically.",
                )
              : t(
                  "결제 내역을 읽지 못해 자동으로 결제하지 않았습니다.",
                  "The payment history couldn't be read, so this wasn't paid automatically.",
                )}
          </span>
        </p>
      );
    default:
      return null;
  }
}

export function RiskWarnings({ risks }: { risks: PaymentRisk[] }) {
  if (risks.length === 0) return null;
  return (
    <div className="mt-4 flex flex-col gap-1.5">
      {risks.map((r, i) => (
        <RiskLine key={`${r.kind}-${i}`} risk={r} />
      ))}
    </div>
  );
}
