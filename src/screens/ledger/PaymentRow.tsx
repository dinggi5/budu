import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AnimatePresence, motion } from "framer-motion";
import { AlertTriangle, ExternalLink } from "lucide-react";
import { cn } from "@/lib/cn";
import { chainFromId, explorerAddrUrl, explorerTxUrl, useChain } from "@/lib/chain";
import { locale, t } from "@/lib/i18n";
import { useJobNames } from "@/lib/jobNames";
import { useCopy } from "@/lib/useCopy";
import { entryFacts, formatReason, hhmm, money, shortReason } from "@/lib/ledger";
import { MASK, usePrivacy } from "@/lib/privacy";
import type { HistoryEntry } from "@/lib/types";
import { Addr, FactRow, Selectable, Tag, faint, hairline, ink, muted, sunken } from "@/components/win";
import { buildHistoryStepper, PaymentStepper } from "@/components/approval/PaymentStepper";

/** 결제 한 줄 — 무엇 + 금액 / 두 줄 미리보기 / 꼬리표. 누르면 그 줄 바로 아래에 세부가 펼쳐진다(옆 패널 없음). */
const maskAmounts = (s: string) => s.replace(/\d[\d,]*(?:\.\d+)?\s*(?:USDC|SOL|USDT|KRW|USD|원)/gi, MASK);

export function PaymentRow({
  entry,
  chainId,
  on,
  onPick,
  jobLabel,
}: {
  entry: HistoryEntry;
  chainId?: number;
  on: boolean;
  onPick: () => void;
  /** «모든 결제» 에서만 — 어느 작업인지 꼬리표 옆에. */
  jobLabel?: string;
}) {
  const { hideBalances } = usePrivacy();
  const f = entryFacts(entry);
  // 미리보기는 짧게 — 사유는 앞머리를 떼고, 주소·포트는 세부에만.
  const rawPreview = f.undelivered || f.tone === "bad" ? shortReason(f.why) : hhmm(entry.ts);
  const preview = hideBalances && (f.undelivered || f.tone === "bad") ? maskAmounts(rawPreview) : rawPreview;
  return (
    <li className={cn("border-b last:border-b-0", hairline)}>
      <Selectable on={on} onClick={onPick} className="px-3 py-3 my-0.5">
        <span className="flex items-baseline justify-between gap-3">
          <span className={cn("min-w-0 truncate text-md font-semibold", ink)}>{f.what}</span>
          <span
            className={cn(
              "num shrink-0 text-md",
              f.struck ? "line-through text-[var(--color-ink-300)]" : f.tone === "bad" ? "text-[var(--color-danger)]" : ink,
            )}
          >
            {hideBalances ? MASK : money(entry.amount)}
          </span>
        </span>
        <span
          className={cn(
            "mt-0.5 block text-sm leading-snug line-clamp-2 break-words",
            f.undelivered || f.tone === "bad" ? "text-[var(--color-danger)]" : muted,
          )}
        >
          {f.undelivered && <AlertTriangle size={11} className="inline -mt-0.5 mr-1" />}
          {preview}
        </span>
        <span className="mt-1.5 flex items-center gap-1.5 min-w-0">
          <Tag tone={f.tone}>{f.state}</Tag>
          {jobLabel && <span className={cn("truncate text-sm", faint)}>{jobLabel}</span>}
        </span>
      </Selectable>
      <AnimatePresence initial={false}>
        {on && (
          <motion.div
            key="detail"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.18, ease: [0.2, 0, 0, 1] }}
            className="overflow-hidden"
          >
            <PaymentDetail entry={entry} chainId={chainId} />
          </motion.div>
        )}
      </AnimatePresence>
    </li>
  );
}

/** 조달 영수증 JSON 에서 원천 API 감사 증빙(`source_evidence`)을 안전하게 읽는다. */
function parseSourceEvidence(entry: HistoryEntry): {
  source_hash: string;
  source: string;
  provider: string;
  collected_at: string;
  attestations?: { kind: string }[];
} | null {
  if (!entry.receipt?.message) return null;
  try {
    const parsed = JSON.parse(entry.receipt.message);
    const se = parsed?.source_evidence;
    if (
      se &&
      typeof se === "object" &&
      typeof se.source_hash === "string" &&
      /^[0-9a-f]{64}$/.test(se.source_hash) &&
      typeof se.provider === "string" &&
      typeof se.source === "string"
    ) {
      return se;
    }
  } catch {
    /* ignore malformed receipt */
  }
  return null;
}

