// 금고 충전 시트 하위 구성 — 요약·바로가기(Summary) · 확인(Confirm) · 완료 영수증(Done).

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AlertTriangle, Check, Clock, Copy, ExternalLink, Landmark, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { chainFromId, explorerAddrUrl, explorerTxUrl, type ChainConfig } from "@/lib/chain";
import { fmtExact, shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import type { SimPreview } from "@/lib/types";
import { useCopy } from "@/lib/useCopy";
import { primaryBtn, PwInput, secondaryBtn } from "@/components/ui";
import { SimulationPreview } from "@/components/SimulationPreview";
import { periodLabel, unitsToDecimal, type VaultStatusView } from "@/lib/vault";

export interface DoneReceipt {
  signature: string;
  status: string;
  chainId: number;
  to: string;
  amount: string;
}

export function VaultTopupSummary({
  view,
  chain,
  usdc,
  onOpenVaultSettings,
}: {
  view: VaultStatusView;
  chain: ChainConfig;
  usdc?: string;
  onOpenVaultSettings?: () => void;
}) {
  const [copied, copy, copiedText] = useCopy();
  const vaultEmpty = BigInt(view.vault_usdc_units) === 0n;
  const linkBtn =
    "h-7 px-2.5 rounded-full text-sm inline-flex items-center gap-1 bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-800)] text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)] hover:text-[var(--color-ok)] shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-700)]";
  return (
    <div className="rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-900)] px-4 py-3.5 space-y-2 text-sm">
      <div className="flex items-center justify-between gap-2">
        <span className="font-semibold truncate">
          {view.config.label || t("연결된 회사 금고", "Connected company vault")}
        </span>
        <button
          type="button"
          onClick={() => void copy(view.config.vault)}
          aria-label={t("금고 입금 주소 복사", "Copy vault address")}
          className="inline-flex items-center gap-1 font-mono text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)] shrink-0"
        >
          <span>{shortenAddress(view.config.vault)}</span>
          {copied && copiedText === view.config.vault ? (
            <Check size={12} className="text-[var(--color-ok)]" />
          ) : (
            <Copy size={12} />
          )}
        </button>
      </div>

      <div className="space-y-1.5 pt-0.5">
        <div className="flex justify-between gap-2">
          <span className="text-[var(--color-ink-500)]">{t("금고 USDC 잔액", "Vault USDC")}</span>
          <span className="font-semibold num">{fmtExact(view.vault_usdc)} USDC</span>
        </div>
        <div className="flex justify-between gap-2">
          <span className="text-[var(--color-ink-500)]">{t("남은 지출 한도", "Remaining limit")}</span>
          <span className="num">
            {fmtExact(view.remaining_usdc)} / {fmtExact(view.limit_usdc)} USDC
          </span>
        </div>
        {usdc != null && (
          <div className="flex justify-between gap-2">
            <span className="text-[var(--color-ink-500)]">{t("현재 부두 지갑 잔액", "Budu wallet USDC")}</span>
            <span className="num">{fmtExact(usdc)} USDC</span>
          </div>
        )}
        <p className="text-sm text-[var(--color-ink-500)]">{periodLabel(view.period)}</p>
      </div>

      {vaultEmpty && (
        <p className="text-sm text-[var(--color-ink-500)]">
          {t(
            "금고에 USDC 가 없습니다. 위 금고 주소를 눌러 복사한 뒤 USDC 를 입금해 주세요.",
            "Vault has no USDC yet. Copy the vault address above to deposit USDC first.",
          )}
        </p>
      )}

      <div className="flex flex-wrap items-center gap-1.5 pt-1">
        {onOpenVaultSettings && (
          <button type="button" onClick={onOpenVaultSettings} className={linkBtn}>
            <Landmark size={12} />
            {t("금고 화면", "Open vault")}
          </button>
        )}
        <button type="button" onClick={() => void openUrl("https://app.squads.so")} className={linkBtn}>
          {t("Squads에서 관리", "Manage in Squads")}
          <ExternalLink size={12} />
        </button>
        <button
          type="button"
          onClick={() => void openUrl(explorerAddrUrl(chain, view.config.vault))}
          className={linkBtn}
        >
          {t("탐색기", "Explorer")}
          <ExternalLink size={12} />
        </button>
      </div>
    </div>
  );
}

export function VaultTopupDone({ receipt, onClose }: { receipt: DoneReceipt; onClose: () => void }) {
  const isErr = receipt.status === "failed" || receipt.status === "unknown";
  return (
    <div className="mt-5 space-y-4">
      <div
        className={cn(
          "flex items-center gap-2 text-md font-semibold",
          receipt.status === "confirmed"
            ? "text-[var(--color-ok)]"
            : isErr
              ? "text-[var(--color-danger)]"
              : "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)]",
        )}
      >
        {receipt.status === "confirmed" ? (
          <Check size={16} />
        ) : isErr ? (
          <AlertTriangle size={16} />
        ) : (
          <Clock size={16} />
        )}
        <span>
          {receipt.status === "confirmed"
            ? t("금고에서 충전이 완료됐습니다", "Vault top-up completed")
            : receipt.status === "failed"
              ? t("금고 충전이 체인에서 실패했습니다", "Vault top-up failed on-chain")
              : receipt.status === "unknown"
                ? t("체인 결과를 확인하지 못했습니다 — 탐색기에서 확인해 주세요", "Outcome unknown — check Solana Explorer")
                : t("충전 트랜잭션을 전송했습니다 (확인 중)", "Top-up sent (confirming)")}
        </span>
      </div>
      <p className="text-md text-[var(--color-ink-500)] num">
        {fmtExact(receipt.amount)} USDC → {shortenAddress(receipt.to)}
      </p>
      <button
        type="button"
        onClick={() => void openUrl(explorerTxUrl(chainFromId(receipt.chainId), receipt.signature))}
        className={cn(secondaryBtn, "w-full")}
      >
        <ExternalLink size={14} />
        {t("Solana Explorer 에서 보기", "View on Solana Explorer")}
      </button>
      <button type="button" onClick={onClose} className={primaryBtn}>
        {t("완료", "Done")}
      </button>
    </div>
  );
}

export interface VaultTopupSeen {
  chainId: number;
  to: string;
  vault: string;
  multisig: string;
  spendingLimit: string;
  allowCreateAta: boolean;
  maxSolNeed: number;
}

export function VaultTopupConfirm({
  seen,
  amount,
  pw,
  setPw,
  busy,
  error,
  onBack,
  onSubmit,
}: {
  seen: VaultTopupSeen;
  amount: string;
  pw: string;
  setPw: (v: string) => void;
  busy: boolean;
  error: string | null;
  onBack: () => void;
  onSubmit: () => void;
}) {
  const [sim, setSim] = useState<SimPreview | null>(null);
  const [simLoading, setSimLoading] = useState(true);
  const [simNonce, setSimNonce] = useState(0);

  useEffect(() => {
    setSim(null);
  }, [amount, seen.chainId, seen.to, seen.multisig, seen.spendingLimit, seen.allowCreateAta, seen.maxSolNeed]);

  useEffect(() => {
    let live = true;
    setSimLoading(true);
    invoke<SimPreview>("simulate_vault_topup", {
      amount: amount.trim(),
      expectedChainId: seen.chainId,
      expectedTo: seen.to,
      expectedMultisig: seen.multisig,
      expectedSpendingLimit: seen.spendingLimit,
      allowCreateAta: seen.allowCreateAta,
      maxSolNeed: seen.maxSolNeed,
    })
      .then((res) => live && setSim(res))
      .catch((e) => live && setSim({ status: "unavailable", changes: [], error: String(e) }))
      .finally(() => live && setSimLoading(false));
    return () => {
      live = false;
    };
  }, [amount, seen.chainId, seen.to, seen.multisig, seen.spendingLimit, seen.allowCreateAta, seen.maxSolNeed, simNonce]);

  const simBlocked = simLoading || sim?.status === "failed" || sim?.status === "mismatch";

  return (
    <div className="mt-4 space-y-4">
      <div className="rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-900)] px-4 py-3.5 space-y-2 text-sm">
        <div className="flex justify-between gap-2">
          <span className="text-[var(--color-ink-500)]">{t("출금 금고", "From vault")}</span>
          <span className="font-mono">{shortenAddress(seen.vault)}</span>
        </div>
        <div className="flex justify-between gap-2">
          <span className="text-[var(--color-ink-500)]">{t("받는 부두 지갑", "To Budu wallet")}</span>
          <span className="font-mono">{shortenAddress(seen.to)}</span>
        </div>
        <div className="flex justify-between gap-2">
          <span className="text-[var(--color-ink-500)]">{t("충전 금액", "Amount")}</span>
          <span className="font-semibold num">{fmtExact(amount)} USDC</span>
        </div>
        <div className="flex justify-between gap-2">
          <span className="text-[var(--color-ink-500)]">{t("예상 수수료", "Est. fee")}</span>
          <span className="num">
            {unitsToDecimal(BigInt(seen.maxSolNeed), 9)} SOL
            {seen.allowCreateAta ? t(" (USDC 계좌 생성 포함)", " (incl. USDC account)") : ""}
          </span>
        </div>
      </div>
      <SimulationPreview sim={sim} loading={simLoading} onRetry={() => setSimNonce((n) => n + 1)} />
      <PwInput
        value={pw}
        onChange={setPw}
        placeholder={t("지갑 비밀번호", "Wallet password")}
        autoFocus
        disabled={busy}
        onEnter={() => !simBlocked && onSubmit()}
      />
      {error && <p className="text-sm text-[var(--color-danger)] break-words">{error}</p>}
      <div className="grid grid-cols-2 gap-2">
        <button type="button" disabled={busy} onClick={onBack} className={secondaryBtn}>
          {t("뒤로", "Back")}
        </button>
        <button type="button" disabled={busy || !pw || simBlocked} onClick={onSubmit} className={primaryBtn}>
          {busy && <Loader2 size={15} className="animate-spin" />}
          {t("충전 실행", "Top up")}
        </button>
      </div>
    </div>
  );
}
