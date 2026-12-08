import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowUpRight, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { chainFromId } from "@/lib/chain";
import { shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { when } from "@/lib/ledger";
import { primaryBtn, PwInput, secondaryBtn } from "@/components/ui";
import { SimilarAddressAlert } from "@/components/SimilarAddressAlert";
import { SimulationPreview } from "@/components/SimulationPreview";
import { Tag } from "@/components/win";
import type { SimilarMatch, SimPreview } from "@/lib/types";

export type Token = "USDC" | "SOL";
export type SendableToken = {
  mint: string;
  symbol: string;
  name: string;
  decimals: number;
  program: string;
  balance: string;
  raw: string;
  official: boolean;
};
export type SelectedToken =
  | { kind: "USDC"; symbol: "USDC"; decimals: 6; balance: string | undefined; official: true }
  | { kind: "SOL"; symbol: "SOL"; decimals: 9; balance: string | undefined; official: true }
  | {
      kind: "SPL";
      mint: string;
      symbol: string;
      name: string;
      decimals: number;
      program: string;
      balance: string;
      raw: string;
      official: boolean;
    };

export type Send = {
  ts: number;
  to: string;
  token: string;
  units: number;
  units_str?: string;
  mint?: string;
  decimals?: number;
  signature: string;
  status: string;
  detail: string;
};
/** `fee_lamports` = SOL 송금 수수료, `usdc_fee_lamports` = 토큰 송금 수수료(받는 쪽 계좌가 있을 때) — 둘 다 우선순위 수수료 포함. */
export type Rules = { fee_lamports: number; usdc_fee_lamports: number; priority: string; rent_exempt_min: number; ata_rent: number };
/** `sol_need` = 수수료(`fee_lamports`) + (받는 쪽 계좌가 없으면) 계좌 만들기 값. */
export type Quote = { ata_exists: boolean; sol_need: number; fee_lamports: number; rent_exempt_min: number };
export type QuoteState =
  | { to: string; chain: number; tokenKey: string; q: Quote }
  | { to: string; chain: number; tokenKey: string; err: string }
  | null;

export const DEC: Record<Token, number> = { SOL: 9, USDC: 6 };
export const ADDR = /^[1-9A-HJ-NP-Za-km-z]{32,44}$/;

/** "0.5" → 최소 단위 bigint. 형식이 틀리면 null (백엔드 parse_amount 와 같은 규칙 — 최종 판정은 백엔드). */
export function toUnits(s: string, dec: number): bigint | null {
  const m = new RegExp(`^(\\d*)(?:\\.(\\d{0,${dec}}))?$`).exec(s.trim());
  if (!m || (m[1] === "" && !m[2])) return null;
  return BigInt(m[1] || "0") * 10n ** BigInt(dec) + BigInt((m[2] ?? "").padEnd(dec, "0") || "0");
}

export function fromUnits(v: bigint, dec: number): string {
  const unit = 10n ** BigInt(dec);
  const int = v / unit;
  const frac = (v % unit).toString().padStart(dec, "0").replace(/0+$/, "");
  return frac ? `${int}.${frac}` : `${int}`;
}

export function stateOf(status: string): { tone: "ok" | "bad" | "idle"; text: string } {
  switch (status) {
    case "confirmed":
      return { tone: "ok", text: t("보냄", "sent") };
    case "failed":
      return { tone: "bad", text: t("실패 · 안 나감", "failed · not sent") };
    case "expired":
      return { tone: "idle", text: t("만료 · 안 나감", "expired · not sent") };
    case "unknown":
      // RPC 가 그 무렵 기록을 안 갖고 있어 결말을 못 정했다 — 나갔을 수 있다.
      return { tone: "bad", text: t("결말 모름 · 탐색기에서 확인", "unknown · check the explorer") };
    default:
      return { tone: "idle", text: t("확인 중 · 다시 보내지 마십시오", "checking · don't resend") };
  }
}

export function SendConfirmStep({
  units,
  dec,
  token,
  isSol,
  mint,
  chainId,
  fromAccount,
  addr,
  allowCreateAta,
  maxSolNeed,
  similarMatches = [],
  fee,
  priority,
  q,
  testnet,
  pw,
  onPwChange,
  error,
  busy,
  onBack,
  onSend,
  labelClass,
}: {
  units: bigint;
  dec: number;
  token: string;
  isSol: boolean;
  mint?: string;
  chainId: number;
  fromAccount: string;
  addr: string;
  allowCreateAta: boolean;
  maxSolNeed?: number;
  similarMatches?: SimilarMatch[];
  /** 이 송금의 수수료(기본 + 우선순위). */
  fee: bigint;
  /** 우선순위 수수료가 켜져 있는가 — 수수료 밑에 «포함» 을 적는다. */
  priority: boolean;
  q: QuoteState;
  testnet: boolean;
  pw: string;
  onPwChange: (v: string) => void;
  error: string | null;
  busy: boolean;
  onBack: () => void;
  onSend: () => void;
  labelClass: string;
}) {
  const [sim, setSim] = useState<SimPreview | null>(null);
  const [simLoading, setSimLoading] = useState(true);
  const [simNonce, setSimNonce] = useState(0);
  const amountStr = fromUnits(units, dec);

  useEffect(() => {
    setSim(null);
  }, [token, addr, amountStr, chainId, fromAccount, allowCreateAta, maxSolNeed, mint]);

  useEffect(() => {
    let live = true;
    setSimLoading(true);
    invoke<SimPreview>("simulate_send", {
      token,
      to: addr,
      amount: amountStr,
      expectedChainId: chainId,
      expectedFrom: fromAccount,
      allowCreateAta,
      maxSolNeed: maxSolNeed ?? null,
      mint: mint ?? null,
    })
      .then((res) => live && setSim(res))
      .catch((e) => live && setSim({ status: "unavailable", changes: [], error: String(e) }))
      .finally(() => live && setSimLoading(false));
    return () => {
      live = false;
    };
  }, [token, addr, amountStr, chainId, fromAccount, allowCreateAta, maxSolNeed, mint, simNonce]);

  const simBlocked = simLoading || sim?.status === "failed" || sim?.status === "mismatch";

  return (
    <div className="mt-6">
      <div className="flex items-baseline gap-1.5">
        <span className="num text-lg font-semibold">{amountStr}</span>
        <span className="text-lg font-semibold text-[var(--color-ink-500)]">{token}</span>
      </div>
      <dl className="mt-4 flex flex-col gap-2 text-md">
        {mint && (
          <div>
            <dt className={labelClass}>{t("토큰 민트", "Token mint")}</dt>
            <dd className="mt-0.5 font-mono text-sm break-all">{mint}</dd>
          </div>
        )}
        <div>
          <dt className={labelClass}>{t("보내는 계정", "From account")}</dt>
          <dd className="mt-0.5 font-mono text-sm break-all">{fromAccount}</dd>
        </div>
        <div>
          <dt className={labelClass}>{t("받는 주소", "Recipient")}</dt>
          <dd className="mt-0.5 font-mono text-sm break-all">{addr}</dd>
        </div>
        <div>
          <dt className={labelClass}>{t("수수료", "Network fee")}</dt>
          <dd className="mt-0.5 num">
            {!isSol && q && "q" in q && !q.q.ata_exists
              ? t(
                  `${fromUnits(BigInt(q.q.sol_need), 9)} SOL (${token} 계좌 만들기 포함)`,
                  `${fromUnits(BigInt(q.q.sol_need), 9)} SOL (incl. opening a ${token} account)`,
                )
              : `${fromUnits(fee, 9)} SOL`}
            {priority && <span className={cn("block", labelClass)}>{t("우선순위 수수료 포함", "Includes the priority fee")}</span>}
          </dd>
        </div>
      </dl>
      <SimulationPreview sim={sim} loading={simLoading} onRetry={() => setSimNonce((n) => n + 1)} className="mt-4" />
      {similarMatches.length > 0 && (
        <SimilarAddressAlert input={addr} matches={similarMatches} inputLabel={t("받는 주소", "Recipient")} className="mt-4" />
      )}
      {!testnet && (
        <p className="mt-4 text-sm text-[var(--color-danger)]">
          {t(`메인넷 — 실제 ${token} 가 나갑니다. 보낸 뒤엔 되돌릴 수 없습니다.`, `Mainnet — real ${token}. This can't be undone.`)}
        </p>
      )}
      <div className="mt-5">
        <PwInput value={pw} onChange={onPwChange} placeholder={t("비밀번호로 보내기", "Password to send")} autoFocus onEnter={() => !simBlocked && onSend()} />
      </div>
      {error && <p className="mt-3 text-sm text-[var(--color-danger)] break-all">{error}</p>}
      <div className="mt-5 grid grid-cols-[1fr_1.8fr] gap-2">
        <button type="button" onClick={onBack} disabled={busy} className={cn(secondaryBtn, "w-full")}>
          {t("뒤로", "Back")}
        </button>
        <button type="button" onClick={onSend} disabled={!pw || busy || simBlocked} className={primaryBtn}>
          {busy && <Loader2 size={15} className="animate-spin" />}
          {busy ? t("보내는 중…", "Sending…") : t("보내기", "Send")}
        </button>
      </div>
    </div>
  );
}

export function SendDoneStep({
  result,
  token,
}: {
  result: { signature: string; status: string; chainId: number };
  token: string;
}) {
  const rc = chainFromId(result.chainId);
  return (
    <div className="mt-6">
      <Tag tone={stateOf(result.status).tone}>{stateOf(result.status).text}</Tag>
      <p className="mt-3 text-md leading-relaxed text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
        {result.status === "confirmed"
          ? t("체인에서 확인했습니다.", "Confirmed on-chain.")
          : result.status === "failed"
            ? t(`체인에서 실패했습니다. ${token} 는 나가지 않았습니다(수수료만).`, `It failed on-chain. The ${token} didn't move (only the fee).`)
            : t(
                "보냈지만 아직 체인에서 확인하지 못했습니다. 나갔을 수 있으니 다시 보내지 말고, 잠시 뒤 이 시트를 다시 열어 확인하십시오.",
                "Sent, but not confirmed yet. It may have gone through — don't send again; reopen this sheet in a moment to check.",
              )}
      </p>
      <button
        type="button"
        onClick={() => void openUrl(`${rc.explorerTx}${result.signature}${rc.explorerTxSuffix}`).catch(() => {})}
        className={cn(secondaryBtn, "mt-4 w-full")}
      >
        <ArrowUpRight size={13} />
        {rc.explorerName}
      </button>
    </div>
  );
}

export function RecentSendsList({
  recent,
  labelClass,
}: {
  recent: { chainId: number; items: Send[] };
  labelClass: string;
}) {
  const rc = chainFromId(recent.chainId);
  return (
    <div className="mt-7">
      <p className={labelClass}>{t("최근 보낸 것", "Recent sends")}</p>
      <ul className="mt-2 flex flex-col gap-2">
        {recent.items.map((r) => {
          const s = stateOf(r.status);
          const tk = r.token || "SOL";
          const dec = r.mint ? (r.decimals ?? 0) : r.decimals && r.decimals > 0 ? r.decimals : tk === "USDC" ? 6 : tk === "SOL" ? 9 : 6;
          return (
            <li key={r.signature} className="flex items-center justify-between gap-3 text-sm">
              <button
                type="button"
                className="min-w-0 truncate text-left font-mono text-[var(--color-ink-500)] hover:underline"
                title={r.signature}
                onClick={() => void openUrl(`${rc.explorerTx}${r.signature}${rc.explorerTxSuffix}`).catch(() => {})}
              >
                {when(r.ts)} → {shortenAddress(r.to)}
              </button>
              <span className="shrink-0 flex items-center gap-2">
                <span className="num">
                  {fromUnits(BigInt(r.units_str || r.units), dec)} {tk}
                </span>
                <Tag tone={s.tone}>{s.text}</Tag>
              </span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

export function makeSendIntentId(): string {
  return typeof crypto !== "undefined" && "randomUUID" in crypto
    ? crypto.randomUUID()
    : `send-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}

export function SendFeeNote({
  token,
  isSol,
  fee,
  q,
  rulesReady,
}: {
  token: string;
  isSol: boolean;
  fee: bigint;
  q: QuoteState;
  rulesReady: boolean;
}) {
  return (
    <p className={cn("text-sm leading-relaxed text-[var(--color-ink-500)]", !rulesReady && "invisible")}>
      {isSol
        ? t(`수수료 ${fromUnits(fee, 9)} SOL이 발생합니다.`, `A ${fromUnits(fee, 9)} SOL network fee applies.`)
        : q && "q" in q && !q.q.ata_exists
          ? t(
              `받는 쪽에 아직 ${token} 계좌가 없어 만들어 줍니다 — 수수료 ${fromUnits(fee, 9)} SOL 에 계좌 값 ${fromUnits(BigInt(q.q.sol_need) - fee, 9)} SOL 이 더 듭니다.`,
              `The recipient has no ${token} account yet, so this opens one — ${fromUnits(BigInt(q.q.sol_need) - fee, 9)} SOL on top of the ${fromUnits(fee, 9)} SOL fee.`,
            )
          : t(`수수료 ${fromUnits(fee, 9)} SOL이 발생합니다.`, `A ${fromUnits(fee, 9)} SOL network fee applies.`)}
    </p>
  );
}
