// 빈 토큰 계정 닫기 시트 — 잔액이 0 인 토큰 계정을 닫고 SOL 예치금을 돌려받는다.
//
// 보내기와 같은 «사람의 길» 이다 — AI는 여기 닿지 못하고, 언제나 사람이 비밀번호로 서명한다(백엔드 `reclaim/mod.rs`).
// 돈이 지갑 밖으로 나가지 않는다: 예치금은 이 지갑으로 돌아오고, 드는 것은 수수료뿐이다.
// 순서: 닫을 계정·돌려받는 SOL·수수료 확인 + 비밀번호 → 결과.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { motion } from "framer-motion";
import { ArrowUpRight, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { chainFromId } from "@/lib/chain";
import { holdLangReload, t } from "@/lib/i18n";
import { useClearOnHidden } from "@/lib/privacy";
import type { EmptyAccountsScope } from "@/lib/reclaim";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { fromUnits } from "@/components/send/sendParts";
import { cardBase, CloseButton, modalOverlay, primaryBtn, PwInput, secondaryBtn } from "@/components/ui";
import { ink, muted, Tag } from "@/components/win";

type CloseResult = { signature: string; status: string; closed: number; lamports: number };

const sol = (lamports: number | bigint) => `${fromUnits(BigInt(lamports), 9)} SOL`;
const accountsEn = (n: number) => `${n} account${n === 1 ? "" : "s"}`;

export function ReclaimSheet({
  found,
  labelOf,
  suspended = false,
  onBusyChange,
  onClose,
  onClosed,
}: {
  /** 시트를 열 때 본 목록 — 그 네트워크·계정을 백엔드가 서명 전에 다시 대조한다. */
  found: EmptyAccountsScope;
  /** 민트 주소 → 화면에 보일 이름(목록에 있는 토큰이면 심볼, 아니면 축약 주소). */
  labelOf: (mint: string) => string;
  /** 위에 더 높은 모달(결제 승인 등)이 떠 있을 때 Esc·포커스를 멈춘다. */
  suspended?: boolean;
  /** 서명해 보내는 동안 true — 그 사이 네트워크·계정 전환과 시트 닫힘을 막는 데 쓴다. */
  onBusyChange?: (busy: boolean) => void;
  onClose: () => void;
  /** 닫기 요청이 나간 뒤 — 결과 상태와 요청한 계정들을 알려 잔액과 목록을 다시 읽게 한다. */
  onClosed: (status: string, accounts: string[]) => void;
}) {
  const dialogRef = useRef<HTMLElement>(null);
  const busyRef = useRef(false);
  const [pw, setPw] = useState("");
  useClearOnHidden(() => setPw(""));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<CloseResult | null>(null);
  const chain = chainFromId(found.chainId);

  // 한 번에 닫을 수 있는 만큼만 — 남은 계정은 닫은 뒤 다시 열면 이어서 닫는다.
  const batch = found.accounts.slice(0, found.max_per_tx);
  const rest = found.accounts.length - batch.length;
  const total = batch.reduce((sum, a) => sum + BigInt(a.lamports), 0n);
  const fee = BigInt(found.fee_lamports);

  useFocusTrap(dialogRef, !suspended);
  useEffect(() => (busy ? holdLangReload() : undefined), [busy]);
  useEffect(() => {
    onBusyChange?.(busy);
    return () => onBusyChange?.(false);
  }, [busy, onBusyChange]);
  // Esc = 닫기(서명해 보내는 중이거나 더 높은 모달이 떠 있을 땐 닫지 않는다).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (suspended || e.key !== "Escape" || busyRef.current) return;
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [suspended, onClose]);

  async function closeAccounts() {
    if (!pw || busyRef.current) return;
    const pass = pw;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    setPw("");
    const accounts = batch.map((a) => a.account);
    try {
      const r = await invoke<CloseResult>("close_empty_token_accounts", {
        password: pass,
        accounts,
        expectedChainId: found.chainId,
        expectedFrom: found.address,
      });
      setResult(r);
      onClosed(r.status, accounts);
    } catch (e) {
      setError(String(e));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  const title = t("빈 토큰 계정 닫기", "Close empty token accounts");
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
      <motion.section
        ref={dialogRef}
        tabIndex={-1}
        initial={{ opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.18, ease: [0.2, 0, 0, 1] }}
        className={cn(cardBase, "relative w-full max-w-sm my-auto px-7 py-7 outline-none")}
        role="dialog"
        aria-modal="true"
        aria-label={title}
      >
        {!busy && <CloseButton onClose={onClose} />}
        <h2 className="text-lg font-semibold">{title}</h2>

        {!result && (
          <div className="mt-2">
            <p className={cn("text-md leading-relaxed", muted)}>
              {t(
                "잔액이 0인 토큰 계정을 닫으면, 계정을 만들 때 맡겨 둔 SOL 을 이 지갑으로 돌려받습니다. 같은 토큰을 다시 받으려면 계정을 새로 만들어야 하고, 그때 SOL 을 다시 맡기게 됩니다.",
                "Closing token accounts with a zero balance returns the SOL deposited when they were opened to this wallet. To receive the same token again, the account has to be opened again, which takes a new SOL deposit.",
              )}
            </p>
            <ul className="mt-5 flex flex-col gap-2 max-h-44 overflow-y-auto">
              {batch.map((a) => (
                <li key={a.account} className="flex items-center justify-between gap-3 text-md">
                  <span className={cn("min-w-0 truncate", ink)} title={a.mint}>
                    {labelOf(a.mint)}
                  </span>
                  <span className={cn("num shrink-0", muted)}>{sol(a.lamports)}</span>
                </li>
              ))}
            </ul>
            <dl className="mt-5 flex flex-col gap-2 text-md">
              <div className="flex items-baseline justify-between gap-3">
                <dt className={cn("text-sm", muted)}>
                  {t(`돌려받는 SOL (계정 ${batch.length}개)`, `SOL returned (${accountsEn(batch.length)})`)}
                </dt>
                <dd className="num font-semibold">{sol(total)}</dd>
              </div>
              <div className="flex items-baseline justify-between gap-3">
                <dt className={cn("text-sm", muted)}>{t("수수료", "Network fee")}</dt>
                <dd className="num">{sol(fee)}</dd>
              </div>
            </dl>
            {rest > 0 && (
              <p className={cn("mt-3 text-sm", muted)}>
                {t(
                  `한 번에 ${found.max_per_tx}개까지 닫습니다. 남은 ${rest}개는 이 창을 다시 열어 닫으십시오.`,
                  `Up to ${found.max_per_tx} accounts close at a time. Reopen this window to close the remaining ${rest}.`,
                )}
              </p>
            )}
            <div className="mt-5">
              <PwInput
                value={pw}
                onChange={setPw}
                placeholder={t("비밀번호로 닫기", "Password to close")}
                autoFocus
                disabled={busy}
                onEnter={closeAccounts}
              />
            </div>
            {error && <p className="mt-3 text-sm text-[var(--color-danger)] break-all">{error}</p>}
            <button type="button" onClick={closeAccounts} disabled={!pw || busy} className={cn(primaryBtn, "mt-5")}>
              {busy && <Loader2 size={15} className="animate-spin" />}
              {busy ? t("닫는 중…", "Closing…") : t("닫고 돌려받기", "Close and get SOL back")}
            </button>
          </div>
        )}

        {result && (
          <div className="mt-6">
            <Tag tone={result.status === "confirmed" ? "ok" : result.status === "failed" ? "bad" : "idle"}>
              {result.status === "confirmed"
                ? t("닫음", "closed")
                : result.status === "failed"
                  ? t("실패 · 안 닫힘", "failed · not closed")
                  : t("확인 중", "checking")}
            </Tag>
            <p className="mt-3 text-md leading-relaxed text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
              {result.status === "confirmed"
                ? t(
                    `계정 ${result.closed}개를 닫고 ${sol(result.lamports)} 을 돌려받았습니다.`,
                    `Closed ${accountsEn(result.closed)} and got ${sol(result.lamports)} back.`,
                  )
                : result.status === "failed"
                  ? t(
                      "체인에서 실패했습니다. 계정은 그대로이고 수수료만 나갔습니다.",
                      "It failed on-chain. The accounts are unchanged and only the fee was charged.",
                    )
                  : t(
                      "요청을 보냈지만 아직 체인에서 확인하지 못했습니다. 잠시 뒤 잔액을 확인하거나 탐색기에서 확인하십시오.",
                      "The request was sent but isn't confirmed yet. Check your balance in a moment, or look it up in the explorer.",
                    )}
            </p>
            <button
              type="button"
              onClick={() => void openUrl(`${chain.explorerTx}${result.signature}${chain.explorerTxSuffix}`).catch(() => {})}
              className={cn(secondaryBtn, "mt-4 w-full")}
            >
              <ArrowUpRight size={13} />
              {chain.explorerName}
            </button>
          </div>
        )}
      </motion.section>
    </motion.div>
  );
}
