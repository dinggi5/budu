// 회사 금고 연결 상태 카드 + 첫 로딩 스켈레톤.

import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowDownToLine, Check, Copy, ExternalLink, QrCode } from "lucide-react";
import { cn } from "@/lib/cn";
import { explorerAddrUrl, type ChainConfig } from "@/lib/chain";
import { fmtExact, shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { useCopy } from "@/lib/useCopy";
import { Skel, ink, muted } from "@/components/win";
import { VaultCardHeader } from "@/screens/settings/VaultHeader";
import { periodLabel, type VaultConfig, type VaultStatusView } from "@/lib/vault";

export function VaultCardSkeleton() {
  return (
    <div className="rounded-[var(--radius-card)] bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] p-5 space-y-4">
      <Skel className="h-5 w-40" />
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
        <div className="rounded-xl bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-900)] px-4 py-3.5 space-y-2">
          <Skel className="h-3.5 w-20" />
          <Skel className="h-6 w-28" />
        </div>
        <div className="rounded-xl bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-900)] px-4 py-3.5 space-y-2">
          <Skel className="h-3.5 w-24" />
          <Skel className="h-6 w-32" />
        </div>
      </div>
      <Skel className="h-4 w-52" />
    </div>
  );
}

export function VaultSummaryCard({
  chain,
  address,
  config,
  view,
  verifiedVault,
  canTopup,
  loading,
  error,
  confirmDisconnect,
  setConfirmDisconnect,
  onRefresh,
  onRenamed,
  onError,
  onTopup,
  onDeposit,
  onDisconnect,
}: {
  chain: ChainConfig;
  address: string;
  config: VaultConfig;
  view: VaultStatusView | null;
  verifiedVault: string | null;
  canTopup: boolean;
  loading: boolean;
  error: string;
  confirmDisconnect: boolean;
  setConfirmDisconnect: (v: boolean) => void;
  onRefresh: () => void;
  onRenamed: (next: VaultConfig) => void;
  onError: (msg: string) => void;
  onTopup: () => void;
  onDeposit: () => void;
  onDisconnect: () => void;
}) {
  const [copied, copy, copiedText] = useCopy();
  const pill =
    "h-8 px-3.5 rounded-full text-sm shrink-0 inline-flex items-center gap-1.5 bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-900)] shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)] hover:bg-[var(--color-ivory-200)] dark:hover:bg-[var(--color-night-700)] transition-colors";

  return (
    <div className="rounded-[var(--radius-card)] bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] p-5 space-y-5">
      <VaultCardHeader
        address={address}
        config={config}
        subtitle={`${chain.name}${view ? ` · ${view.threshold}/${view.member_count} ${t("서명", "signers")}` : ""}`}
        loading={loading}
        onRefresh={onRefresh}
        onRenamed={onRenamed}
        onError={onError}
      />

      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
        <div className="rounded-xl bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-900)] px-4 py-3.5">
          <p className={cn("text-sm", muted)}>{t("금고 보관 USDC", "Vault USDC")}</p>
          {view ? (
            <p className={cn("mt-1 text-lg font-semibold num", ink)}>{fmtExact(view.vault_usdc)} USDC</p>
          ) : (
            <Skel className="mt-2 h-6 w-28" />
          )}
        </div>
        <div className="rounded-xl bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-900)] px-4 py-3.5">
          <p className={cn("text-sm", muted)}>
            {t("남은 지출 한도", "Remaining limit")}
            {view ? ` · ${periodLabel(view.period)}` : ""}
          </p>
          {view ? (
            <p className={cn("mt-1 text-lg font-semibold num", ink)}>
              {fmtExact(view.remaining_usdc)} / {fmtExact(view.limit_usdc)} USDC
            </p>
          ) : (
            <Skel className="mt-2 h-6 w-32" />
          )}
        </div>
      </div>

      <div className="space-y-2 text-sm">
        <div className="flex items-center justify-between gap-2">
          <span className={muted}>{t("금고 입금 주소", "Vault deposit address")}</span>
          {verifiedVault ? (
            <button
              type="button"
              onClick={() => void copy(verifiedVault)}
              className="inline-flex items-center gap-1.5 font-mono hover:text-[var(--color-ok)]"
            >
              <span>{shortenAddress(verifiedVault)}</span>
              {copied && copiedText === verifiedVault ? (
                <Check size={13} className="text-[var(--color-ok)]" />
              ) : (
                <Copy size={13} className={muted} />
              )}
            </button>
          ) : loading ? (
            <Skel className="h-4 w-28" />
          ) : (
            <span className={muted}>—</span>
          )}
        </div>

        {view && (
          <p className={cn("text-sm", canTopup ? "text-[var(--color-ok)]" : "text-[var(--color-danger)]")}>
            {canTopup
              ? t("이 부두 지갑이 지출 한도 서명자로 등록돼 있습니다.", "This Budu wallet is authorized as a spending-limit signer.")
              : !view.member_authorized
                ? t("현재 계정이 이 금고의 지출 한도 서명자가 아닙니다.", "Current account is not an authorized signer for this limit.")
                : !view.destination_allowed
                  ? t("이 지출 한도는 현재 계정으로의 충전을 허용하지 않습니다.", "This spending limit restricts transfers to another destination.")
                  : t("연결된 지출 한도가 USDC 용이 아닙니다.", "Connected spending limit is not for USDC.")}
          </p>
        )}
      </div>

      {error && <p className="text-sm text-[var(--color-danger)] break-words">{error}</p>}

      <div className="flex flex-wrap items-center gap-2 pt-1">
        <button
          type="button"
          disabled={!canTopup}
          onClick={onTopup}
          className="h-8 px-4 rounded-full text-sm font-semibold bg-[var(--color-ok)] text-[var(--color-ok-fg)] disabled:opacity-50 inline-flex items-center gap-1.5"
        >
          <ArrowDownToLine size={13} />
          {t("부두 지갑으로 충전", "Top up Budu wallet")}
        </button>
        {verifiedVault && (
          <button type="button" onClick={onDeposit} className={pill}>
            <QrCode size={13} />
            {t("금고에 입금", "Deposit")}
          </button>
        )}
        <button type="button" onClick={() => void openUrl("https://app.squads.so")} className={pill}>
          {t("Squads에서 관리", "Manage in Squads")}
          <ExternalLink size={12} />
        </button>
        {verifiedVault && (
          <button
            type="button"
            onClick={() => void openUrl(explorerAddrUrl(chain, verifiedVault))}
            className={pill}
          >
            {t("탐색기", "Explorer")}
            <ExternalLink size={12} />
          </button>
        )}
        {confirmDisconnect ? (
          <div className="w-full pt-1 space-y-2">
            <p className={cn("text-sm", muted)}>
              {t(
                "비즈니스 모드는 유지되며, 온체인 금고는 삭제되지 않습니다. 다른 금고로 다시 연결할 수 있습니다.",
                "Business mode stays on and the on-chain vault isn't deleted. You can connect another vault anytime.",
              )}
            </p>
            <div className="flex items-center gap-2">
              <button type="button" onClick={() => setConfirmDisconnect(false)} className={pill}>
                {t("취소", "Cancel")}
              </button>
              <button
                type="button"
                onClick={onDisconnect}
                className={cn(pill, "text-[var(--color-danger)]")}
              >
                {t("연결 해제 확인", "Confirm disconnect")}
              </button>
            </div>
          </div>
        ) : (
          <button type="button" onClick={() => setConfirmDisconnect(true)} className={pill}>
            {t("금고 연결 해제", "Disconnect vault")}
          </button>
        )}
      </div>
    </div>
  );
}
