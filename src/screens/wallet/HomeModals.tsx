import { useEffect, useRef } from "react";
import { AnimatePresence, motion } from "framer-motion";
import type { Account, Balances, CustomToken, PaymentRequest, SessionStatus, WalletStatus } from "@/lib/types";
import type { BalanceScope } from "@/lib/useBalances";
import type { ChainConfig } from "@/lib/chain";
import { ChainProvider } from "@/lib/chain";
import type { RailPage } from "@/screens/WindowHome";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { modalCard, modalOverlay, secondaryBtn } from "@/components/ui";
import { AccountSheet } from "@/components/AccountSheet";
import { AddTokenSheet } from "@/components/AddTokenSheet";
import { BackupNag, LockBanner, SettingsBrokenBanner } from "@/components/banners";
import { PaymentApprovalModal } from "@/components/PaymentApprovalModal";
import { ReceiveCard } from "@/components/ReceiveCard";
import { SealAlert, UnlockPrompt } from "@/components/SealDialogs";
import { SendSheet } from "@/components/SendSheet";
import { SessionBar, UnlockSessionModal } from "@/components/SessionBar";
import { VaultTopupSheet } from "@/components/VaultTopupSheet";

export function WalletModalHost({
  chain,
  topBlockingModal,
  approvalOpen,
  unlockPromptOpen,
  setSealAlertOpen,
  setUnlockPromptOpen,
  pending,
  locked,
  activeChainId,
  balances,
  balanceScope,
  accounts,
  onApprovalResolved,
  children,
}: {
  chain: ChainConfig;
  topBlockingModal: boolean;
  approvalOpen: boolean;
  unlockPromptOpen: boolean;
  setSealAlertOpen: (open: boolean) => void;
  setUnlockPromptOpen: (open: boolean) => void;
  pending: PaymentRequest | null;
  locked: boolean;
  activeChainId: number | null;
  balances: Balances | null;
  balanceScope: BalanceScope | null;
  accounts: Account[];
  onApprovalResolved: () => void;
  children: React.ReactNode;
}) {
  // 결제 승인 팝업은 어떤 하위 화면(백업/설정/내역) 위에도 떠야 하므로 모든 반환을 감싼다.
  // 최상단 모달(결제 승인 > 잠금 해제 > 설정 보호) 하나만 포커스를 받고 아래 층은 `inert` 로 막는다.
  return (
    <ChainProvider value={chain}>
      <div className="min-h-screen w-full" inert={topBlockingModal ? true : undefined}>
        {children}
      </div>
      {/* 설정 보호 — 평소엔 안 보인다. 승인 시트가 그 위에 뜨도록 앞에 둔다. */}
      <SealAlert onOpenChange={setSealAlertOpen} suspended={approvalOpen || unlockPromptOpen} />
      <UnlockPrompt onOpenChange={setUnlockPromptOpen} suspended={approvalOpen} />
      <AnimatePresence>
        {approvalOpen && pending && (
          <PaymentApprovalModal
            key={`${pending.id}:${JSON.stringify(pending)}`}
            request={pending}
            locked={locked}
            activeChainId={activeChainId}
            balances={balances}
            balanceScope={balanceScope}
            accounts={accounts}
            onResolved={onApprovalResolved}
          />
        )}
      </AnimatePresence>
    </ChainProvider>
  );
}

export function WalletNotices({
  lockError,
  locked,
  toggleLock,
  session,
  onUnlockSession,
  lockSession,
  backedUp,
  onBackup,
  settingsBroken,
}: {
  lockError: string | null;
  locked: boolean;
  toggleLock: () => void;
  session: SessionStatus;
  onUnlockSession: () => void;
  lockSession: () => void;
  backedUp: boolean;
  onBackup: () => void;
  settingsBroken: boolean;
}) {
  return (
    <>
      {lockError && (
        <p role="alert" className="w-full rounded-[var(--radius-card)] bg-[var(--color-danger-tint)] px-4 py-3 text-sm text-[var(--color-danger)] break-words">
          {lockError}
        </p>
      )}
      {locked && <LockBanner onUnlock={toggleLock} />}
      {!locked && (Number(session.auto_limit) > 0 || session.unlocked) && (
        <SessionBar session={session} onUnlock={onUnlockSession} onLock={lockSession} />
      )}
      {!backedUp && <BackupNag onBackup={onBackup} />}
      {settingsBroken && <SettingsBrokenBanner />}
    </>
  );
}

