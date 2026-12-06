// 설정 «비즈니스 모드» 묶음.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Briefcase } from "lucide-react";
import { cn } from "@/lib/cn";
import { usePref } from "@/components/win";
import { t } from "@/lib/i18n";
import { RowGroup, Section } from "./Section";
import { IdentitySection, type IdentityView } from "./Identity";

/** 비즈니스 모드 — 한 번 전환하면 되돌리지 않는다. 전환 전엔 부두는 로컬 일반 지갑이고, 전환하면 회사 신원(도메인 확인)이 열린다.
 *  되돌리기가 없으니 «꺼 뒀는데 검증 링크엔 회사가 뜬다» 같은 어긋남이 없다. 나중에 회사 금고(스마트 계정)를 만드는 자리도 이 전환이다.
 *  전환 표시는 이 컴퓨터의 브라우저 저장소에 둔다. 회사 신원을 이미 저장해 둔 사람(1.3.2 까지)은 전환한 것으로 본다 —
 *  저장소가 지워져도 신원이 있으면 그대로 열린다. */
export function BusinessSection() {
  const group = t("비즈니스 모드", "Business mode");
  const [pref, setPref] = usePref<"" | "on">("businessMode", "");
  // null = 아직 모름. "fail" = 못 읽음 → 이번엔 열어 둔다(신원을 저장해 둔 사람의 칸이 말없이 사라지지 않게), 전환으로 적지는 않는다.
  const [hasIdentity, setHasIdentity] = useState<boolean | "fail" | null>(null);
  const [asking, setAsking] = useState(false);
  const loadIdentity = () => {
    setHasIdentity(null);
    invoke<IdentityView>("get_identity")
      .then((v) => setHasIdentity(!!v.domain))
      .catch(() => setHasIdentity("fail"));
  };
  useEffect(() => {
    let alive = true;
    invoke<IdentityView>("get_identity")
      .then((v) => alive && setHasIdentity(!!v.domain))
      .catch(() => alive && setHasIdentity("fail"));
    return () => {
      alive = false;
    };
  }, []);
  // 신원이 있으면 전환한 것으로 **적어 둔다** — 나중에 신원을 비워도 «전환 전» 으로 돌아가지 않게.
  useEffect(() => {
    if (hasIdentity === true && pref !== "on") setPref("on");
  }, [hasIdentity, pref, setPref]);
  const failed = hasIdentity === "fail" && pref !== "on";
  const on = pref === "on" || hasIdentity === true;
  // 모르는 동안은 그리지 않는다 — «전환 전» 으로 그렸다가 바뀌며 깜빡이지 않게.
  if (!on && hasIdentity === null) return null;
  const pill = "h-9 px-4 rounded-full text-md font-semibold shrink-0";
  return (
    <>
      <Section icon={<Briefcase size={13} className="text-[var(--color-ok)]" />} title={group} delay={0.16}>
        <RowGroup first>
          <div className="flex items-center justify-between gap-3 px-4 py-3.5">
            <div className="min-w-0">
              <p className="text-md">{t("비즈니스 모드", "Business mode")}</p>
              <p className={cn("mt-0.5 text-sm leading-snug", failed ? "text-[var(--color-danger)]" : "text-[var(--color-ink-500)]")}>
                {failed
                  ? t("회사 신원 상태를 확인하지 못했습니다.", "Couldn't read company identity status.")
                  : on
                    ? t("사용 중입니다.", "On.")
                    : asking
                      ? t("전환하면 되돌릴 수 없습니다.", "Once you switch, you can't switch back.")
                      : t("회사 도메인으로 이 지갑을 확인받습니다.", "Have your company domain vouch for this wallet.")}
              </p>
            </div>
            {failed ? (
              <button
                type="button"
                onClick={loadIdentity}
                className={cn(pill, "shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]")}
              >
                {t("다시 확인", "Retry")}
              </button>
            ) : !on &&
              (asking ? (
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setAsking(false)}
                    className={cn(pill, "shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]")}
                  >
                    {t("취소", "Cancel")}
                  </button>
                  <button
                    type="button"
                    onClick={() => setPref("on")}
                    className={cn(pill, "bg-[var(--color-ok)] text-[var(--color-ok-fg)]")}
                  >
                    {t("전환하기", "Switch")}
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  onClick={() => setAsking(true)}
                  className={cn(pill, "shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]")}
                >
                  {t("전환", "Switch")}
                </button>
              ))}
          </div>
        </RowGroup>
      </Section>
      {on && <IdentitySection group={group} />}
    </>
  );
}
