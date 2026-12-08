// 회사 금고 오른쪽 패널 — 서명자 구성 · 충전 기록(타임라인) · 온체인 주소.
// 홈의 JobPanel 과 같은 320px 회색 판 문법을 따른다.

import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AnimatePresence, motion } from "framer-motion";
import { Check, ChevronDown, Copy, ExternalLink } from "lucide-react";
import { cn } from "@/lib/cn";
import { chainFromId, explorerTxUrl } from "@/lib/chain";
import { fmtExact, shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { when } from "@/lib/ledger";
import { MASK, usePrivacy } from "@/lib/privacy";
import { useCopy } from "@/lib/useCopy";
import { Skel, ink, inkSoft, muted, sunken, usePref } from "@/components/win";
import {
  topupStatusLabel,
  unitsToDecimal,
  type VaultConfig,
  type VaultStatusView,
  type VaultTopupRecord,
} from "@/lib/vault";

export function VaultSidePanel({
  config,
  view,
  verifiedVault,
  topups,
  className,
}: {
  config: VaultConfig | null;
  view: VaultStatusView | null;
  verifiedVault: string | null;
  topups: VaultTopupRecord[];
  className?: string;
}) {
  const [logOpen, setLogOpen] = usePref<"open" | "closed">("vaultLog", "open");
  const [infoOpen, setInfoOpen] = useState(false);
  const [copied, copy, copiedText] = useCopy();

  return (
    <aside
      className={cn("min-w-0 px-6 pt-14 pb-6 overflow-y-auto", sunken, className)}
      aria-label={t("금고 서명자와 충전 기록", "Vault signers and top-up log")}
    >
      {/* 서명자 구성 */}
      <div className="flex items-center justify-between mb-3 min-h-8">
        <h2 className={cn("text-md font-semibold", inkSoft)}>{t("서명자 구성", "Signers")}</h2>
        {view && (
          <span className={cn("text-sm num", muted)}>
            {t(`임계값 ${view.threshold} · 멤버 ${view.member_count}명`, `Threshold ${view.threshold} · ${view.member_count} members`)}
          </span>
        )}
      </div>

      {!view ? (
        config ? (
          <div className="space-y-2.5">
            <Skel className="h-4 w-44" />
            <Skel className="h-4 w-36" />
          </div>
        ) : (
          <p className={cn("text-sm leading-relaxed", muted)}>
            {t("연결된 금고가 없습니다.", "No vault connected.")}
          </p>
        )
      ) : (
        <div className="space-y-2">
          <ol className="space-y-1.5 text-sm">
            {(view.members ?? []).map((m, i) => (
              <li key={m} className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 min-w-0">
                  <span className={cn("num shrink-0", muted)}>{i + 1}.</span>
                  <span className={cn("font-mono truncate", ink)}>{shortenAddress(m)}</span>
                  {m === view.active_wallet && (
                    <span className="text-[var(--color-ok)] shrink-0">{t("이 지갑", "This wallet")}</span>
                  )}
                </div>
                <button
                  type="button"
                  onClick={() => void copy(m)}
                  aria-label={t("서명자 주소 복사", "Copy signer address")}
                  className={cn("p-1 shrink-0 hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]", muted)}
                >
                  {copied && copiedText === m ? <Check size={12} className="text-[var(--color-ok)]" /> : <Copy size={12} />}
                </button>
              </li>
            ))}
          </ol>
          <p className={cn("text-sm leading-relaxed pt-1", muted)}>
            {t("서명자 변경과 다중 승인은 Squads 앱에서 관리합니다.", "Manage signers and multisig approvals in Squads.")}
          </p>
        </div>
      )}

      {/* 충전 기록 — 홈 일지(JobPanel)와 같은 타임라인 점 스타일 */}
      <button
        type="button"
        onClick={() => setLogOpen(logOpen === "open" ? "closed" : "open")}
        aria-expanded={logOpen === "open"}
        className={cn("mt-9 mb-4 w-full flex items-center justify-between text-md font-semibold", inkSoft)}
      >
        <span>{t("충전 기록", "Top-up log")}</span>
        <ChevronDown
          size={15}
          className={cn("transition-transform duration-[var(--duration-fast)]", muted, logOpen === "closed" && "-rotate-90")}
          aria-hidden
        />
      </button>
      <AnimatePresence initial={false}>
        {logOpen === "open" && (
          <motion.div
            key="vault-log"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.18, ease: [0.2, 0, 0, 1] }}
            className="overflow-hidden"
          >
            {topups.length === 0 ? (
              <p className={cn("text-sm leading-relaxed", muted)}>
                {t("아직 금고에서 충전한 기록이 없습니다.", "No vault top-ups yet.")}
              </p>
            ) : (
              <ol>
                {topups.map((r) => (
                  <TopupLogRow key={r.signature} r={r} />
                ))}
              </ol>
            )}
          </motion.div>
        )}
      </AnimatePresence>

      {/* 온체인 주소 세부 정보 (기본 접힘) */}
      {config && (
        <>
          <button
            type="button"
            onClick={() => setInfoOpen((v) => !v)}
            aria-expanded={infoOpen}
            className={cn("mt-8 mb-3 w-full flex items-center justify-between text-md font-semibold", inkSoft)}
          >
            <span>{t("온체인 주소", "On-chain addresses")}</span>
            <ChevronDown
              size={15}
              className={cn("transition-transform duration-[var(--duration-fast)]", muted, !infoOpen && "-rotate-90")}
              aria-hidden
            />
          </button>
          {infoOpen && (
            <div className="space-y-2 text-sm">
              {[
                { label: t("멀티시그", "Multisig"), addr: config.multisig },
                { label: t("지출 한도", "Spending limit"), addr: config.spending_limit },
                ...(verifiedVault ? [{ label: t("금고 입금", "Vault"), addr: verifiedVault }] : []),
              ].map((row) => (
                <div key={row.label} className="flex items-center justify-between gap-2">
                  <span className={muted}>{row.label}</span>
                  <button
                    type="button"
                    onClick={() => void copy(row.addr)}
                    className="inline-flex items-center gap-1 font-mono hover:text-[var(--color-ok)]"
                  >
                    <span>{shortenAddress(row.addr)}</span>
                    {copied && copiedText === row.addr ? (
                      <Check size={12} className="text-[var(--color-ok)]" />
                    ) : (
                      <Copy size={12} className={muted} />
                    )}
                  </button>
                </div>
              ))}
            </div>
          )}
        </>
      )}
    </aside>
  );
}

