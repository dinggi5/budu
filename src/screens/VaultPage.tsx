// 전용 «비즈니스» 화면 — 왼쪽 회사 금고(연결 · 요약 · 이름 수정 · 입금 QR · 충전 · 연결 해제) + 회사 신원 /
// 오른쪽 320px 패널(서명자 구성 · 충전 기록 · 온체인 주소).

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "framer-motion";
import { PanelRight } from "lucide-react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { t } from "@/lib/i18n";
import { notifySync, useSync } from "@/lib/sync";
import { modalOverlay } from "@/components/ui";
import { IconButton, PageTitle, usePref } from "@/components/win";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { VaultHelpTip } from "@/components/HelpTip";
import { ReceiveCard } from "@/components/ReceiveCard";
import { VaultTopupSheet } from "@/components/VaultTopupSheet";
import { VaultConnectForm } from "@/screens/settings/VaultConnectForm";
import { IdentitySection } from "@/screens/settings/Identity";
import { BizPrivacySection } from "@/screens/settings/BizPrivacy";
import {
  clearCachedVaultView,
  getCachedVaultView,
  getVaultCacheEpoch,
  setCachedVaultView,
  type VaultConfig,
  type VaultStatusView,
  type VaultTopupRecord,
} from "@/lib/vault";
import { VaultCardSkeleton, VaultSummaryCard } from "./vault/VaultCard";
import { VaultSidePanel } from "./vault/VaultSidePanel";
import { BusinessIntro } from "./vault/BusinessIntro";

export function VaultPage({
  businessMode,
  businessLoading = false,
  onEnableBusiness,
  address,
  sol,
  usdc,
  suspended = false,
  onVaultChanged,
  onTopupDone,
}: {
  businessMode: boolean;
  businessLoading?: boolean;
  onEnableBusiness: () => Promise<void>;
  address: string;
  sol?: string;
  usdc?: string;
  suspended?: boolean;
  onVaultChanged: () => void;
  onTopupDone: () => void;
}) {
  if (businessLoading) {
    return <div className="h-screen min-w-0 flex-1 bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]" />;
  }
  if (!businessMode) {
    return <BusinessIntro onEnable={onEnableBusiness} />;
  }
  return (
    <VaultWorkspace
      address={address}
      sol={sol}
      usdc={usdc}
      suspended={suspended}
      onVaultChanged={onVaultChanged}
      onTopupDone={onTopupDone}
    />
  );
}

