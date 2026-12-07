// 설정 «비즈니스 모드» 묶음 — 전환 전용. 전환 후 회사 금고·회사 신원은 왼쪽 레일 «비즈니스» 화면에서 관리한다.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowRight, Briefcase } from "lucide-react";
import { cn } from "@/lib/cn";
import { usePref } from "@/components/win";
import { t } from "@/lib/i18n";
import { enableBusinessMode, type VaultConfig } from "@/lib/vault";
import { RowGroup, Section } from "./Section";
import type { IdentityView } from "./Identity";

/** 비즈니스 모드 — 한 번 전환하면 되돌리지 않는다. 전환하면 왼쪽 레일에 «비즈니스» 화면(회사 금고·회사 신원)이 열린다. */
export function BusinessSection({
  onOpenBusiness,
}: {
  onOpenBusiness?: () => void;
}) {
  const group = t("비즈니스 모드", "Business mode");
  const [pref, setPref] = usePref<"" | "on">("businessMode", "");
  const [hasBusinessData, setHasBusinessData] = useState<boolean | "fail" | null>(null);
  const [asking, setAsking] = useState(false);

  const loadState = () => {
    setHasBusinessData(null);
    Promise.all([
      invoke<IdentityView>("get_identity"),
      invoke<VaultConfig | null>("get_vault_config").catch(() => null),
    ])
      .then(([v, vault]) => setHasBusinessData(!!v.domain || !!vault))
      .catch(() => setHasBusinessData("fail"));
  };

  useEffect(() => {
    let alive = true;
    Promise.all([
      invoke<IdentityView>("get_identity"),
      invoke<VaultConfig | null>("get_vault_config").catch(() => null),
    ])
      .then(([v, vault]) => alive && setHasBusinessData(!!v.domain || !!vault))
      .catch(() => alive && setHasBusinessData("fail"));
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    if (hasBusinessData === true && pref !== "on") {
      setPref("on");
      enableBusinessMode();
    }
  }, [hasBusinessData, pref, setPref]);

  const failed = hasBusinessData === "fail" && pref !== "on";
  const on = pref === "on" || hasBusinessData === true;
  if (!on && hasBusinessData === null) return null;

  const pill = "h-8 px-3.5 rounded-full text-sm shrink-0 inline-flex items-center gap-1.5";
  const outlinePill = cn(
    pill,
    "shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]",
  );
  const title = t("비즈니스 모드 (솔라나 스마트 계정)", "Business mode (Solana smart account)");

  function turnOn() {
    setPref("on");
    enableBusinessMode();
    onOpenBusiness?.();
  }

  return (
    <Section icon={<Briefcase size={13} className="text-[var(--color-ok)]" />} title={title} group={group} delay={0.16}>
      {on ? (
        <div className="space-y-4">
          <p className="text-sm leading-relaxed text-[var(--color-ink-500)]">
            {t(
              "사용 중입니다. 회사 금고와 회사 신원은 왼쪽 메뉴의 «비즈니스» 화면에서 관리할 수 있습니다. (일반 모드로 되돌릴 수 없음)",
              "On. Manage your company vault and company identity from the Business tab in the left rail. (Cannot switch back to personal mode.)",
            )}
          </p>
          {onOpenBusiness && (
            <button type="button" onClick={onOpenBusiness} className={outlinePill}>
              <span>{t("비즈니스 화면 열기", "Open Business view")}</span>
              <ArrowRight size={13} />
            </button>
          )}
        </div>
      ) : (
        <RowGroup first>
          <div className="px-4 py-3.5 space-y-3">
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0">
                <p className={cn("text-sm leading-relaxed", failed ? "text-[var(--color-danger)]" : "text-[var(--color-ink-500)]")}>
                  {failed
                    ? t("회사 신원 상태를 확인하지 못했습니다.", "Couldn't read company identity status.")
                    : t(
                        "회사 자금은 Squads 스마트 계정(멀티시그 금고)에 보관하고, 온체인 지출 한도 안에서만 이 부두 지갑으로 충전해 쓰는 모드입니다. 회사 신원 인증 기능도 함께 열립니다.",
                        "Keep treasury funds in a Squads smart account (multisig vault) and top up this Budu wallet within an on-chain spending limit. Also unlocks company identity verification.",
                      )}
                </p>
                {!failed && !asking && (
                  <p className="mt-1.5 text-sm leading-relaxed text-[var(--color-ink-500)]">
                    {t(
                      "한 번 전환하면 일반 모드로 되돌릴 수 없습니다. (연결한 금고는 언제든 교체·해제 가능)",
                      "Once enabled, you cannot switch back to personal mode. (Connected vaults can be changed or disconnected anytime.)",
                    )}
                  </p>
                )}
              </div>
              {failed ? (
                <button type="button" onClick={loadState} className={outlinePill}>
                  {t("다시 확인", "Retry")}
                </button>
              ) : (
                !asking && (
                  <button type="button" onClick={() => setAsking(true)} className={outlinePill}>
                    {t("전환", "Switch")}
                  </button>
                )
              )}
            </div>
            {!failed && asking && (
              <div className="rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] px-3.5 py-3 space-y-2.5">
                <p className="text-sm leading-relaxed text-[var(--color-danger)]">
                  {t(
                    "전환하면 일반 모드로 다시 되돌릴 수 없습니다. 비즈니스 모드로 전환할까요?",
                    "You cannot switch back to personal mode after switching. Switch to Business mode?",
                  )}
                </p>
                <div className="flex items-center gap-2">
                  <button type="button" onClick={() => setAsking(false)} className={outlinePill}>
                    {t("취소", "Cancel")}
                  </button>
                  <button
                    type="button"
                    onClick={turnOn}
                    className={cn(pill, "font-semibold bg-[var(--color-ok)] text-[var(--color-ok-fg)]")}
                  >
                    {t("비즈니스 모드로 전환", "Switch to business mode")}
                  </button>
                </div>
              </div>
            )}
          </div>
        </RowGroup>
      )}
    </Section>
  );
}