function TopupLogRow({ r }: { r: VaultTopupRecord }) {
  const [open, setOpen] = useState(false);
  const { hideBalances } = usePrivacy();
  const [copiedTx, copyTx] = useCopy();
  const [copyFailed, setCopyFailed] = useState(false);
  const tone =
    r.status === "confirmed" ? "ok" : r.status === "failed" || r.status === "expired" ? "bad" : "idle";
  const amt = fmtExact(unitsToDecimal(BigInt(r.units_str || String(r.units)), 6));
  async function handleCopyTx() {
    if (!r.signature) return;
    const ok = await copyTx(r.signature);
    setCopyFailed(!ok);
  }
  return (
    <li className="pb-4">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        className="relative w-full text-left pl-[22px] rounded-[8px]"
      >
        <span
          className={cn(
            "absolute left-0 top-1 w-[9px] h-[9px] rounded-full bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-800)] ring-2 ring-inset",
            tone === "ok" && "ring-[var(--color-ok)]",
            tone === "bad" && "ring-[var(--color-danger)]",
            tone === "idle" && "ring-[var(--color-ink-300)]",
          )}
          aria-hidden
        />
        <span className={cn("block text-sm num", muted)}>
          {when(r.ts)} · {topupStatusLabel(r.status)}
        </span>
        <span className={cn("mt-0.5 flex justify-between gap-3 text-md font-semibold", ink)}>
          <span className="min-w-0 truncate">{t("부두 지갑으로 충전", "Top-up to Budu")}</span>
          <span className={cn("num shrink-0", tone === "bad" && "text-[var(--color-danger)]")}>
            {hideBalances ? MASK : `+${amt}`}
          </span>
        </span>
      </button>
      {open && (
        <div className="mt-2 pl-[22px] space-y-1.5 text-sm">
          <p className={cn("font-mono", muted)}>
            {t("받는 지갑", "To")}: {shortenAddress(r.to)}
          </p>
          {r.signature && (
            <>
              <div className="flex items-center justify-between gap-2">
                <span className={cn("font-mono truncate", muted)} title={r.signature}>
                  TX: {shortenAddress(r.signature)}
                </span>
                <button
                  type="button"
                  onClick={() => void handleCopyTx()}
                  aria-label={
                    copiedTx
                      ? t("트랜잭션 해시 복사됨", "Transaction hash copied")
                      : t("트랜잭션 해시 복사", "Copy transaction hash")
                  }
                  className={cn(
                    "inline-flex items-center gap-1 shrink-0 hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]",
                    copiedTx ? "text-[var(--color-ok)]" : muted,
                  )}
                >
                  {copiedTx ? <Check size={12} /> : <Copy size={12} />}
                  <span>{copiedTx ? t("복사됨", "Copied") : t("복사", "Copy")}</span>
                </button>
              </div>
              <span className="sr-only" role="status" aria-live="polite">
                {copiedTx
                  ? t("트랜잭션 해시를 복사했습니다.", "Copied transaction hash.")
                  : copyFailed
                    ? t("클립보드 복사에 실패해 전체 해시를 표시했습니다.", "Clipboard copy failed; showing full hash.")
                    : ""}
              </span>
              {copyFailed && (
                <div className="space-y-1">
                  <p className="text-sm text-[var(--color-danger)]">
                    {t("자동 복사에 실패했습니다. 아래 해시를 직접 복사하세요.", "Couldn't copy automatically. Copy the hash below.")}
                  </p>
                  <code className={cn("block font-mono text-sm break-all select-all", inkSoft)}>{r.signature}</code>
                </div>
              )}
              <button
                type="button"
                onClick={() => void openUrl(explorerTxUrl(chainFromId(r.chain_id), r.signature))}
                className="inline-flex items-center gap-1 text-[var(--color-ok)] hover:underline"
              >
                {t("탐색기에서 보기", "View on explorer")}
                <ExternalLink size={12} />
              </button>
            </>
          )}
        </div>
      )}
    </li>
  );
}
