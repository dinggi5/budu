// 간편 도움말 `?` 버튼 · 팝오버 + 앱 전체 표시 토글 컨텍스트.
// 설정 «앱 → 간편 도움말 표시» 를 끄면 모든 `?` 버튼이 깔끔하게 숨는다.

import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowRight, HelpCircle } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { usePref } from "@/components/win";

export interface HelpContextValue {
  showTips: boolean;
  toggleShowTips: () => void;
  openHelp?: (topic?: string) => void;
}

export const HelpCtx = createContext<HelpContextValue>({
  showTips: true,
  toggleShowTips: () => {},
});

export function useHelp(): HelpContextValue {
  return useContext(HelpCtx);
}

/** 앱 전체 간편 도움말 표시 상태와 도움말 화면 이동 콜백을 공급한다. */
export function HelpProvider({
  openHelp,
  children,
}: {
  openHelp?: (topic?: string) => void;
  children: ReactNode;
}) {
  const [pref, setPref] = usePref<"on" | "off">("quickHelp", "on");
  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === "budu.quickHelp" && (e.newValue === "on" || e.newValue === "off")) {
        setPref(e.newValue);
      }
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, [setPref]);
  const showTips = pref !== "off";
  return (
    <HelpCtx.Provider value={{ showTips, toggleShowTips: () => setPref(showTips ? "off" : "on"), openHelp }}>
      {children}
    </HelpCtx.Provider>
  );
}

/** 회사 금고 섹션·충전 시트 공용 `?` 간편 도움말. */
export function VaultHelpTip({ align = "left" }: { align?: "left" | "center" | "right" }) {
  return (
    <HelpTip label={t("회사 금고 (Squads)", "Company vault (Squads)")} topic="vault" align={align}>
      <p>
        {t(
          "회사 금고는 3단계로 역할을 나눕니다. ① Tangem·Ledger·Phantom은 금고 변경을 승인하는 관리자 지갑, ② Squads Vault는 본체 USDC 금고, ③ 부두는 정해진 한도 안에서만 충전해 AI 결제에 쓰는 운영 지갑입니다.",
          "Company vault separates three roles: ① admin signer wallets (Tangem, Ledger, Phantom) approve vault changes, ② the Squads Vault holds main USDC, and ③ Budu tops up within a periodic spending limit for AI payments.",
        )}
      </p>
      <p>
        {t(
          "참고: app.squads.so 웹 앱의 Spending Limits는 유료 플랜 기능이며, 데브넷에서는 부두의 «데브넷 테스트 금고 만들기»로 무료 체험할 수 있습니다.",
          "Note: the Spending Limits UI on app.squads.so requires a paid Squads plan. On Devnet, you can test it free with Budu's Devnet test vault builder.",
        )}
      </p>
    </HelpTip>
  );
}

/** 화면 제목·항목 옆에 두는 `?` 간편 도움말 버튼. 누르면 아래로 짧은 설명 팝업이 뜨고 도움말 화면으로 바로 이동할 수 있다. */
export function HelpTip({
  label,
  children,
  topic,
  align = "left",
}: {
  /** 접근성 라벨 및 팝업 소제목. */
  label: string;
  children: ReactNode;
  /** 클릭 시 바로 이동할 도움말 주제 id (helpContent.tsx). */
  topic?: string;
  align?: "left" | "center" | "right";
}) {
  const { showTips, openHelp } = useHelp();
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  if (!showTips) return null;

  return (
    <span ref={rootRef} className="relative inline-flex items-center align-middle">
      <button
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          setOpen((v) => !v);
        }}
        aria-label={t(`${label} 도움말`, `${label} help`)}
        aria-expanded={open}
        className={cn(
          "p-0.5 rounded-full transition-colors",
          open
            ? "text-[var(--color-ok)]"
            : "text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]",
        )}
      >
        <HelpCircle size={14} />
      </button>
      {open && (
        <div
          role="dialog"
          aria-label={label}
          className={cn(
            "absolute top-full mt-2 z-30 w-72 max-w-[calc(100vw-3rem)] rounded-xl p-3.5 text-left font-normal",
            "bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-800)]",
            "border border-[var(--color-ivory-300)] dark:border-[var(--color-night-600)] shadow-lg",
            align === "right" ? "right-0" : align === "center" ? "left-1/2 -translate-x-1/2" : "left-0",
          )}
        >
          <p className="text-sm font-semibold text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">{label}</p>
          <div className="mt-1.5 space-y-1.5 text-sm leading-relaxed text-[var(--color-ink-500)]">{children}</div>
          {topic && openHelp && (
            <button
              type="button"
              onClick={() => {
                setOpen(false);
                openHelp(topic);
              }}
              className="mt-2.5 inline-flex items-center gap-1 text-sm font-semibold text-[var(--color-ok)] hover:underline"
            >
              <span>{t("도움말에서 자세히 보기", "Read full guide")}</span>
              <ArrowRight size={12} />
            </button>
          )}
        </div>
      )}
    </span>
  );
}
