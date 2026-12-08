// 회사 금고(Squads v4)에서 부두 지갑으로 USDC 충전 시트.
// 홈 «금고 충전» 과 설정 «비즈니스 모드 → 금고에서 충전» 이 같은 시트를 연다.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { Landmark } from "lucide-react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { fmtExact } from "@/lib/format";
import { holdLangReload, t } from "@/lib/i18n";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { cardBase, CloseButton, inputBase, modalOverlay, primaryBtn, secondaryBtn } from "@/components/ui";
import { Skel } from "@/components/win";
import { VaultHelpTip } from "@/components/HelpTip";
import {
  decimalToUnits,
  getCachedVaultView,
  getVaultCacheEpoch,
  maxTopupUnits,
  setCachedVaultView,
  unitsToDecimal,
  type VaultStatusView,
  type VaultTopupResult,
} from "@/lib/vault";
import { VaultTopupConfirm, VaultTopupDone, VaultTopupSummary, type DoneReceipt } from "./vault/topupParts";

export function VaultTopupSheet({
  address,
  sol,
  usdc,
  initialView,
  suspended = false,
  onBusyChange,
  onOpenVaultSettings,
  onClose,
  onDone,
}: {
  /** 충전 받을 활성 부두 지갑 주소. */
  address: string;
  /** 부두 지갑의 현재 SOL 잔액 문자열(수수료 사전 안내용). */
  sol?: string;
  /** 부두 지갑의 현재 USDC 잔액 문자열(충전 금액 판단 참고용). */
  usdc?: string;
  initialView?: VaultStatusView | null;
  suspended?: boolean;
  onBusyChange?: (busy: boolean) => void;
  /** 홈에서 열었을 때 설정 → 비즈니스 모드로 바로 이동. */
  onOpenVaultSettings?: () => void;
  onClose: () => void;
  onDone: () => void;
}) {
  const chain = useChain();
  const dialogRef = useRef<HTMLElement>(null);
  const busyRef = useRef(false);
  const viewSeq = useRef(0);
  const matchingInitial =
    (initialView && initialView.config.chain_id === chain.id && initialView.active_wallet === address
      ? initialView
      : null) ?? getCachedVaultView(chain.id, address);
  const [view, setView] = useState<VaultStatusView | null>(matchingInitial);
  const [loading, setLoading] = useState(!matchingInitial);
  const [loadErr, setLoadErr] = useState<string | null>(null);
  const [step, setStep] = useState<"form" | "confirm" | "done">("form");
  const [amount, setAmount] = useState("");
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<DoneReceipt | null>(null);
  const [seen, setSeen] = useState<{
    chainId: number;
    to: string;
    vault: string;
    multisig: string;
    spendingLimit: string;
    intentId: string;
    allowCreateAta: boolean;
    maxSolNeed: number;
  } | null>(null);

  useFocusTrap(dialogRef, !suspended);
  useEffect(() => (busy ? holdLangReload() : undefined), [busy]);
  useEffect(() => {
    busyRef.current = busy;
    onBusyChange?.(busy);
    return () => onBusyChange?.(false);
  }, [busy, onBusyChange]);

  useEffect(() => {
    const onVis = () => {
      if (document.hidden) setPw("");
    };
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (suspended || e.key !== "Escape" || busyRef.current) return;
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [suspended, onClose]);

  useEffect(() => {
    const seq = ++viewSeq.current;
    const epoch = getVaultCacheEpoch();
    const cid = chain.id;
    const targetAddr = address;
    setView((prev) => (prev && prev.config.chain_id === cid && prev.active_wallet === targetAddr ? prev : null));
    setLoading(true);
    setLoadErr(null);
    invoke<VaultStatusView | null>("get_vault_status")
      .then((v) => {
        if (viewSeq.current !== seq) return;
        const ok = v && v.config.chain_id === cid && v.active_wallet === targetAddr ? v : null;
        if (ok) setCachedVaultView(ok, epoch);
        setView(ok);
        setLoading(false);
      })
      .catch((e) => {
        if (viewSeq.current !== seq) return;
        setLoadErr(String(e));
        setLoading(false);
      });
    return () => {
      viewSeq.current += 1;
    };
  }, [chain.id, address]);

  useEffect(() => {
    if (step !== "confirm" || busy || !seen) return;
    if (seen.chainId !== chain.id || seen.to !== address) {
      setStep("form");
      setSeen(null);
      setPw("");
      setError(t("네트워크나 계정이 바뀌어 처음으로 돌아왔습니다.", "Network or account changed — please review again."));
    }
  }, [step, busy, seen, chain.id, address]);

  const scopedView =
    view && view.config.chain_id === chain.id && view.active_wallet === address ? view : null;
  const maxUnits = scopedView ? maxTopupUnits(scopedView) : 0n;
  const reqUnits = decimalToUnits(amount, 6);
  const solHave = sol != null ? decimalToUnits(sol, 9) : null;
  const solNeed = scopedView ? BigInt(scopedView.sol_need_lamports) : 5000n;
  const rentSys = scopedView ? BigInt(scopedView.rent_exempt_min) : 890880n;
  const canUse =
    !!scopedView &&
    scopedView.member_authorized &&
    scopedView.destination_allowed &&
    scopedView.mint_matches_usdc;

  let amountErr: string | null = null;
  if (amount.trim()) {
    if (reqUnits == null || reqUnits <= 0n) {
      amountErr = t("0보다 큰 USDC 금액을 입력해 주세요 (소수 6자리까지).", "Enter a positive USDC amount (up to 6 decimals).");
    } else if (scopedView && reqUnits > BigInt(scopedView.vault_usdc_units)) {
      amountErr = t("금고 USDC 잔액보다 많습니다.", "Exceeds the vault's USDC balance.");
    } else if (scopedView && reqUnits > BigInt(scopedView.remaining_units)) {
      amountErr = t("온체인 남은 지출 한도보다 많습니다.", "Exceeds the remaining on-chain spending limit.");
    }
  }
  let solErr: string | null = null;
  if (scopedView && solHave != null) {
    if (solHave < solNeed) {
      solErr = t(
        `부두 지갑에 수수료용 SOL 이 모자랍니다 (${unitsToDecimal(solNeed, 9)} SOL 필요).`,
        `Not enough SOL in Budu wallet (${unitsToDecimal(solNeed, 9)} SOL needed).`,
      );
    } else if (solHave - solNeed > 0n && solHave - solNeed < rentSys) {
      solErr = t(
        `실행 후 남는 SOL 이 너무 적습니다 (최소 ${unitsToDecimal(solNeed + rentSys, 9)} SOL 필요).`,
        `Would leave too little SOL (need at least ${unitsToDecimal(solNeed + rentSys, 9)} SOL).`,
      );
    }
  }

  const formOk = !!scopedView && canUse && reqUnits != null && reqUnits > 0n && !amountErr && !solErr;

  function goConfirm() {
    if (!scopedView || !formOk) return;
    setError(null);
    setPw("");
    const intentId =
      typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
        ? crypto.randomUUID()
        : `${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
    setSeen({
      chainId: scopedView.config.chain_id,
      to: scopedView.active_wallet,
      vault: scopedView.config.vault,
      multisig: scopedView.config.multisig,
      spendingLimit: scopedView.config.spending_limit,
      intentId,
      allowCreateAta: !scopedView.budu_ata_exists,
      maxSolNeed: scopedView.sol_need_lamports,
    });
    setStep("confirm");
  }

  async function submit() {
    if (!seen || !pw || busy) return;
    setBusy(true);
    setError(null);
    const password = pw;
    const submittedAmt = amount.trim();
    setPw("");
    try {
      const res = await invoke<VaultTopupResult>("topup_from_vault", {
        password,
        amount: submittedAmt,
        expectedChainId: seen.chainId,
        expectedTo: seen.to,
        expectedMultisig: seen.multisig,
        expectedSpendingLimit: seen.spendingLimit,
        intentId: seen.intentId,
        allowCreateAta: seen.allowCreateAta,
        maxSolNeed: seen.maxSolNeed,
      });
      setResult({
        signature: res.signature,
        status: res.status,
        chainId: seen.chainId,
        to: seen.to,
        amount: submittedAmt,
      });
      setStep("done");
      onDone();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <motion.div
      className={modalOverlay}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      onClick={(e) => {
        if (e.target === e.currentTarget && !busy) onClose();
      }}
    >
      <section
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-label={t("금고에서 충전", "Top up from vault")}
        className={cn(cardBase, "relative w-full max-w-sm my-auto px-6 py-6")}
      >
        {!busy && <CloseButton onClose={onClose} />}
        <div className="flex items-center gap-2 text-lg font-semibold">
          <Landmark size={18} className="text-[var(--color-ok)] shrink-0" />
          <span>{t("금고에서 충전", "Top up from vault")}</span>
          {!busy && <VaultHelpTip align="center" />}
        </div>

        {step === "done" && result ? (
          <VaultTopupDone receipt={result} onClose={onClose} />
        ) : loading && !scopedView ? (
          <div className="mt-4 space-y-4">
            <div className="rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-900)] px-4 py-3.5 space-y-2.5">
              <div className="flex justify-between gap-2">
                <Skel className="h-4 w-24" />
                <Skel className="h-4 w-28" />
              </div>
              <div className="flex justify-between gap-2">
                <Skel className="h-4 w-20" />
                <Skel className="h-4 w-24" />
              </div>
              <div className="flex justify-between gap-2">
                <Skel className="h-4 w-24" />
                <Skel className="h-4 w-32" />
              </div>
            </div>
            <Skel className="h-11 w-full rounded-xl" />
            <Skel className="h-10 w-full rounded-xl" />
          </div>
        ) : loadErr ? (
          <div className="mt-4 space-y-4">
            <p className="text-sm text-[var(--color-danger)] break-words">{loadErr}</p>
            <button type="button" onClick={onClose} className={cn(secondaryBtn, "w-full")}>
              {t("닫기", "Close")}
            </button>
          </div>
        ) : !scopedView ? (
          <div className="mt-4 space-y-4">
            <p className="text-md text-[var(--color-ink-500)]">
              {t("이 네트워크에 연결된 회사 금고가 없습니다.", "No company vault is connected on this network.")}
            </p>
            {onOpenVaultSettings && (
              <button type="button" onClick={onOpenVaultSettings} className={primaryBtn}>
                {t("금고 설정 바로가기", "Open vault settings")}
              </button>
            )}
            <button type="button" onClick={onClose} className={cn(secondaryBtn, "w-full")}>
              {t("닫기", "Close")}
            </button>
          </div>
        ) : step === "confirm" && seen ? (
          <VaultTopupConfirm
            seen={seen}
            amount={amount}
            pw={pw}
            setPw={setPw}
            busy={busy}
            error={error}
            onBack={() => {
              setPw("");
              setError(null);
              setStep("form");
            }}
            onSubmit={() => void submit()}
          />
        ) : (
          <div className="mt-4 space-y-4">
            <VaultTopupSummary
              view={scopedView}
              chain={chain}
              usdc={usdc}
              onOpenVaultSettings={onOpenVaultSettings}
            />

            {!canUse && (
              <p className="text-sm text-[var(--color-danger)]">
                {!scopedView.mint_matches_usdc
                  ? t("연결된 지출 한도가 USDC 용이 아닙니다.", "Connected spending limit is not for USDC.")
                  : !scopedView.member_authorized
                    ? t("현재 계정이 이 지출 한도의 서명자로 등록되어 있지 않습니다.", "This account is not a member of this spending limit.")
                    : t("이 지출 한도는 현재 계정으로의 충전을 허용하지 않습니다.", "This spending limit restricts destinations to another address.")}
              </p>
            )}

            <div>
              <div className="flex items-center justify-between mb-1.5">
                <label htmlFor="vault-topup-amount" className="text-sm text-[var(--color-ink-500)]">
                  {t("충전할 금액 (USDC)", "Amount to top up (USDC)")}
                </label>
                {maxUnits > 0n && (
                  <button
                    type="button"
                    onClick={() => setAmount(unitsToDecimal(maxUnits, 6))}
                    className="text-sm font-semibold text-[var(--color-ok)] hover:underline"
                  >
                    {t("최대", "Max")} {fmtExact(unitsToDecimal(maxUnits, 6))}
                  </button>
                )}
              </div>
              <input
                id="vault-topup-amount"
                type="text"
                inputMode="decimal"
                value={amount}
                onChange={(e) => setAmount(e.target.value)}
                placeholder="1.00"
                className={cn(inputBase, "text-md num")}
              />
              {amountErr && <p className="mt-1.5 text-sm text-[var(--color-danger)]">{amountErr}</p>}
              {!amountErr && solErr && <p className="mt-1.5 text-sm text-[var(--color-danger)]">{solErr}</p>}
              {!amountErr && !solErr && (
                <p className="mt-1.5 text-sm text-[var(--color-ink-500)] num">
                  {t(
                    `수수료 ${unitsToDecimal(solNeed, 9)} SOL (부두 지갑 부담${!scopedView.budu_ata_exists ? " · 첫 USDC 계좌 생성 포함" : ""})`,
                    `Fee ${unitsToDecimal(solNeed, 9)} SOL (paid by Budu wallet${!scopedView.budu_ata_exists ? ", incl. USDC account" : ""})`,
                  )}
                </p>
              )}
            </div>
            {error && <p className="text-sm text-[var(--color-danger)] break-words">{error}</p>}
            <button type="button" disabled={!formOk} onClick={goConfirm} className={primaryBtn}>
              {t("다음", "Continue")}
            </button>
          </div>
        )}
      </section>
    </motion.div>
  );
}