function VaultWorkspace({
  address,
  sol,
  usdc,
  suspended = false,
  onVaultChanged,
  onTopupDone,
}: {
  address: string;
  sol?: string;
  usdc?: string;
  suspended?: boolean;
  onVaultChanged: () => void;
  onTopupDone: () => void;
}) {
  const chain = useChain();
  const [panelPref, setPanelPref] = usePref<"open" | "closed">("vaultPanel", "open");
  const panelOpen = panelPref === "open";
  const cached = getCachedVaultView(chain.id, address);
  const [config, setConfig] = useState<VaultConfig | null | undefined>(cached ? cached.config : undefined);
  const [view, setView] = useState<VaultStatusView | null>(cached);
  const [topups, setTopups] = useState<VaultTopupRecord[]>([]);
  const [loading, setLoading] = useState(!cached);
  const [error, setError] = useState("");
  const [showTopup, setShowTopup] = useState(false);
  const [showDeposit, setShowDeposit] = useState(false);
  const [confirmDisconnect, setConfirmDisconnect] = useState(false);
  const depositRef = useRef<HTMLDivElement>(null);
  useFocusTrap(depositRef, showDeposit && !suspended);

  useEffect(() => {
    if (!showDeposit || suspended) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setShowDeposit(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [showDeposit, suspended]);

  const loadSeq = useRef(0);
  const scopeRef = useRef({ chainId: chain.id, address });
  scopeRef.current = { chainId: chain.id, address };

  const load = useCallback(async () => {
    const seq = ++loadSeq.current;
    const epoch = getVaultCacheEpoch();
    const cid = scopeRef.current.chainId;
    const addr = scopeRef.current.address;
    setLoading(true);
    setError("");
    try {
      const cfg = await invoke<VaultConfig | null>("get_vault_config", { expectedWallet: addr });
      if (loadSeq.current !== seq) return;
      const scopedCfg = cfg && cfg.chain_id === cid ? cfg : null;
      setConfig(scopedCfg);
      if (!scopedCfg) {
        clearCachedVaultView(cid, addr);
        setView(null);
        setTopups([]);
        return;
      }
      const list = await invoke<VaultTopupRecord[]>("get_vault_topups").catch(() => [] as VaultTopupRecord[]);
      if (loadSeq.current !== seq) return;
      const scopedList = list.filter((r) => r.chain_id === cid && r.vault === scopedCfg.vault && r.to === addr).slice(0, 12);
      setTopups(scopedList);
      if (scopedList.some((r) => r.status === "sending" || r.status === "unknown" || (r.status === "confirmed" && !r.finalized))) {
        void invoke<boolean>("check_vault_topups")
          .then((changed) => {
            if (!changed || loadSeq.current !== seq) return;
            return invoke<VaultTopupRecord[]>("get_vault_topups").then((l) => {
              if (loadSeq.current === seq) {
                setTopups(l.filter((r) => r.chain_id === cid && r.vault === scopedCfg.vault && r.to === addr).slice(0, 12));
              }
            });
          })
          .catch(() => {});
      }
      const status = await invoke<VaultStatusView | null>("get_vault_status");
      if (loadSeq.current !== seq) return;
      const scopedView = status && status.config.chain_id === cid && status.active_wallet === addr ? status : null;
      if (scopedView) setCachedVaultView(scopedView, epoch);
      setView(scopedView);
    } catch (e) {
      if (loadSeq.current === seq) setError(String(e));
    } finally {
      if (loadSeq.current === seq) setLoading(false);
    }
  }, []);

  useEffect(() => {
    setShowTopup(false);
    setShowDeposit(false);
    setConfirmDisconnect(false);
    const c = getCachedVaultView(chain.id, address);
    setConfig(c ? c.config : undefined);
    setView(c);
    setTopups([]);
    void load();
  }, [load, chain.id, address]);

  useSync(() => {
    void load();
  });

  async function disconnect() {
    if (!config) return;
    const cid = config.chain_id;
    const addr = address;
    setError("");
    try {
      await invoke("disconnect_vault", {
        expectedChainId: cid,
        expectedMultisig: config.multisig,
        expectedSpendingLimit: config.spending_limit,
        expectedWallet: addr,
      });
      clearCachedVaultView(cid, addr);
      if (scopeRef.current.chainId === cid && scopeRef.current.address === addr) {
        loadSeq.current += 1;
        setConfig(null);
        setView(null);
        setTopups([]);
        setConfirmDisconnect(false);
      }
      notifySync();
      onVaultChanged();
    } catch (e) {
      if (scopeRef.current.chainId === cid && scopeRef.current.address === addr) {
        setError(String(e));
      }
    }
  }

  const verifiedVault =
    config &&
    view &&
    view.config.chain_id === chain.id &&
    view.active_wallet === address &&
    view.config.multisig === config.multisig &&
    view.config.spending_limit === config.spending_limit
      ? view.config.vault
      : null;

  const canTopup =
    !!verifiedVault && !!view && view.member_authorized && view.destination_allowed && view.mint_matches_usdc;

  return (
    <div
      className={cn(
        "h-screen min-w-0 flex-1 grid grid-cols-1 overflow-y-auto min-[880px]:overflow-hidden bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]",
        panelOpen && "min-[880px]:grid-cols-[1fr_320px]",
      )}
    >
      <div className="fixed top-3 right-4 z-40">
        <IconButton
          label={panelOpen ? t("금고 패널 닫기", "Hide vault panel") : t("금고 패널 열기", "Show vault panel")}
          onClick={() => setPanelPref(panelOpen ? "closed" : "open")}
        >
          <PanelRight size={16} />
        </IconButton>
      </div>

      <section className="min-w-0 px-8 min-[880px]:px-12 pt-14 win-native:pt-6 pb-12 min-[880px]:overflow-y-auto">
        <div className="max-w-[600px] space-y-10">
          <div className="space-y-4">
            <PageTitle
              title={
                <span className="inline-flex items-center gap-2">
                  <span>{t("회사 금고", "Company vault")}</span>
                  <VaultHelpTip />
                </span>
              }
              sub={t(
                "회사 자금은 Squads 스마트 계정 금고에 두고, 부두 지갑으로 USDC 를 충전하여 사용합니다.",
                "Keep company funds in a Squads smart account vault and top up your Budu wallet with USDC as needed.",
              )}
            />

            {config === undefined ? (
              <VaultCardSkeleton />
            ) : !config ? (
              <VaultConnectForm
                address={address}
                onConnected={(v, expectedCid) => {
                  if (scopeRef.current.chainId !== expectedCid) return;
                  if (v && v.config.chain_id === expectedCid && v.active_wallet === scopeRef.current.address) {
                    setCachedVaultView(v);
                    setConfig(v.config);
                    setView(v);
                  } else {
                    void load();
                  }
                  notifySync();
                  onVaultChanged();
                }}
              />
            ) : (
              <VaultSummaryCard
                chain={chain}
                address={address}
                config={config}
                view={view}
                verifiedVault={verifiedVault}
                canTopup={canTopup}
                loading={loading}
                error={error}
                confirmDisconnect={confirmDisconnect}
                setConfirmDisconnect={setConfirmDisconnect}
                onRefresh={() => void load()}
                onRenamed={(next) => {
                  if (scopeRef.current.chainId !== next.chain_id || scopeRef.current.address !== address) return;
                  setConfig(next);
                  setView((prev) => {
                    const updated = prev ? { ...prev, config: next } : prev;
                    if (updated) setCachedVaultView(updated);
                    return updated;
                  });
                  notifySync();
                  onVaultChanged();
                }}
                onError={setError}
                onTopup={() => setShowTopup(true)}
                onDeposit={() => setShowDeposit(true)}
                onDisconnect={() => void disconnect()}
              />
            )}
          </div>

          <IdentitySection />
          <BizPrivacySection />
        </div>
      </section>

      {panelOpen && (
        <VaultSidePanel
          config={config ?? null}
          view={view}
          verifiedVault={verifiedVault}
          topups={topups}
          className="min-[880px]:h-screen"
        />
      )}

      <AnimatePresence>
        {showTopup && (
          <VaultTopupSheet
            key="vault-page-topup"
            address={address}
            sol={sol}
            usdc={usdc}
            initialView={view}
            suspended={suspended}
            onClose={() => setShowTopup(false)}
            onDone={() => {
              void load();
              onTopupDone();
              notifySync();
            }}
          />
        )}
        {showDeposit && verifiedVault && (
          <motion.div
            key="vault-deposit"
            className={modalOverlay}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={(e) => {
              if (e.target === e.currentTarget) setShowDeposit(false);
            }}
          >
            <div ref={depositRef} role="dialog" aria-modal="true" aria-label={t("금고 입금 주소", "Vault deposit address")} className="w-full max-w-sm my-auto">
              <ReceiveCard address={verifiedVault} onClose={() => setShowDeposit(false)} />
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
