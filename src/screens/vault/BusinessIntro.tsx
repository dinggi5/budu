// 미전환 상태의 «비즈니스» 화면 — 비즈니스 모드 소개 및 전환 확인.

import { useState } from "react";
import { Building2, Landmark, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { primaryBtn, secondaryBtn } from "@/components/ui";
import { PageTitle, ink, muted, sunken } from "@/components/win";
import { VaultHelpTip } from "@/components/HelpTip";

export function BusinessIntro({
  onEnable,
}: {
  onEnable: () => Promise<void>;
}) {
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function confirmEnable() {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      await onEnable();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  return (
    <div className="h-screen min-w-0 flex-1 overflow-y-auto bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]">
      <section className="min-w-0 px-8 min-[880px]:px-12 pt-14 win-native:pt-6 pb-12">
        <div className="max-w-[560px] space-y-8">
          <PageTitle
            title={
              <span className="inline-flex items-center gap-2">
                <span>{t("비즈니스 모드", "Business mode")}</span>
                <VaultHelpTip />
              </span>
            }
            sub={t(
              "회사 자금은 Squads 스마트 계정(멀티시그 금고)에 보관하고, 온체인 지출 한도 안에서만 이 부두 지갑으로 충전해 쓰는 모드입니다.",
              "Keep company treasury funds in a Squads smart account (multisig vault) and top up this Budu wallet within an on-chain spending limit.",
            )}
          />

          <div className={cn("rounded-[16px] p-5 space-y-4", sunken)}>
            <div className="flex items-start gap-3">
              <span className="mt-0.5 shrink-0 w-8 h-8 rounded-full grid place-items-center bg-[var(--color-ok-tint)] text-[var(--color-ok)]">
                <Landmark size={15} />
              </span>
              <div className="min-w-0">
                <p className={cn("text-md font-semibold", ink)}>
                  {t("회사 금고 (Squads 스마트 계정)", "Company vault (Squads smart account)")}
                </p>
                <p className={cn("mt-1 text-sm leading-relaxed", muted)}>
                  {t(
                    "Tangem·Ledger 등 회사 서명자 지갑이 관리하는 멀티시그 금고를 연결하고, 승인된 한도 안에서만 원클릭으로 USDC를 충전합니다.",
                    "Connect a multisig vault managed by company signers (Tangem, Ledger, etc.) and top up USDC within your approved spending limit.",
                  )}
                </p>
              </div>
            </div>

            <div className="flex items-start gap-3">
              <span className="mt-0.5 shrink-0 w-8 h-8 rounded-full grid place-items-center bg-[var(--color-ok-tint)] text-[var(--color-ok)]">
                <Building2 size={15} />
              </span>
              <div className="min-w-0">
                <p className={cn("text-md font-semibold", ink)}>
                  {t("회사 신원 (도메인 인증)", "Company identity (domain verification)")}
                </p>
                <p className={cn("mt-1 text-sm leading-relaxed", muted)}>
                  {t(
                    "회사 도메인에 인증 파일(budu.json)을 올려 결제 검증 페이지에서 «이 회사가 확인한 결제»로 증명합니다.",
                    "Host budu.json on your company domain so the payment verifier confirms payments belong to your organization.",
                  )}
                </p>
              </div>
            </div>
          </div>

          <div className="space-y-3">
            {!asking ? (
              <>
                <button
                  type="button"
                  onClick={() => setAsking(true)}
                  className={cn(primaryBtn, "h-11 px-6 rounded-xl text-md font-semibold w-auto")}
                >
                  {t("비즈니스 모드로 전환", "Switch to business mode")}
                </button>
                <p className={cn("text-sm leading-relaxed", muted)}>
                  {t(
                    "한 번 전환하면 일반 모드로 되돌릴 수 없습니다. (연결한 금고와 회사 신원은 언제든 교체·해제 가능)",
                    "Once enabled, you cannot switch back to personal mode. (Connected vaults and company identity can be changed or removed anytime.)",
                  )}
                </p>
              </>
            ) : (
              <div className={cn("rounded-[16px] p-4 space-y-3", sunken)}>
                <p className="text-sm leading-relaxed text-[var(--color-danger)]">
                  {t(
                    "전환하면 일반 모드로 다시 되돌릴 수 없습니다. 비즈니스 모드로 전환할까요?",
                    "You cannot switch back to personal mode after switching. Switch to Business mode?",
                  )}
                </p>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => {
                      setAsking(false);
                      setError("");
                    }}
                    className={cn(secondaryBtn, "h-10 px-4 rounded-xl text-md")}
                  >
                    {t("취소", "Cancel")}
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void confirmEnable()}
                    className={cn(primaryBtn, "h-10 px-5 rounded-xl text-md font-semibold w-auto")}
                  >
                    {busy && <Loader2 size={15} className="animate-spin" />}
                    {t("비즈니스 모드로 전환", "Switch to business mode")}
                  </button>
                </div>
              </div>
            )}

            {error && <p className="text-sm text-[var(--color-danger)] break-words">{error}</p>}
          </div>
        </div>
      </section>
    </div>
  );
}
