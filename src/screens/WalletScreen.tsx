// 지갑 메인 화면 — 1초 폴링(AI 연결·세션·결제 요청)과 화면 고르기.
// 큰 창 = 레일 + 장부 페이지(홈·작업·내역·판매자). 팝오버 = 미니(잔액·작업 바·「창 열기」) — 나머지는 큰 창에서.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import type { Account, Settings, SpendView, WalletStatus } from "@/lib/types";
import { chainFromId, switchActiveChain } from "@/lib/chain";
import { useCopy } from "@/lib/useCopy";
import { Rail, WindowHome } from "@/screens/WindowHome";
import { BackupFlow } from "@/screens/BackupFlow";
import { ConnectScreen } from "@/screens/ConnectScreen";
import { HelpScreen } from "@/screens/HelpScreen";
import { VaultPage } from "@/screens/VaultPage";
import { LedgerPage } from "@/screens/ledger/LedgerPage";
import { SellersPage } from "@/screens/ledger/SellersPage";
import { usePref } from "@/components/win";
import { SettingsScreen } from "@/screens/SettingsScreen";
import { isApprover, isWindow } from "@/lib/win";
import { PrivacyCtx } from "@/lib/privacy";
import { HelpProvider } from "@/components/HelpTip";
import { notifySync } from "@/lib/sync";
import { useBalances } from "@/lib/useBalances";
import { useBusinessMode, useVaultConfig } from "@/lib/vault";
import { useBootUpdateCheck } from "@/lib/useUpdater";
import { HISTORY_PAGE, useHistory } from "@/lib/useHistory";
import { useWalletPolling } from "./wallet/useWalletPolling";
import { useWalletNav } from "./wallet/useWalletNav";
import { useWalletSync } from "./wallet/useWalletSync";
import { PopoverView } from "./wallet/PopoverView";
import { HomeModals, UnsavedLeaveDialog, WalletModalHost, WalletNotices } from "./wallet/HomeModals";

type Mode = "balance" | "receive" | "send" | "vault";

