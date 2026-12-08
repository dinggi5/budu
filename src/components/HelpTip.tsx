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
          "Tangem(카드형 콜드월렛)·Ledger·Phantom 같은 기존 지갑은 금고 자체가 아니라 Squads 금고 생성과 거래를 승인하는 서명 키(서명자) 역할을 합니다.",
          "Existing wallets like Tangem (card cold wallet), Ledger, or Phantom act as signer keys that create and approve Squads vault actions, not the vault itself.",
        )}
      </p>
      <p>
        {t(
          "Squads에서 WalletConnect로 Tangem 앱을 연결해 카드를 태그해 승인하고, 부두에는 USDC 지출 한도만 부여합니다.",
          "Connect Tangem via WalletConnect in Squads and tap the card to approve, then grant this Budu wallet a USDC spending limit.",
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
