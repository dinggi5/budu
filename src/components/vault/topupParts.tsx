// 금고 충전 시트 하위 단계 — 확인(Confirm) · 완료 영수증(Done).

import { openUrl } from "@tauri-apps/plugin-opener";
import { AlertTriangle, Check, Clock, ExternalLink, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { chainFromId, explorerTxUrl } from "@/lib/chain";
import { fmtExact, shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { MASK, usePrivacy } from "@/lib/privacy";
import { primaryBtn, PwInput, secondaryBtn } from "@/components/ui";
import { unitsToDecimal, type VaultStatusView } from "@/lib/vault";

export interface DoneReceipt {
  signature: string;
  status: string;
  chainId: number;
  to: string;
  amount: string;
}

export function VaultTopupDone({ receipt, onClose }: { receipt: DoneReceipt; onClose: () => void }) {
  const { hideBalances } = usePrivacy();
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
        {hideBalances ? MASK : fmtExact(receipt.amount)} USDC → {shortenAddress(receipt.to)}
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

export function VaultTopupConfirm({
  view,
  amount,
  solNeed,
  pw,
  setPw,
  busy,
  error,
  onBack,
  onSubmit,
}: {
  view: VaultStatusView;
  amount: string;
  solNeed: bigint;
  pw: string;
  setPw: (v: string) => void;
  busy: boolean;
  error: string | null;
  onBack: () => void;
  onSubmit: () => void;
}) {
  return (
    <div className="mt-4 space-y-4">
      <div className="rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-900)] px-4 py-3.5 space-y-2 text-sm">
        <div className="flex justify-between gap-2">
          <span className="text-[var(--color-ink-500)]">{t("출금 금고", "From vault")}</span>
          <span className="font-mono">{shortenAddress(view.config.vault)}</span>
        </div>
        <div className="flex justify-between gap-2">
          <span className="text-[var(--color-ink-500)]">{t("받는 부두 지갑", "To Budu wallet")}</span>
          <span className="font-mono">{shortenAddress(view.active_wallet)}</span>
        </div>
        <div className="flex justify-between gap-2">
          <span className="text-[var(--color-ink-500)]">{t("충전 금액", "Amount")}</span>
          <span className="font-semibold num">{fmtExact(amount)} USDC</span>
        </div>
        <div className="flex justify-between gap-2">
          <span className="text-[var(--color-ink-500)]">{t("예상 수수료", "Est. fee")}</span>
          <span className="num">
            {unitsToDecimal(solNeed, 9)} SOL
            {!view.budu_ata_exists ? t(" (USDC 계좌 생성 포함)", " (incl. USDC account)") : ""}
          </span>
        </div>
      </div>
      <PwInput
        value={pw}
        onChange={setPw}
        placeholder={t("지갑 비밀번호", "Wallet password")}
        autoFocus
        disabled={busy}
        onEnter={onSubmit}
      />
      {error && <p className="text-sm text-[var(--color-danger)] break-words">{error}</p>}
      <div className="grid grid-cols-2 gap-2">
        <button type="button" disabled={busy} onClick={onBack} className={secondaryBtn}>
          {t("뒤로", "Back")}
        </button>
        <button type="button" disabled={busy || !pw} onClick={onSubmit} className={primaryBtn}>
          {busy && <Loader2 size={15} className="animate-spin" />}
          {t("충전 실행", "Top up")}
        </button>
      </div>
    </div>
  );
}