export function UnsavedLeaveDialog({
  leaveTo,
  onCancel,
  onDiscard,
}: {
  leaveTo: RailPage | null;
  onCancel: () => void;
  onDiscard: (target: RailPage) => void;
}) {
  return (
    <AnimatePresence>
      {leaveTo && (
        <motion.div
          key="leave"
          className={modalOverlay}
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
        >
          <div className={cn(modalCard, "px-6 py-6")} role="alertdialog" aria-modal="true">
            <p className="text-md font-semibold">{t("저장하지 않은 변경이 있습니다", "You have unsaved changes")}</p>
            <p className="mt-2 text-md leading-relaxed text-[var(--color-ink-500)]">
              {t("지금 떠나면 바꾼 설정이 사라집니다.", "Leaving now discards the settings you changed.")}
            </p>
            <div className="mt-5 grid grid-cols-2 gap-2">
              <button type="button" autoFocus className={secondaryBtn} onClick={onCancel}>
                {t("돌아가기", "Go back")}
              </button>
              <button
                type="button"
                // 보라는 돈이 걸린 곳에만 — 버리기는 붉은 글자의 보통 단추.
                className={cn(secondaryBtn, "text-[var(--color-danger)]")}
                onClick={() => onDiscard(leaveTo)}
              >
                {t("저장하지 않기", "Don't save")}
              </button>
            </div>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

export function HomeModals({
  mode,
  setMode,
  address,
  balances,
  topBlockingModal,
  onSendBusyChange,
  onRefreshBalances,
  onOpenVaultSettings,
  showUnlock,
  setShowUnlock,
  session,
  unlockSession,
  showAccounts,
  setShowAccounts,
  accounts,
  active,
  onWalletChange,
  showAddToken,
  setShowAddToken,
  customTokens,
  onTokenAdded,
}: {
  mode: "balance" | "receive" | "send" | "vault";
  setMode: (m: "balance" | "receive" | "send" | "vault") => void;
  address: string;
  balances: Balances | null;
  topBlockingModal: boolean;
  onSendBusyChange: (b: boolean) => void;
  onRefreshBalances: () => void;
  onOpenVaultSettings: () => void;
  showUnlock: boolean;
  setShowUnlock: (v: boolean) => void;
  session: SessionStatus;
  unlockSession: (pw: string) => Promise<void>;
  showAccounts: boolean;
  setShowAccounts: (v: boolean) => void;
  accounts: Account[];
  active: number;
  onWalletChange: (next: WalletStatus) => void;
  showAddToken: boolean;
  setShowAddToken: (v: boolean) => void;
  customTokens: CustomToken[];
  onTokenAdded: () => void;
}) {
  return (
    <AnimatePresence>
      {mode === "receive" && (
        <ReceiveModal key="receive" address={address} suspended={topBlockingModal} onClose={() => setMode("balance")} />
      )}
      {mode === "send" && (
        <SendSheet
          key="send"
          from={address}
          sol={balances?.sol}
          usdc={balances?.usdc}
          suspended={topBlockingModal}
          onBusyChange={onSendBusyChange}
          onClose={() => setMode("balance")}
          onSent={onRefreshBalances}
        />
      )}
      {mode === "vault" && (
        <VaultTopupSheet
          key="vault-topup"
          address={address}
          sol={balances?.sol}
          usdc={balances?.usdc}
          suspended={topBlockingModal}
          onBusyChange={onSendBusyChange}
          onOpenVaultSettings={onOpenVaultSettings}
          onClose={() => setMode("balance")}
          onDone={onRefreshBalances}
        />
      )}
      {showUnlock && (
        <UnlockSessionModal
          autoLimit={session.auto_limit}
          suspended={topBlockingModal}
          onUnlock={unlockSession}
          onClose={() => setShowUnlock(false)}
        />
      )}
      {showAccounts && (
        <AccountSheet
          key="accounts"
          accounts={accounts}
          active={active}
          suspended={topBlockingModal}
          onWalletChange={onWalletChange}
          onClose={() => setShowAccounts(false)}
        />
      )}
      {showAddToken && (
        <AddTokenSheet
          key="add-token"
          customTokens={customTokens}
          suspended={topBlockingModal}
          onAdded={onTokenAdded}
          onClose={() => setShowAddToken(false)}
        />
      )}
    </AnimatePresence>
  );
}

function ReceiveModal({
  address,
  suspended,
  onClose,
}: {
  address: string;
  suspended: boolean;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useFocusTrap(ref, !suspended);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (suspended || e.key !== "Escape") return;
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [suspended, onClose]);

  return (
    <motion.div
      className={modalOverlay}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-label={t("받기", "Receive")}
        tabIndex={-1}
        className="w-full max-w-sm my-auto outline-none"
      >
        <ReceiveCard address={address} onClose={onClose} />
      </div>
    </motion.div>
  );
}
