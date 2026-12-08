// 보내기 시트 — USDC · SOL 및 지갑이 보유한 모든 SPL / Token-2022 토큰.
//
// x402 결제와 다른 길이다 — AI는 여기 닿지 못하고, 언제나 사람이 비밀번호로 보낸다(백엔드 `send/mod.rs`).
// 순서: 토큰 선택 → 받는 주소 · 금액 → 확인(민트·수수료·계좌 생성 비용 재확인) + 비밀번호 → 결과.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { fmtExact } from "@/lib/format";
import { holdLangReload, t } from "@/lib/i18n";
import { useClearOnHidden } from "@/lib/privacy";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { SimilarAddressAlert, useSimilarAddress } from "@/components/SimilarAddressAlert";
import { cardBase, CloseButton, inputBase, modalOverlay, primaryBtn } from "@/components/ui";
import {
  ADDR,
  fromUnits,
  makeSendIntentId,
  RecentSendsList,
  SendConfirmStep,
  SendDoneStep,
  SendFeeNote,
  type Quote,
  type QuoteState,
  type Rules,
  type Send,
  type SendableToken,
} from "./send/sendParts";
import { evaluateSendForm, resolveSelectedToken, tokenKeyOf, TokenPicker } from "./send/TokenPicker";

export function SendSheet({
  from,
  sol,
  usdc,
  suspended = false,
  onBusyChange,
  onClose,
  onSent,
}: {
  /** 보내는 계정 주소 — 백엔드가 서명할 계정과 대조한다. */
  from: string;
  sol: string | undefined;
  usdc: string | undefined;
  /** 위에 더 높은 모달(결제 승인 등)이 떠 있을 때 Esc·포커스를 멈춘다. */
  suspended?: boolean;
  onBusyChange?: (busy: boolean) => void;
  onClose: () => void;
  onSent: () => void;
}) {
  const chain = useChain();
  const dialogRef = useRef<HTMLElement>(null);
  const busyRef = useRef(false);
  const [selectedKey, setSelectedKey] = useState<string>("USDC");
  const [splTokens, setSplTokens] = useState<SendableToken[]>([]);
  const [splLoading, setSplLoading] = useState(true);
  const [splError, setSplError] = useState<string | null>(null);
  const [step, setStep] = useState<"form" | "confirm" | "done">("form");
  const [to, setTo] = useState("");
  const [amount, setAmount] = useState("");
  const [pw, setPw] = useState("");
  useClearOnHidden(() => setPw(""));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<{ signature: string; status: string; chainId: number; symbol: string } | null>(null);
  const [rules, setRules] = useState<Rules>({ fee_lamports: 5000, usdc_fee_lamports: 5000, priority: "off", rent_exempt_min: 890880, ata_rent: 2039280 });
  const [rulesReady, setRulesReady] = useState(false);
  const [recent, setRecent] = useState<{ chainId: number; items: Send[] }>({ chainId: chain.id, items: [] });
  const [quote, setQuote] = useState<QuoteState>(null);
  const [seen, setSeen] = useState<{
    chain: number; from: string; intentId: string; allowCreateAta: boolean;
    maxSolNeed?: number; isSol: boolean; symbol: string; mint?: string; decimals: number;
  } | null>(null);
  const [resetNote, setResetNote] = useState<string | null>(null);
  const recentSeq = useRef(0);
  const splSeq = useRef(0);
  const selectedKeyRef = useRef(selectedKey);
  selectedKeyRef.current = selectedKey;
  const activeScopeRef = useRef({ chainId: chain.id, from });
  activeScopeRef.current = { chainId: chain.id, from };

  useFocusTrap(dialogRef, !suspended);
  useEffect(() => (busy ? holdLangReload() : undefined), [busy]);
  useEffect(() => {
    onBusyChange?.(busy);
    return () => onBusyChange?.(false);
  }, [busy, onBusyChange]);

  const loadRecent = (targetChainId: number) => {
    const seq = ++recentSeq.current;
    return invoke<Send[]>("get_sends")
      .then((l) => {
        if (recentSeq.current === seq) setRecent({ chainId: targetChainId, items: l.slice(0, 5) });
      })
      .catch(() => {});
  };

  const loadSplTokens = (targetChainId: number, owner: string) => {
    const seq = ++splSeq.current;
    setSplLoading(true);
    setSplError(null);
    return invoke<SendableToken[]>("get_sendable_tokens", { owner })
      .then((list) => {
        if (splSeq.current === seq && activeScopeRef.current.chainId === targetChainId && activeScopeRef.current.from === owner) {
          setSplTokens(list);
          setSplError(null);
        }
      })
      .catch((e) => {
        if (splSeq.current === seq) {
          setSplTokens([]);
          setSplError(String(e));
        }
      })
      .finally(() => {
        if (splSeq.current === seq) setSplLoading(false);
      });
  };

  useEffect(() => {
    let live = true;
    const cid = chain.id;
    recentSeq.current += 1;
    setRecent({ chainId: cid, items: [] });
    setSplTokens([]);
    setQuote(null);
    if (selectedKeyRef.current !== "SOL" && selectedKeyRef.current !== "USDC") {
      setSelectedKey("USDC");
      setAmount("");
    }
    setRulesReady(false);
    invoke<Rules>("send_rules")
      .then((r) => live && setRules(r))
      .catch(() => {})
      .finally(() => live && setRulesReady(true));
    void loadRecent(cid);
    void loadSplTokens(cid, from);
    invoke<boolean>("check_sends")
      .then((changed) => {
        if (live && changed) void loadRecent(cid);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [chain.id, from]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (suspended || e.key !== "Escape" || busyRef.current) return;
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [suspended, onClose]);

  const selected = resolveSelectedToken(selectedKey, sol, usdc, splTokens);
  const tokenKey = tokenKeyOf(selected);
  const selectedMint = selected.kind === "SPL" ? selected.mint : undefined;

  const addr = to.trim();
  const addrOk = ADDR.test(addr);
  const similar = useSimilarAddress(addr, chain.id);
  useEffect(() => {
    if (selected.kind === "SOL" || !addrOk) return;
    let live = true;
    const c = chain.id;
    const tk = tokenKey;
    const id = setTimeout(() => {
      invoke<Quote>("token_send_quote", { to: addr, mint: selectedMint ?? null, from })
        .then((q) => live && setQuote({ to: addr, chain: c, tokenKey: tk, q }))
        .catch((e) => live && setQuote({ to: addr, chain: c, tokenKey: tk, err: String(e) }));
    }, 300);
    return () => {
      live = false;
      clearTimeout(id);
    };
  }, [selected.kind, addr, addrOk, chain.id, tokenKey, selectedMint, from]);

  useEffect(() => {
    if (step !== "confirm" || busy || !seen) return;
    if (seen.chain !== chain.id || seen.from !== from) {
      setStep("form");
      setSeen(null);
      setPw("");
      setError(null);
      setResetNote(t("네트워크나 계정이 바뀌어 처음으로 돌아왔습니다.", "The network or account changed, so this started over."));
    }
  }, [step, busy, seen, chain.id, from]);

  const q = quote && quote.to === addr && quote.chain === chain.id && quote.tokenKey === tokenKey ? quote : null;
  const { isSol, dec, units, fee, amountErr, solErr, quoteErr, max } = evaluateSendForm({
    selected,
    sol,
    usdc,
    amount,
    rules,
    rulesReady,
    q,
  });
  const ready =
    rulesReady &&
    addrOk &&
    !similar.checking &&
    (similar.matches.length === 0 || similar.confirmed) &&
    units != null &&
    units > 0n &&
    !amountErr &&
    (isSol || (q != null && "q" in q && !solErr));

  async function send() {
    if (!pw || busyRef.current) return;
    const pass = pw;
    const targetChainId = seen?.chain ?? chain.id;
    const sym = seen?.symbol ?? selected.symbol;
    const mint = seen?.mint ?? selectedMint;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    setPw("");
    try {
      const r = await invoke<{ signature: string; status: string }>("send_funds", {
        password: pass,
        token: sym,
        to: addr,
        amount: amount.trim(),
        expectedChainId: targetChainId,
        expectedFrom: seen?.from ?? from,
        intentId: seen?.intentId,
        allowCreateAta: seen?.allowCreateAta ?? false,
        maxSolNeed: seen?.maxSolNeed,
        mint: mint ?? null,
      });
      setResult({ ...r, chainId: targetChainId, symbol: sym });
      setStep("done");
      setSeen(null);
      onSent();
      if (activeScopeRef.current.chainId === targetChainId && activeScopeRef.current.from === (seen?.from ?? from)) {
        void loadRecent(targetChainId);
        void loadSplTokens(targetChainId, activeScopeRef.current.from);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  const label = "text-sm text-[var(--color-ink-500)]";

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
        aria-label={t("보내기", "Send")}
      >
        {!busy && <CloseButton onClose={onClose} />}
        <h2 className="text-lg font-semibold">{t("보내기", "Send")}</h2>
        <p className={cn("mt-1 num", label)}>
          {t("보유", "Balance")} {selected.balance != null ? fmtExact(selected.balance) : "—"} {selected.symbol} · {chain.name}
        </p>

        {step === "form" && (
          <div className="mt-5 flex flex-col gap-4">
            <TokenPicker
              selected={selected}
              sol={sol}
              usdc={usdc}
              splTokens={splTokens}
              loading={splLoading}
              loadError={splError}
              onSelect={(next) => {
                const nextKey = tokenKeyOf(next);
                if (nextKey === selectedKey) return;
                setSelectedKey(nextKey);
                setAmount("");
                setQuote(null);
              }}
            />
            <label className="flex flex-col gap-1.5">
              <span className={label}>{t("받는 주소", "Recipient")}</span>
              <input
                value={to}
                onChange={(e) => setTo(e.target.value)}
                placeholder={t("솔라나 지갑 주소", "Solana wallet address")}
                spellCheck={false}
                autoFocus
                className={cn(inputBase, "font-mono text-sm")}
              />
            </label>
            <label className="flex flex-col gap-1.5">
              <span className="flex justify-between">
                <span className={label}>{t(`금액 (${selected.symbol})`, `Amount (${selected.symbol})`)}</span>
                {max != null && (
                  <button type="button" onClick={() => setAmount(fromUnits(max, dec))} className="text-sm text-[var(--color-ok)]">
                    {t("전체", "Max")}
                  </button>
                )}
              </span>
              <input
                value={amount}
                onChange={(e) => setAmount(e.target.value)}
                inputMode="decimal"
                placeholder="0.0"
                className={cn(inputBase, "num text-md")}
              />
            </label>
            <SendFeeNote token={selected.symbol} isSol={isSol} fee={fee} q={q} rulesReady={rulesReady} />
            {addr !== "" && !addrOk && <p className="text-sm text-[var(--color-danger)]">{t("솔라나 주소 모양이 아닙니다", "That doesn't look like a Solana address")}</p>}
            {(similar.matches.length > 0 || similar.unreadable) && (
              <SimilarAddressAlert input={addr} matches={similar.matches} unreadable={similar.unreadable} showUnreadable inputLabel={t("받는 주소", "Recipient")} confirmed={similar.confirmed} onConfirmedChange={similar.setConfirmed} />
            )}
            {isSol && units != null && units > 0n && units < BigInt(rules.rent_exempt_min) && (
              <p className="text-sm text-[var(--color-danger)]">
                {t(
                  `처음 보내는 주소엔 ${fromUnits(BigInt(rules.rent_exempt_min), 9)} SOL 이상 보내야 합니다.`,
                  `A brand-new address needs at least ${fromUnits(BigInt(rules.rent_exempt_min), 9)} SOL.`,
                )}
              </p>
            )}
            {quoteErr && <p className="text-sm text-[var(--color-danger)] break-all">{quoteErr}</p>}
            {amountErr && <p className="text-sm text-[var(--color-danger)]">{amountErr}</p>}
            {solErr && <p className="text-sm text-[var(--color-danger)]">{solErr}</p>}
            {resetNote && <p className="text-sm text-[var(--color-ink-500)]">{resetNote}</p>}
            <button
              type="button"
              disabled={!ready}
              onClick={() => {
                const intentId = makeSendIntentId();
                const allowCreateAta = !isSol && q != null && "q" in q && !q.q.ata_exists;
                const maxSolNeed = isSol ? rules.fee_lamports : q != null && "q" in q ? q.q.sol_need : undefined;
                setSeen({
                  chain: chain.id, from, intentId, allowCreateAta, maxSolNeed,
                  isSol, symbol: selected.symbol, mint: selectedMint, decimals: dec,
                });
                setResetNote(null);
                setStep("confirm");
              }}
              className={cn(primaryBtn, "mt-1")}
            >
              {t("다음", "Next")}
            </button>
          </div>
        )}

        {step === "confirm" && units != null && (
          <SendConfirmStep
            units={units}
            dec={seen?.decimals ?? dec}
            token={seen?.symbol ?? selected.symbol}
            isSol={seen?.isSol ?? isSol}
            mint={seen?.mint}
            chainId={seen?.chain ?? chain.id}
            fromAccount={seen?.from ?? from}
            addr={addr}
            allowCreateAta={seen?.allowCreateAta ?? false}
            maxSolNeed={seen?.maxSolNeed}
            similarMatches={similar.matches}
            fee={fee}
            priority={rules.priority !== "off"}
            q={q}
            testnet={chain.testnet}
            pw={pw}
            onPwChange={setPw}
            error={error}
            busy={busy}
            onBack={() => {
              setPw("");
              setError(null);
              setStep("form");
            }}
            onSend={send}
            labelClass={label}
          />
        )}

        {step === "done" && result && <SendDoneStep result={result} token={result.symbol} />}

        {recent.items.length > 0 && step !== "confirm" && <RecentSendsList recent={recent} labelClass={label} />}
      </motion.section>
    </motion.div>
  );
}