/** 줄 아래에 펼쳐지는 세부 — 고른 결제 하나의 모든 사실. 금액·무엇·상태는 위 줄에 이미 있어 되풀이하지 않는다. */
export function PaymentDetail({ entry, chainId }: { entry: HistoryEntry; chainId?: number }) {
  const { hideBalances } = usePrivacy();
  const activeChain = useChain();
  const chain = chainId !== undefined ? chainFromId(chainId) : activeChain;
  const names = useJobNames();
  const f = entryFacts(entry);
  const sourceEv = parseSourceEvidence(entry);
  const reason = entry.status === "blocked" || entry.status === "failed" ? formatReason(entry.detail) : "";
  const job = (entry.job ?? "").trim();
  const full = new Date(entry.ts * 1000).toLocaleString(locale(), {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
  const stepper = buildHistoryStepper(entry);
  const stepNote = hideBalances && stepper.note ? maskAmounts(stepper.note) : stepper.note;
  return (
    <div className="px-3 pb-4 pt-1" aria-label={t("결제 상세", "Payment details")}>
      <PaymentStepper steps={stepper.steps} note={stepNote} noteTone={stepper.noteTone} className="mb-2.5" />
      {(f.undelivered || reason) && (
        <p className="mb-2 rounded-[10px] bg-[var(--color-danger-tint)] px-3 py-2.5 text-sm leading-relaxed text-[var(--color-danger)]">
          {hideBalances ? maskAmounts(f.undelivered ? f.why : reason) : f.undelivered ? f.why : reason}
        </p>
      )}
      <dl className={cn("rounded-[12px] px-4 py-2", sunken)}>
        <FactRow name={t("시각", "Time")}>
          <span className="num">{full}</span>
        </FactRow>
        {entry.resource && (
          <FactRow name={t("결제 대상", "Paid for")}>
            <span className="text-sm break-all">{entry.resource}</span>
          </FactRow>
        )}
        <FactRow name={t("받는 주소", "Paid to")}>
          <Addr value={entry.to} explorer={explorerAddrUrl(chain, entry.to)} />
        </FactRow>
        {job && (
          <FactRow name={t("프로젝트", "Project")}>
            {names.label(job)}
            {names.renamed(job) && <span className={cn("block text-sm", muted)}>{t(`AI 이름표 ${job}`, `AI label ${job}`)}</span>}
          </FactRow>
        )}
        {entry.settle_tx && (
          <FactRow name={t("정산 거래", "Settlement tx")}>
            <Addr value={entry.settle_tx} explorer={f.link ? explorerTxUrl(chain, f.link) : undefined} />
          </FactRow>
        )}
        {sourceEv && (
          <FactRow name={t("원천 증빙", "Source audit")}>
            <span className="block break-words">{sourceEv.provider}</span>
            <span className={cn("block font-mono text-sm", muted)} title={sourceEv.source_hash}>
              SHA-256 {sourceEv.source_hash.slice(0, 16)}…
              {sourceEv.attestations?.length ? ` · ${sourceEv.attestations.map((a) => a.kind).join(", ")}` : ""}
            </span>
          </FactRow>
        )}
        <FactRow name={t("확인", "Checked")}>
          {entry.checked ? (
            f.link ? (
              <button
                type="button"
                onClick={() => void openUrl(explorerTxUrl(chain, f.link)).catch(() => {})}
                className="inline-flex items-center gap-1 hover:underline underline-offset-2"
              >
                {t("체인에서 확인했습니다", "Confirmed on-chain")}
                <ExternalLink size={12} className={muted} />
              </button>
            ) : (
              t("체인에서 확인했습니다", "Confirmed on-chain")
            )
          ) : entry.status === "settled" ? (
            t("판매자 보고뿐입니다. 체인 확인을 기다립니다", "Seller's word only, waiting for the chain")
          ) : (
            t("해당 없음", "n/a")
          )}
        </FactRow>
        {entry.status === "settled" && (entry.settle_tx || import.meta.env.BUDU_BROWSER_DEMO) && <VerifyLinkRow signature={entry.detail} />}
      </dl>
    </div>
  );
}

/** 웹 검증 링크 — 정산 tx · AI 예산 · 조달 영수증 · 회사 도메인을 `#` 뒤에 담은 주소. 복사해서 감사인·거래처에 건넨다. */
function VerifyLinkRow({ signature }: { signature: string }) {
  const [copied, copy] = useCopy();
  const [error, setError] = useState("");
  async function link(): Promise<string | null> {
    setError("");
    try {
      return await invoke<string>("verify_link", { signature });
    } catch (e) {
      setError(String(e));
      return null;
    }
  }
  return (
    <FactRow name={import.meta.env.BUDU_BROWSER_DEMO ? t("검증 예시 · devnet 실결제", "Verification example · real devnet payment") : t("검증", "Verify")}>
      <span className="inline-flex items-center gap-3">
        <button type="button" onClick={() => void link().then((u) => {
            if (u) copy(u);
          })} className="hover:underline underline-offset-2">
          {copied ? t("복사됨", "Copied") : t("검증 링크 복사", "Copy verification link")}
        </button>
        <button
          type="button"
          onClick={() => void link().then((u) => {
            if (u) openUrl(u).catch(() => {});
          })}
          className="inline-flex items-center gap-1 hover:underline underline-offset-2"
        >
          {t("열기", "Open")}
          <ExternalLink size={12} className={muted} />
        </button>
      </span>
      {error && <span className="block text-sm text-[var(--color-danger)] break-all">{error}</span>}
    </FactRow>
  );
}