export function WalletScreen({
  address,
  initialBackedUp,
  accounts,
  active,
  onWalletChange,
}: {
  /** 활성 계정의 주소 — 계정을 바꾸면 이 값이 바뀌고 잔액·내역이 따라온다. */
  address: string;
  initialBackedUp: boolean;
  accounts: Account[];
  active: number;
  onWalletChange: (next: WalletStatus) => void;
}) {
  const [mode, setMode] = useState<Mode>("balance");
  useBootUpdateCheck(isWindow);
  // 활성 계정 객체 — 목록에 없으면(있을 수 없지만) 주소만으로 만든다.
  const account: Account =
    accounts.find((a) => a.index === active) ?? { index: active, address, label: "" };
  const [copied, copy, copiedText] = useCopy();
  const [settings, setSettings] = useState<Settings | null>(null);
  const {
    balances, balanceScope, setBalances, customTokens, setCustomTokens, tokenBalances,
    setTokenBalances, balanceError, setBalanceError, refreshing, refreshTokens,
    refreshBalances, refreshBalancesSilent, removeCustomToken,
  } = useBalances(address, settings?.chain_id);
  const [showAddToken, setShowAddToken] = useState(false);
  const [backedUp, setBackedUp] = useState(initialBackedUp);
  // 다른 창에서 백업을 마쳤으면 App 이 다시 읽은 값이 여기로 내려온다. 내려가는 쪽(true → false)은
  // 없다 — 백업 표식은 지우는 길이 없다.
  useEffect(() => {
    if (initialBackedUp) setBackedUp(true);
  }, [initialBackedUp]);
  // 설정 파일이 있는데 못 읽는 중인가 — 그때 위 settings 는 기본값이고, 그 사실을 배너로 알린다.
  const [settingsBroken, setSettingsBroken] = useState(false);
  const { vaultConfig, reloadVault } = useVaultConfig(settings?.chain_id, address);
  const [spend, setSpend] = useState<SpendView | null>(null);
  const { history, historyChainId, setHistory, historyLimit, historyMore, loadHistory, setHistoryPage } = useHistory(settings?.chain_id, address);
  const sendBusyRef = useRef(false);
  const onReclaimBusyChange = useCallback((b: boolean) => { sendBusyRef.current = b; }, []);
  const [sealAlertOpen, setSealAlertOpen] = useState(false);
  const [unlockPromptOpen, setUnlockPromptOpen] = useState(false);
  const [showUnlock, setShowUnlock] = useState(false);
  const [showAccounts, setShowAccounts] = useState(false);

  // 한도 설정 + 오늘 사용액 (송금 후 갱신).
  const loadLimits = useCallback(async () => {
    await Promise.all([
      invoke<Settings>("get_settings").then(setSettings).catch(() => {}),
      invoke<boolean>("settings_file_broken").then(setSettingsBroken).catch(() => {}),
      // 장부를 못 읽으면 null — 「오늘 남은 한도」를 꽉 찬 값으로 보이지 않게(결제는 백엔드가 막는다).
      invoke<SpendView>("get_today_spend").then(setSpend).catch(() => setSpend(null)),
    ]);
  }, []);

  const onBusinessPersisted = useCallback(() => { void loadLimits(); notifySync(); }, [loadLimits]);
  const business = useBusinessMode(settings, settingsBroken, !!vaultConfig, onBusinessPersisted);

  const hideBalances = Boolean(settings?.hide_balances);
  const toggleHideBalances = useCallback(() => {
    const next = !hideBalances;
    setSettings((prev) => (prev ? { ...prev, hide_balances: next } : prev));
    void invoke("set_hide_balances", { on: next }).then(() => { loadLimits(); notifySync(); }).catch(() => loadLimits());
  }, [hideBalances, loadLimits]);

  const nav = useWalletNav({ loadLimits, setHistoryPage });
  const {
    locked, setLocked, lockError, pending, setPending, agent, session,
    jobView, endedJob, toggleLock, unlockSession, lockSession, endJob, resumeJob,
  } = useWalletPolling({ refreshBalances, loadLimits, loadHistory });

  // 활성 체인 — settings.chain_id 로 파생. ChainProvider 로 내려준다.
  const chain = chainFromId(settings?.chain_id);
  // 예산은 연 체인·계정에서만 쓰인다(job/grant.rs matches) — 다른 체인·계정을 보는 동안 «열린 작업 · N 남음» 을 보이면 거짓이다
  //. 판매자 화면·승인 시트는 원래 이렇게 걸렀고, 장부·패널·홈·작업 바도 같은 값을 쓴다.
  const jobHere =
    jobView != null && jobView.chain_id === chain.id && jobView.from.trim() === address.trim() ? jobView : null;
  // 방금 끝낸 예산 — 실수로 눌렀을 때 «다시 열기» 로 되돌린다(백엔드 job/grant.rs RESUME_SECS 동안). 열린 예산이 생기면 사라진다.
  const endedHere =
    !jobHere && endedJob != null && endedJob.chain_id === chain.id && endedJob.from.trim() === address.trim() ? endedJob : null;

  const setModeBalance = useCallback(() => setMode("balance"), []);
  useWalletSync({
    address,
    settings,
    sendBusyRef,
    setModeBalance,
    setBalances,
    setCustomTokens,
    setTokenBalances,
    setBalanceError,
    setHistory,
    setLocked,
    refreshBalances,
    refreshBalancesSilent,
    loadLimits,
    loadHistory,
  });

  const approvalOpen = !!pending && isApprover;
  const topBlockingModal = approvalOpen || sealAlertOpen || unlockPromptOpen;

  const withModal = (node: React.ReactNode) => (
    <WalletModalHost
      chain={chain}
      topBlockingModal={topBlockingModal}
      approvalOpen={approvalOpen}
      unlockPromptOpen={unlockPromptOpen}
      setSealAlertOpen={setSealAlertOpen}
      setUnlockPromptOpen={setUnlockPromptOpen}
      pending={pending}
      locked={locked}
      activeChainId={settings ? settings.chain_id : null}
      balances={balances}
      balanceScope={balanceScope}
      accounts={accounts}
      onApprovalResolved={() => {
        setPending(null);
        void refreshBalances();
        loadLimits();
        loadHistory();
        notifySync();
      }}
    >
      <PrivacyCtx.Provider value={{ hideBalances, toggleHideBalances }}>
        <HelpProvider openHelp={isWindow ? (topic) => { if (sendBusyRef.current) return; setMode("balance"); nav.openHelp(topic); } : undefined}>
          {node}
        </HelpProvider>
      </PrivacyCtx.Provider>
    </WalletModalHost>
  );

  // 오른쪽 작업 패널은 홈에만 있다 — 다른 페이지에 끼우면 그 페이지의 폭을 먹는다(시드 백업 단이 한 글자 폭으로 눌렸다).
  // 장부엔 왼쪽 작업 단이 같은 일을 한다. 홈에선 기본으로 열려 있고, 오른쪽 위 네모 단추 하나로 닫고 연다.
  const [homePanel, setHomePanel] = usePref<"open" | "closed">("homePanel", "open");
  const framed = (node: React.ReactNode) =>
    isWindow ? (
      <div className="flex h-screen">
        <Rail page={nav.railPage} onPage={nav.goPage} locked={locked} onToggleLock={toggleLock} backedUp={backedUp} />
        {/* 사이드바로 페이지를 바꿀 때만 다시 그린다(같은 페이지 안의 갱신은 페이드 없이). 짧고 작게 — 0.14s, 4px. */}
        <motion.div
          key={nav.railPage}
          className="flex-1 min-w-0 flex"
          initial={{ opacity: 0, y: 4 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.14, ease: [0.4, 0, 0.2, 1] }}
        >
          {node}
        </motion.div>
        <UnsavedLeaveDialog leaveTo={nav.leaveTo} onCancel={() => nav.setLeaveTo(null)} onDiscard={(p) => { nav.setLeaveTo(null); nav.leavePage(p); }} />
      </div>
    ) : (
      node
    );

  // 시드 백업 화면 (헤더 버튼 또는 경고 배너에서 진입) — 비번 입력부터 시작.
  if (nav.showBackup) {
    return withModal(
      framed(
        <BackupFlow
          mode="review"
          onComplete={() => {
            setBackedUp(true);
            nav.setShowBackup(false);
            notifySync();
          }}
          onExit={() => nav.setShowBackup(false)}
        />,
      ),
    );
  }

  // 설정 화면.
  if (nav.showSettings) {
    return withModal(
      framed(
        <SettingsScreen
          current={settings}
          accounts={accounts}
          suspended={topBlockingModal}
          initialGroup={nav.settingsGroup}
          onGuard={nav.onSettingsGuard}
          onSaved={() => { loadLimits(); reloadVault(); notifySync(); }}
          onClose={() => {
            nav.setShowSettings(false);
            nav.setSettingsGroup(undefined);
            loadLimits();
            reloadVault();
            notifySync();
          }}
        />,
      ),
    );
  }

  // 판매자 — 큰 창 전용.
  // 읽어 온 내역이 꽉 찼으면 더 오래된 기록이 있을 수 있다 — 합계가 «최근 N건 기준» 임을 말한다.
  const partial = history && historyMore ? history.length : undefined;
  // 작업 내역(장부) — 큰 창 전용(팝오버 미니엔 들어오는 길이 없다). 왼쪽 단이 작업 목록이라 오른쪽 패널은 없다.
  if (nav.showHistory) {
    return withModal(
      framed(
        <LedgerPage
          entries={history}
          historyChainId={historyChainId}
          job={jobHere}
          locked={locked}
          scope={nav.ledgerScope}
          onScope={nav.setLedgerScope}
          onEnd={endJob}
          ended={endedHere}
          onResume={resumeJob}
          onMore={partial ? () => setHistoryPage(historyLimit + HISTORY_PAGE) : undefined}
          partial={partial}
          suspended={topBlockingModal}
        />,
      ),
    );
  }
  if (nav.showVault) {
    return withModal(
      framed(
        <VaultPage
          businessMode={business.on}
          businessLoading={business.loading}
          onEnableBusiness={business.enable}
          address={address}
          sol={balances?.sol}
          usdc={balances?.usdc}
          suspended={topBlockingModal}
          onVaultChanged={reloadVault}
          onTopupDone={() => void refreshBalances()}
        />,
      ),
    );
  }
  if (nav.showSellers) {
    return withModal(
      framed(<SellersPage entries={history} job={jobHere} partial={partial} address={address} suspended={topBlockingModal} />),
    );
  }
  if (nav.showHelp) {
    return withModal(framed(<HelpScreen initialTopic={nav.helpTopic} />));
  }
  if (nav.showConnect) {
    return withModal(framed(<ConnectScreen />));
  }

  if (isWindow) {
    const anyNotice =
      !!lockError || locked || Number(session.auto_limit) > 0 || session.unlocked || !backedUp || settingsBroken;
    return withModal(
      <>
        {framed(
          <WindowHome
            account={account}
            onAccounts={() => setShowAccounts(true)}
            balances={balances}
            balanceError={balanceError}
            refreshing={refreshing}
            onRefresh={() => void refreshBalances()}
            agent={agent}
            onConnect={() => nav.goPage("connect")}
            onNetwork={() => { nav.setSettingsGroup("network"); nav.goPage("settings"); }}
            onSwitchChain={async (id) => {
              if (!settings || settingsBroken || sendBusyRef.current) return;
              await switchActiveChain(settings, id);
              await loadLimits(); notifySync();
            }}
            settings={settings}
            settingsBroken={settingsBroken}
            spend={spend}
            job={jobHere}
            locked={locked}
            onEndJob={endJob}
            endedJob={endedHere}
            onResumeJob={resumeJob}
            history={history}
            onOpenJob={nav.openJob}
            onReceive={() => setMode("receive")}
            onSend={() => setMode("send")}
            hasVault={!!vaultConfig}
            onVaultTopup={() => setMode("vault")}
            customTokens={customTokens}
            tokenBalances={tokenBalances}
            onAddToken={() => setShowAddToken(true)}
            onRemoveToken={(mint, expectedChainId) => void removeCustomToken(mint, expectedChainId)}
            onReclaimBusyChange={onReclaimBusyChange}
            suspended={topBlockingModal}
            panelOpen={homePanel === "open"}
            onPanel={(o) => setHomePanel(o ? "open" : "closed")}
            notices={
              anyNotice ? (
                <WalletNotices
                  lockError={lockError}
                  locked={locked}
                  toggleLock={toggleLock}
                  session={session}
                  onUnlockSession={() => setShowUnlock(true)}
                  lockSession={lockSession}
                  backedUp={backedUp}
                  onBackup={() => nav.setShowBackup(true)}
                  settingsBroken={settingsBroken}
                />
              ) : null
            }
          />,
        )}
        <HomeModals
          mode={mode}
          setMode={setMode}
          address={address}
          balances={balances}
          topBlockingModal={topBlockingModal}
          onSendBusyChange={(b) => { sendBusyRef.current = b; }}
          onRefreshBalances={() => void refreshBalances()}
          onOpenVaultSettings={() => { setMode("balance"); nav.goPage("vault"); }}
          showUnlock={showUnlock}
          setShowUnlock={setShowUnlock}
          session={session}
          unlockSession={unlockSession}
          showAccounts={showAccounts}
          setShowAccounts={setShowAccounts}
          accounts={accounts}
          active={active}
          onWalletChange={onWalletChange}
          showAddToken={showAddToken}
          setShowAddToken={setShowAddToken}
          customTokens={customTokens}
          onTokenAdded={() => { void refreshTokens(); notifySync(); }}
        />
      </>,
    );
  }

  return withModal(
    <PopoverView
      account={account}
      address={address}
      chain={chain}
      agent={agent}
      locked={locked}
      lockError={lockError}
      toggleLock={toggleLock}
      pending={pending}
      jobHere={jobHere}
      endedHere={endedHere}
      endJob={endJob}
      resumeJob={resumeJob}
      session={session}
      lockSession={lockSession}
      showUnlock={showUnlock}
      setShowUnlock={setShowUnlock}
      topBlockingModal={topBlockingModal}
      unlockSession={unlockSession}
      copied={copied && copiedText === address}
      onCopy={() => void copy(address)}
      balances={balances}
      balanceError={balanceError}
      refreshing={refreshing}
      onRefresh={refreshBalances}
    />,
  );
}
