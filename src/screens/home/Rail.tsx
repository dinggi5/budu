import {
  Database,
  HelpCircle,
  History,
  Home,
  KeyRound,
  Landmark,
  Plug,
  Settings as SettingsIcon,
  ShieldAlert,
  ShieldCheck,
} from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";

export type RailPage = "home" | "vault" | "history" | "sellers" | "connect" | "backup" | "settings" | "help";

/** 큰 창의 왼쪽 레일. 위 = 보는 곳, 아래(빈자리 뒤) = 지갑을 지키는 것(잠금·백업·도움말·설정). */
export function Rail({
  page,
  onPage,
  locked,
  onToggleLock,
  backedUp,
  hasVault = false,
}: {
  page: RailPage;
  onPage: (p: RailPage) => void;
  locked: boolean;
  onToggleLock: () => void;
  backedUp: boolean;
  hasVault?: boolean;
}) {
  return (
    // 위 60px = 신호등 자리. 끌기 띠(App 의 DragStrip, h-8)는 그 안에만 걸친다.
    // 오른쪽 선은 신호등 아래(56px)부터 — 창 맨 위부터 그으면 초록 원 옆을 스쳐 엉성하다.
    <nav className="relative h-screen w-16 shrink-0 flex flex-col items-center gap-1.5 pt-[60px] pb-4">
      <span aria-hidden className="absolute right-0 top-14 bottom-0 w-px bg-[var(--color-ivory-300)] dark:bg-[var(--color-night-700)]" />
      <RailButton on={page === "home"} onClick={() => onPage("home")} label={t("홈", "Home")}>
        <Home size={18} />
      </RailButton>
      {hasVault && (
        <RailButton on={page === "vault"} onClick={() => onPage("vault")} label={t("비즈니스", "Business")}>
          <Landmark size={18} />
        </RailButton>
      )}
      <RailButton on={page === "history"} onClick={() => onPage("history")} label={t("결제 내역", "Payments")}>
        <History size={18} />
      </RailButton>
      <RailButton on={page === "sellers"} onClick={() => onPage("sellers")} label={t("데이터 구매처", "Data sources")}>
        <Database size={18} />
      </RailButton>
      <RailButton on={page === "connect"} onClick={() => onPage("connect")} label={t("AI 연결", "Connect AI")}>
        <Plug size={18} />
      </RailButton>
      <div className="flex-1" />
      <RailButton
        on={false}
        onClick={onToggleLock}
        label={
          locked
            ? t("긴급 잠금 해제", "Turn off emergency lock")
            : t("긴급 잠금 (모든 결제 즉시 차단)", "Emergency lock (blocks every payment at once)")
        }
        danger={locked}
      >
        {locked ? <ShieldAlert size={18} /> : <ShieldCheck size={18} />}
      </RailButton>
      <RailButton
        on={page === "backup"}
        onClick={() => onPage("backup")}
        label={t("시드 백업", "Back up your words")}
        dot={!backedUp}
      >
        <KeyRound size={18} />
      </RailButton>
      <RailButton on={page === "help"} onClick={() => onPage("help")} label={t("도움말", "Help")}>
        <HelpCircle size={18} />
      </RailButton>
      <RailButton on={page === "settings"} onClick={() => onPage("settings")} label={t("설정", "Settings")}>
        <SettingsIcon size={18} />
      </RailButton>
    </nav>
  );
}

function RailButton({
  on,
  onClick,
  label,
  danger,
  dot,
  children,
}: {
  on: boolean;
  onClick: () => void;
  label: string;
  danger?: boolean;
  /** 해야 할 일이 남았다(백업 안 함) — 작은 점 하나. */
  dot?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      aria-current={on ? "page" : undefined}
      className={cn(
        "group relative w-10 h-10 rounded-[10px] grid place-items-center transition-colors duration-[var(--duration-fast)]",
        on
          ? "bg-[var(--color-ivory-200)] text-[var(--color-ink-900)] dark:bg-[var(--color-night-700)] dark:text-[var(--color-night-ink)]"
          : "text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]",
        danger && "text-[var(--color-danger)] hover:text-[var(--color-danger-active)]",
      )}
    >
      {children}
      {dot && <span className="absolute top-2 right-2 w-1.5 h-1.5 rounded-full bg-[var(--color-danger)]" aria-hidden />}
      {/* 이름 툴팁 — 브라우저 기본 title 은 늦게 뜨고 WebKit 에선 안 뜰 때도 있어 직접 그린다. */}
      <span
        aria-hidden
        className={cn(
          "pointer-events-none absolute left-full ml-2.5 top-1/2 -translate-y-1/2 z-50 whitespace-nowrap",
          "rounded-[8px] px-2.5 py-1.5 text-sm font-semibold shadow-[var(--shadow-lift)]",
          "bg-[var(--color-ink-900)] text-white dark:bg-[var(--color-night-ink)] dark:text-[var(--color-ink-900)]",
          "opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100 transition-opacity duration-[var(--duration-fast)] group-hover:delay-300",
        )}
      >
        {label}
      </span>
    </button>
  );
}
