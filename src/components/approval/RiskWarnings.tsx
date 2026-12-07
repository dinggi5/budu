// 승인 창의 안전장치 경고 — 늘 켜져 있는 장치(연타 차단 · 판매자 주소 고정 · 유사 주소 경고)가 이 결제에서 본 것.
// 자율 결제 판정과 같은 백엔드 함수의 답을 그대로 그린다(`payment_risks`). 접히는 «상세 보기» 안에 두지 않는다.
// 문장은 본 사실만 말한다 — 창이 뜬 까닭은 한도 초과·잠금 등 다른 것일 수도 있다.

import { AlertTriangle, ShieldAlert } from "lucide-react";
import { LookalikeBanner } from "@/components/LookalikeNotice";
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
              `${mins}분 전에 같은 대상에 다른 금액(${fmtExact(risk.amount)} USDC)의 결제가 있었습니다. 금액만 바꾼 반복 요청일 수 있으니 확인하십시오.`,
              `${mins} min ago there was a payment for the same item at a different amount (${fmtExact(risk.amount)} USDC). This may be a repeated request with only the amount changed — check before approving.`,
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
              `같은 판매자(같은 사이트 또는 같은 받는 주소)에게 ${risk.mins}분 안에 결제가 ${risk.count}번 있었습니다. 이어지는 결제가 맞는지 확인하십시오.`,
              `There were ${risk.count} payments to this seller (same site or same pay-to address) within ${risk.mins} min. Check that another one is expected.`,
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
                `${risk.host} 에 전에 결제한 주소와 다른 받는 주소입니다. 판매자에게 확인한 뒤 승인하십시오.`,
                `This pay-to address differs from the ones paid before at ${risk.host}. Check with the seller before approving.`,
              )}
            </p>
            <p className="mt-0.5 text-[var(--color-ink-500)]">{t("전에 결제한 주소", "Paid before to")}</p>
            {risk.known.map((a) => (
              <p key={a} className="font-mono break-all text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
                {a}
              </p>
            ))}
            {risk.more > 0 && (
              <p className="text-[var(--color-ink-500)]">{t(`외 ${risk.more}개`, `and ${risk.more} more`)}</p>
            )}
          </div>
        </div>
      );
    case "lookalike":
      return <LookalikeBanner addr={risk.to} known={risk.known} source={risk.source} />;
    case "unverified":
      return (
        <p className={line}>
          <AlertTriangle size={12} className="shrink-0 mt-px" />
          <span>
            {risk.what === "resource"
              ? t(
                  "결제 대상 주소(URL)를 읽을 수 없어 판매자를 확인하지 못했습니다.",
                  "The item's URL couldn't be read, so the seller couldn't be checked.",
                )
              : t(
                  "결제 내역을 읽지 못해 최근 결제와 대조하지 못했습니다.",
                  "The payment history couldn't be read, so this couldn't be compared with recent payments.",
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
