// 설정 «비즈니스 모드 → 회사 금고 (Squads)» 묶음 — 금고 상태, 충전 시트 실행, 최근 충전, 연결 해제.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AnimatePresence } from "framer-motion";
import { ArrowDownToLine, Copy, Check, ExternalLink, Landmark, Loader2, RotateCw } from "lucide-react";
import { cn } from "@/lib/cn";
import { chainFromId, explorerAddrUrl, explorerTxUrl, useChain } from "@/lib/chain";
import { fmtExact, shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { MASK, usePrivacy } from "@/lib/privacy";
import { notifySync, useSync } from "@/lib/sync";
import { useCopy } from "@/lib/useCopy";
import { VaultTopupSheet } from "@/components/VaultTopupSheet";
import {
  periodLabel,
  topupStatusLabel,
  unitsToDecimal,
  type VaultConfig,
  type VaultStatusView,
  type VaultTopupRecord,
} from "@/lib/vault";
import { Section } from "./Section";
import { VaultConnectForm } from "./VaultConnectForm";

export function VaultSection({
  group,
  address,
  suspended = false,
  onChanged,
}: {
  group?: string;
  address: string;
  suspended?: boolean;
  onChanged?: () => void;
}) {
  const chain = useChain();
  const { hideBalances } = usePrivacy();
  const [config, setConfig] = useState<VaultConfig | null | undefined>(undefined);
  const [view, setView] = useState<VaultStatusView | null>(null);
  const [topups, setTopups] = useState<VaultTopupRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [showTopup, setShowTopup] = useState(false);
  const [confirmDisconnect, setConfirmDisconnect] = useState(false);
  const [copied, copy, copiedText] = useCopy();

  const loadSeq = useRef(0);
  const scopeRef = useRef({ chainId: chain.id, address });
  scopeRef.current = { chainId: chain.id, address };

  const load = useCallback(async () => {
    const seq = ++loadSeq.current;
    const cid = scopeRef.current.chainId;
    const addr = scopeRef.current.address;
    setLoading(true);
    setError("");
    try {
      const cfg = await invoke<VaultConfig | null>("get_vault_config");
      if (loadSeq.current !== seq) return;
      const scopedCfg = cfg && cfg.chain_id === cid ? cfg : null;
      setConfig(scopedCfg);
      if (!scopedCfg) {
        setView(null);
        setTopups([]);
        return;
      }
      // 로컬 충전 기록은 RPC 상태 조회 실패와 무관하게 항상 표시해 탐색기 링크를 잃지 않는다.
      const list = await invoke<VaultTopupRecord[]>("get_vault_topups").catch(() => [] as VaultTopupRecord[]);
      if (loadSeq.current !== seq) return;
      const scopedList = list.filter((r) => r.chain_id === cid).slice(0, 5);
      setTopups(scopedList);
      if (
        scopedList.some(
          (r) =>
            r.status === "sending" ||
            r.status === "unknown" ||
            (r.status === "confirmed" && !r.finalized),
        )
      ) {
        void invoke<boolean>("check_vault_topups")
          .then((changed) => {
            if (!changed || loadSeq.current !== seq) return;
            return invoke<VaultTopupRecord[]>("get_vault_topups").then((l) => {
              if (loadSeq.current === seq) {
                setTopups(l.filter((r) => r.chain_id === cid).slice(0, 5));
              }
            });
          })
          .catch(() => {});
      }
      const status = await invoke<VaultStatusView | null>("get_vault_status");
      if (loadSeq.current !== seq) return;
      const scopedView =
        status && status.config.chain_id === cid && status.active_wallet === addr ? status : null;
      setView(scopedView);
    } catch (e) {
      if (loadSeq.current === seq) {
        setView(null);
        setError(String(e));
      }
    } finally {
      if (loadSeq.current === seq) setLoading(false);
    }
  }, []);

  useEffect(() => {
    setConfirmDisconnect(false);
    setView(null);
    setTopups([]);
    void load();
  }, [load, chain.id, address]);

  useSync(() => {
    void load();
  });

  async function disconnect() {
    if (!config) return;
    setError("");
    try {
      await invoke("disconnect_vault", {
        expectedChainId: config.chain_id,
        expectedMultisig: config.multisig,
        expectedSpendingLimit: config.spending_limit,
      });
      loadSeq.current += 1;
      setConfig(null);
      setView(null);
      setTopups([]);
      setConfirmDisconnect(false);
      notifySync();
      onChanged?.();
    } catch (e) {
      setError(String(e));
    }
  }

  // 온체인 검증을 통과해 현재 체인·계정과 일치할 때만 입금 주소 복사·탐색기 버튼을 활성화한다.
  const verifiedVault =
    config &&
    view &&
    view.config.chain_id === chain.id &&
    view.active_wallet === address &&
    view.config.multisig === config.multisig &&
    view.config.spending_limit === config.spending_limit
      ? view.config.vault
      : null;

  const pill =
    "h-9 px-4 rounded-full text-md font-semibold shrink-0 inline-flex items-center gap-1.5 shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]";

  return (
    <>
      <Section
        icon={<Landmark size={13} className="text-[var(--color-ok)]" />}
        title={t("회사 금고 (Squads)", "Company vault (Squads)")}
        group={group}
        delay={0.17}
      >
        <p className="text-md leading-relaxed text-[var(--color-ink-500)]">
          {t(
            "회사 자금은 Squads 스마트 계정 금고에 두고, 체인 위 지출 한도 안에서만 이 부두 지갑으로 USDC 를 충전합니다. x402 결제는 부두 지갑이 그대로 처리합니다.",
            "Keep treasury funds in a Squads smart account vault and top up this Budu wallet within an on-chain spending limit. Budu handles x402 payments as usual.",
          )}
        </p>

        <div className="mt-4">
          {config === undefined ? (
            <div className="py-4 flex items-center gap-2 text-sm text-[var(--color-ink-500)]">
              <Loader2 size={14} className="animate-spin" />
              <span>{t("금고 상태 불러오는 중…", "Loading vault status…")}</span>
            </div>
          ) : !config ? (
            <VaultConnectForm
              address={address}
              onConnected={(v, expectedCid) => {
                if (scopeRef.current.chainId !== expectedCid) return;
                if (v && v.config.chain_id === expectedCid && v.active_wallet === scopeRef.current.address) {
                  setConfig(v.config);
                  setView(v);
                } else {
                  void load();
                }
                notifySync();
                onChanged?.();
              }}
            />
          ) : (
            <div className="space-y-4">
              <div className="rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] px-4 py-4 space-y-3">
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0">
                    <p className="text-md font-semibold truncate">
                      {config.label || t("연결된 Squads 금고", "Connected Squads vault")}
                    </p>
                    <p className="mt-0.5 text-sm text-[var(--color-ink-500)]">
                      {chain.name}
                      {view ? ` · ${view.threshold}/${view.member_count} ${t("서명", "signers")}` : ""}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => void load()}
                    disabled={loading}
                    aria-label={t("금고 상태 새로고침", "Refresh vault status")}
                    className="p-1.5 rounded-full text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]"
                  >
                    <RotateCw size={14} className={cn(loading && "animate-spin")} />
                  </button>
                </div>

                <div className="space-y-1.5 text-sm">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[var(--color-ink-500)]">{t("금고 입금 주소", "Vault address")}</span>
                    {verifiedVault ? (
                      <div className="flex items-center gap-1.5 min-w-0">
                        <span className="font-mono">{shortenAddress(verifiedVault)}</span>
                        <button
                          type="button"
                          onClick={() => void copy(verifiedVault)}
                          aria-label={t("금고 주소 복사", "Copy vault address")}
                          className="p-1 text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]"
                        >
                          {copied && copiedText === verifiedVault ? (
                            <Check size={13} className="text-[var(--color-ok)]" />
                          ) : (
                            <Copy size={13} />
                          )}
                        </button>
                        <button
                          type="button"
                          onClick={() => void openUrl(explorerAddrUrl(chain, verifiedVault))}
                          aria-label={t("탐색기에서 금고 보기", "View vault on explorer")}
                          className="p-1 text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]"
                        >
                          <ExternalLink size={13} />
                        </button>
                      </div>
                    ) : (
                      <span className="text-[var(--color-ink-500)]">
                        {loading ? t("온체인 확인 중…", "Verifying on-chain…") : "—"}
                      </span>
                    )}
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[var(--color-ink-500)]">{t("금고 USDC 잔액", "Vault USDC")}</span>
                    <span className="font-semibold num">
                      {view ? `${hideBalances ? MASK : fmtExact(view.vault_usdc)} USDC` : "—"}
                    </span>
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[var(--color-ink-500)]">{t("온체인 지출 한도", "On-chain limit")}</span>
                    <span className="num">
                      {view
                        ? `${hideBalances ? MASK : fmtExact(view.remaining_usdc)} / ${hideBalances ? MASK : fmtExact(view.limit_usdc)} USDC · ${periodLabel(view.period)}`
                        : "—"}
                    </span>
                  </div>
                </div>

                {view && (
                  <p
                    className={cn(
                      "text-sm",
                      view.member_authorized && view.destination_allowed && view.mint_matches_usdc
                        ? "text-[var(--color-ok)]"
                        : "text-[var(--color-danger)]",
                    )}
                  >
                    {view.member_authorized && view.destination_allowed && view.mint_matches_usdc
                      ? t("이 부두 지갑이 지출 한도 서명자로 등록돼 있습니다.", "This Budu wallet is authorized as a spending-limit signer.")
                      : !view.member_authorized
                        ? t("현재 계정이 이 금고의 지출 한도 서명자가 아닙니다.", "Current account is not an authorized signer for this limit.")
                        : !view.destination_allowed
                          ? t("이 지출 한도는 현재 계정으로의 충전을 허용하지 않습니다.", "This spending limit restricts transfers to another destination.")
                          : t("연결된 지출 한도가 USDC 용이 아닙니다.", "Connected spending limit is not for USDC.")}
                  </p>
                )}

                {error && <p className="text-sm text-[var(--color-danger)] break-words">{error}</p>}

                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <button
                    type="button"
                    onClick={() => setShowTopup(true)}
                    disabled={!verifiedVault || !view || !view.member_authorized || !view.destination_allowed || !view.mint_matches_usdc}
                    className="h-9 px-4 rounded-full text-md font-semibold bg-[var(--color-ok)] text-[var(--color-ok-fg)] disabled:opacity-50 inline-flex items-center gap-1.5"
                  >
                    <ArrowDownToLine size={14} />
                    {t("금고에서 충전", "Top up from vault")}
                  </button>
                  {confirmDisconnect ? (
                    <>
                      <button type="button" onClick={() => setConfirmDisconnect(false)} className={pill}>
                        {t("취소", "Cancel")}
                      </button>
                      <button
                        type="button"
                        onClick={() => void disconnect()}
                        className={cn(pill, "text-[var(--color-danger)]")}
                      >
                        {t("연결 해제 확인", "Confirm disconnect")}
                      </button>
                    </>
                  ) : (
                    <button type="button" onClick={() => setConfirmDisconnect(true)} className={pill}>
                      {t("연결 해제", "Disconnect")}
                    </button>
                  )}
                </div>
              </div>

              {topups.length > 0 && (
                <div className="space-y-2">
                  <p className="text-sm text-[var(--color-ink-500)]">{t("최근 금고 충전", "Recent vault top-ups")}</p>
                  <div className="space-y-1.5">
                    {topups.map((r) => (
                      <div
                        key={r.signature}
                        className="flex items-center justify-between gap-2 rounded-lg bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] px-3 py-2 text-sm"
                      >
                        <span className="num font-semibold">
                          +{hideBalances ? MASK : fmtExact(unitsToDecimal(BigInt(r.units_str || String(r.units)), 6))} USDC
                        </span>
                        <div className="flex items-center gap-2">
                          <span
                            className={cn(
                              r.status === "confirmed"
                                ? "text-[var(--color-ok)]"
                                : r.status === "failed" || r.status === "expired"
                                  ? "text-[var(--color-danger)]"
                                  : "text-[var(--color-ink-500)]",
                            )}
                          >
                            {topupStatusLabel(r.status)}
                          </span>
                          <button
                            type="button"
                            onClick={() => void openUrl(explorerTxUrl(chainFromId(r.chain_id), r.signature))}
                            aria-label={t("탐색기에서 충전 내역 보기", "View top-up on explorer")}
                            className="text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]"
                          >
                            <ExternalLink size={13} />
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      </Section>

      <AnimatePresence>
        {showTopup && (
          <VaultTopupSheet
            address={address}
            initialView={view}
            suspended={suspended}
            onClose={() => setShowTopup(false)}
            onDone={() => {
              void load();
              notifySync();
              onChanged?.();
            }}
          />
        )}
      </AnimatePresence>
    </>
  );
}
