import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence } from "framer-motion";
import { Maximize2, ShieldAlert, ShieldCheck } from "lucide-react";
import type { Account, AgentStatus, Balances, JobView, PaymentRequest, SessionStatus } from "@/lib/types";
import type { ChainConfig } from "@/lib/chain";
import { cn } from "@/lib/cn";
import { accountName } from "@/lib/format";
import { t } from "@/lib/i18n";
import { isApprover } from "@/lib/win";
import { ActionButton, HeaderIconButton, shell } from "@/components/ui";
import { ApprovalElsewhereBanner, LockBanner } from "@/components/banners";
import { BalanceCard } from "@/components/BalanceCard";
import { JobBar } from "@/components/JobBar";
import { SessionBar, UnlockSessionModal } from "@/components/SessionBar";

/** 메뉴바 팝오버 = 미니: 잔액 · 작업 바 · 「창 열기」. 내역·설정·백업·연결·도움말은 큰 창에서.
 *  남긴 둘 — 긴급 잠금 단추와 자율 결제 바 — 는 «돈을 지금 멈추는» 손잡이라 메뉴바에서 한 번에 닿아야 한다. */
export function PopoverView({
  account,
  address,
  chain,
  agent,
  locked,
  lockError,
  toggleLock,
  pending,
  jobHere,
  endedHere,
  endJob,
  resumeJob,
  session,
  lockSession,
  showUnlock,
  setShowUnlock,
  topBlockingModal,
  unlockSession,
  copied,
  onCopy,
  balances,
  balanceError,
  refreshing,
  onRefresh,
}: {
  account: Account;
  address: string;
  chain: ChainConfig;
  agent: AgentStatus;
  locked: boolean;
  lockError: string | null;
  toggleLock: () => void;
  pending: PaymentRequest | null;
  jobHere: JobView | null;
  endedHere: JobView | null;
  endJob: () => void;
  resumeJob: () => void;
  session: SessionStatus;
  lockSession: () => void;
  showUnlock: boolean;
  setShowUnlock: (v: boolean) => void;
  topBlockingModal: boolean;
  unlockSession: (pw: string) => Promise<void>;
  copied: boolean;
  onCopy: () => void;
  balances: Balances | null;
  balanceError: string | null;
  refreshing: boolean;
  onRefresh: () => void;
}) {
  return (
    <main className={shell}>
      <div className="w-full max-w-md flex flex-col gap-4">
        <header className="flex items-center justify-between text-sm">
          {/* 지금 어느 계정·어느 체인인지가 잔액보다 먼저. */}
          <div className="flex min-w-0 items-center gap-2 text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] font-semibold">
            <span className="inline-block w-1.5 h-1.5 rounded-full bg-[var(--color-ok)]" aria-hidden />
            <span className="truncate">{accountName(account)}</span>
            <span
              className={cn(
                "shrink-0 inline-flex items-center gap-1.5",
                chain.testnet ? "font-normal text-[var(--color-ink-500)]" : "font-semibold text-[var(--color-ok)]",
              )}
            >
              <span>·</span>
              <span
                aria-hidden
                className={cn(
                  "w-1.5 h-1.5 rounded-full",
                  chain.testnet ? "bg-[var(--color-ink-300)]" : "bg-[var(--color-ok)]",
                )}
              />
              <span>{chain.name}</span>
            </span>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <span
              className={cn(
                "mr-1 inline-flex items-center gap-1.5",
                agent.connected ? "text-[var(--color-ok)]" : "text-[var(--color-ink-300)]",
              )}
            >
              <span className={cn("w-1.5 h-1.5 rounded-full", agent.connected ? "bg-[var(--color-ok)]" : "bg-[var(--color-ink-300)]")} aria-hidden />
              {agent.connected ? agent.client || t("AI 연결됨", "AI connected") : t("AI 연결 안 됨", "AI not connected")}
            </span>
            <HeaderIconButton
              onClick={toggleLock}
              label={
                locked
                  ? t("긴급 잠금 해제", "Turn off emergency lock")
                  : t("긴급 잠금 (모든 결제 즉시 차단)", "Emergency lock (blocks every payment at once)")
              }
              tone={locked ? "danger" : "default"}
            >
              {locked ? <ShieldAlert size={14} /> : <ShieldCheck size={14} />}
            </HeaderIconButton>
          </div>
        </header>

        {lockError && (
          <p role="alert" className="w-full rounded-[var(--radius-card)] bg-[var(--color-danger-tint)] px-4 py-3 text-sm text-[var(--color-danger)] break-words">
            {lockError}
          </p>
        )}
        {!isApprover && pending && <ApprovalElsewhereBanner />}
        {locked && <LockBanner onUnlock={toggleLock} />}
        {!locked && (jobHere || endedHere) && (
          <JobBar job={(jobHere ?? endedHere)!} ended={!jobHere} onEnd={endJob} onResume={resumeJob} />
        )}
        {!locked && (Number(session.auto_limit) > 0 || session.unlocked) && (
          <SessionBar session={session} onUnlock={() => setShowUnlock(true)} onLock={lockSession} />
        )}
      </div>

      <div className="w-full max-w-md">
        <BalanceCard
          address={address}
          copied={copied}
          onCopy={onCopy}
          balances={balances}
          balanceError={balanceError}
          refreshing={refreshing}
          onRefresh={onRefresh}
        />
      </div>

      <div className="w-full max-w-md">
        <ActionButton
          icon={<Maximize2 size={15} />}
          label={t("창 열기", "Open window")}
          onClick={() => invoke("open_app_window").catch(() => {})}
          active={false}
        />
      </div>

      <AnimatePresence>
        {showUnlock && (
          <UnlockSessionModal autoLimit={session.auto_limit} suspended={topBlockingModal} onUnlock={unlockSession} onClose={() => setShowUnlock(false)} />
        )}
      </AnimatePresence>
    </main>
  );
}
