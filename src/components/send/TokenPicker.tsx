// 보내기 시트 토큰 선택기 — USDC · SOL + 지갑이 보유한 모든 SPL / Token-2022 토큰.

import { useState } from "react";
import { Check, ChevronDown, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { fmtExact, shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { TokenIcon } from "@/components/TokenIcon";
import { fromUnits, toUnits, type QuoteState, type Rules, type SelectedToken, type SendableToken } from "./sendParts";

const TOKEN_2022_PROGRAM = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb";

export function tokenKeyOf(tok: SelectedToken): string {
  return tok.kind === "SPL" ? tok.mint : tok.kind;
}

/** 보조 USDC 계좌가 최대 송금 가능 계좌로 반환된 경우(기본 ATA 가 비었거나 동결·소액) 그 잔액을 기본 USDC 행에 반영한다. */
export function splitAuxUsdc(usdc: string | undefined, splTokens: SendableToken[]) {
  const auxUsdc = splTokens.find((tok) => tok.official && tok.symbol === "USDC");
  const extraTokens = auxUsdc ? splTokens.filter((tok) => tok !== auxUsdc) : splTokens;
  if (!auxUsdc) return { effectiveUsdc: usdc, extraTokens };
  return { effectiveUsdc: auxUsdc.balance, extraTokens };
}

export function resolveSelectedToken(
  selectedKey: string,
  sol: string | undefined,
  usdc: string | undefined,
  splTokens: SendableToken[],
): SelectedToken {
  const { effectiveUsdc, extraTokens } = splitAuxUsdc(usdc, splTokens);
  if (selectedKey === "SOL") return { kind: "SOL", symbol: "SOL", decimals: 9, balance: sol, official: true };
  const found = extraTokens.find((tok) => tok.mint === selectedKey);
  if (found) return { kind: "SPL", ...found };
  return { kind: "USDC", symbol: "USDC", decimals: 6, balance: effectiveUsdc, official: true };
}

export function evaluateSendForm(p: {
  selected: SelectedToken;
  sol: string | undefined;
  usdc: string | undefined;
  amount: string;
  rules: Rules;
  rulesReady: boolean;
  q: QuoteState;
}) {
  const isSol = p.selected.kind === "SOL";
  const dec = p.selected.decimals;
  const solHave = p.sol != null ? toUnits(p.sol, 9) : null;
  const tokenHave =
    p.selected.kind === "SOL"
      ? solHave
      : p.selected.kind === "USDC"
        ? p.selected.balance != null
          ? toUnits(p.selected.balance, 6)
          : null
        : BigInt(p.selected.raw);
  const units = toUnits(p.amount, dec);
  const fee = BigInt(isSol ? p.rules.fee_lamports : p.q && "q" in p.q ? p.q.q.fee_lamports : p.rules.usdc_fee_lamports);
  let amountErr: string | null = null;
  let solErr: string | null = null;
  let max: bigint | null = null;
  if (isSol) {
    max = p.rulesReady && solHave != null && solHave > fee ? solHave - fee : null;
    if (p.amount.trim() !== "") {
      if (units == null || units === 0n) amountErr = t("금액을 숫자로 적어 주십시오", "Enter an amount");
      else if (solHave != null && units + fee > solHave) amountErr = t("수수료까지 SOL 이 모자랍니다", "Not enough SOL including the fee");
    }
  } else {
    max = tokenHave != null && tokenHave > 0n ? tokenHave : null;
    if (p.amount.trim() !== "") {
      if (units == null || units === 0n) amountErr = t("금액을 숫자로 적어 주십시오", "Enter an amount");
      else if (tokenHave != null && units > tokenHave) {
        amountErr = t(`${p.selected.symbol} 잔액이 모자랍니다`, `Not enough ${p.selected.symbol}`);
      }
    }
    if (p.q && "q" in p.q && solHave != null) {
      const need = BigInt(p.q.q.sol_need);
      const rest = solHave - need;
      if (rest < 0n || (rest > 0n && rest < BigInt(p.q.q.rent_exempt_min))) {
        const min = rest < 0n ? need : need + BigInt(p.q.q.rent_exempt_min);
        solErr = t(
          `${p.selected.symbol} 송금에 SOL 이 ${fromUnits(min, 9)} 필요합니다 — 받기로 SOL 을 채우십시오`,
          `Sending ${p.selected.symbol} needs ${fromUnits(min, 9)} SOL — top up SOL with Receive`,
        );
      }
    }
  }
  const quoteErr = !isSol && p.q && "err" in p.q ? p.q.err : null;
  return { isSol, dec, units, fee, amountErr, solErr, quoteErr, max };
}

export function TokenPicker({
  selected,
  sol,
  usdc,
  splTokens,
  loading,
  loadError,
  onSelect,
}: {
  selected: SelectedToken;
  sol: string | undefined;
  usdc: string | undefined;
  splTokens: SendableToken[];
  loading: boolean;
  loadError: string | null;
  onSelect: (next: SelectedToken) => void;
}) {
  const [open, setOpen] = useState(false);

  const { effectiveUsdc, extraTokens } = splitAuxUsdc(usdc, splTokens);
  const items: SelectedToken[] = [
    { kind: "USDC", symbol: "USDC", decimals: 6, balance: effectiveUsdc, official: true },
    { kind: "SOL", symbol: "SOL", decimals: 9, balance: sol, official: true },
    ...extraTokens.map((tok): SelectedToken => ({
      kind: "SPL",
      mint: tok.mint,
      symbol: tok.symbol,
      name: tok.name,
      decimals: tok.decimals,
      program: tok.program,
      balance: tok.balance,
      raw: tok.raw,
      official: tok.official,
    })),
  ];

  const activeKey = tokenKeyOf(selected);

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between">
        <span className="text-sm text-[var(--color-ink-500)]">{t("보낼 토큰", "Token")}</span>
        {loading && (
          <span className="inline-flex items-center gap-1 text-sm text-[var(--color-ink-500)]">
            <Loader2 size={11} className="animate-spin" aria-hidden />
            {t("보유 토큰 조회 중…", "Loading tokens…")}
          </span>
        )}
      </div>

      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        aria-haspopup="listbox"
        className={cn(
          "w-full flex items-center justify-between gap-2.5 rounded-[var(--radius-card)] px-3.5 py-2.5 text-left transition-colors",
          "bg-[var(--color-ivory-200)] hover:bg-[var(--color-ivory-300)]/70",
          "dark:bg-[var(--color-night-700)] dark:hover:bg-[var(--color-night-600)]",
        )}
      >
        <span className="min-w-0 flex items-center gap-2.5">
          <TokenIcon symbol={selected.symbol} official={selected.official} />
          <span className="min-w-0">
            <span className="block text-md font-semibold leading-tight truncate text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
              {selected.symbol}
              {selected.kind === "SPL" && !selected.official && (
                <span className="ml-1.5 font-mono text-sm font-normal text-[var(--color-ink-500)]">
                  {shortenAddress(selected.mint)}
                </span>
              )}
            </span>
            <span className="block num text-sm text-[var(--color-ink-500)]">
              {t("보유", "Balance")} {selected.balance != null ? fmtExact(selected.balance) : "—"}
            </span>
          </span>
        </span>
        <ChevronDown
          size={15}
          aria-hidden
          className={cn("shrink-0 text-[var(--color-ink-500)] transition-transform duration-[var(--duration-fast)]", open && "rotate-180")}
        />
      </button>

      {open && (
        <ul
          role="listbox"
          aria-label={t("보낼 토큰 선택", "Choose token to send")}
          className={cn(
            "max-h-52 overflow-y-auto rounded-[var(--radius-card)] p-1 flex flex-col gap-0.5",
            "bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-800)]",
            "border border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)]",
          )}
        >
          {items.map((item) => {
            const key = tokenKeyOf(item);
            const active = key === activeKey;
            const is2022 = item.kind === "SPL" && item.program === TOKEN_2022_PROGRAM;
            return (
              <li key={key} role="option" aria-selected={active}>
                <button
                  type="button"
                  onClick={() => {
                    if (!active) onSelect(item);
                    setOpen(false);
                  }}
                  className={cn(
                    "w-full flex items-center justify-between gap-2.5 rounded-[10px] px-2.5 py-2 text-left transition-colors",
                    active
                      ? "bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]"
                      : "hover:bg-[var(--color-ivory-200)]/60 dark:hover:bg-[var(--color-night-700)]/60",
                  )}
                >
                  <span className="min-w-0 flex items-center gap-2">
                    <TokenIcon symbol={item.symbol} official={item.official} />
                    <span className="min-w-0">
                      <span className="flex items-center gap-1.5 text-md font-semibold text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
                        <span className="truncate">{item.symbol}</span>
                        {is2022 && <span className="text-sm font-normal text-[var(--color-ink-500)]">2022</span>}
                      </span>
                      {item.kind === "SPL" && !item.official && (
                        <span className="block font-mono text-sm text-[var(--color-ink-500)]">
                          {shortenAddress(item.mint)}
                        </span>
                      )}
                    </span>
                  </span>
                  <span className="shrink-0 flex items-center gap-2">
                    <span className="num text-sm text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
                      {item.balance != null ? fmtExact(item.balance) : "—"}
                    </span>
                    {active && <Check size={14} className="text-[var(--color-ok)]" aria-hidden />}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}

      {loadError && (
        <p className="text-sm text-[var(--color-ink-500)]">
          {t("추가 보유 토큰을 불러오지 못했습니다 (USDC·SOL은 바로 보낼 수 있습니다).", "Couldn't load extra SPL tokens (USDC and SOL are still available).")}
        </p>
      )}
    </div>
  );
}
