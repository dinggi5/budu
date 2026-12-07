// 보내기 시트 — USDC 또는 SOL.
//
// x402 결제와 다른 길이다 — AI는 여기 닿지 못하고, 언제나 사람이 비밀번호로 보낸다(백엔드 `send.rs`).
// 순서: 토큰 · 받는 주소 · 금액 → 확인(수수료까지 다시 보여 줌) + 비밀번호 → 결과.
// 결제 한도는 «AI가 쓰는 돈» 의 장치라 사람 송금엔 걸리지 않는다 — 시트가 그 사실을 말한다.
// USDC 도 수수료(와 받는 쪽 USDC 계좌가 없으면 그 계좌 렌트)는 SOL 로 낸다 — 모자라면 «다음» 전에 막는다.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { fmtExact } from "@/lib/format";
import { holdLangReload, t } from "@/lib/i18n";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { cardBase, CloseButton, inputBase, modalOverlay, primaryBtn } from "@/components/ui";
import {
  ADDR,
  DEC,
  fromUnits,
  RecentSendsList,
  SendConfirmStep,
  SendDoneStep,
  toUnits,
  type Quote,
  type QuoteState,
  type Rules,
  type Send,
  type Token,
} from "./send/sendParts";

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
  const [token, setToken] = useState<Token>("USDC");
  const [step, setStep] = useState<"form" | "confirm" | "done">("form");
  const [to, setTo] = useState("");
  const [amount, setAmount] = useState("");
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<{ signature: string; status: string; chainId: number } | null>(null);
  const [rules, setRules] = useState<Rules>({ fee_lamports: 5000, usdc_fee_lamports: 5000, priority: "off", rent_exempt_min: 890880, ata_rent: 2039280 });
  // 수수료 규칙을 받기 전엔 «다음»·«전체» 를 막는다 — 위 기본값엔 우선순위 수수료가 없어 실제보다 적게 보일 수 있다.
  const [rulesReady, setRulesReady] = useState(false);
  const [recent, setRecent] = useState<{ chainId: number; items: Send[] }>({ chainId: chain.id, items: [] });
  // USDC: 받는 주소를 적으면 그쪽 USDC 계좌가 있는지 묻는다(없으면 렌트가 든다).
  const [quote, setQuote] = useState<QuoteState>(null);
  // 확인 단계에 들어갈 때 본 네트워크·계정·송금 의도·계좌 생성 동의·견적 수수료 상한 — 보낼 때 이 값을 넘겨 백엔드가 대조한다.
  const [seen, setSeen] = useState<{
    chain: number;
    from: string;
    intentId: string;
    allowCreateAta: boolean;
    maxSolNeed?: number;
  } | null>(null);
  const [resetNote, setResetNote] = useState<string | null>(null);
  const recentSeq = useRef(0);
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
  useEffect(() => {
    let live = true;
    const cid = chain.id;
    recentSeq.current += 1;
    setRecent({ chainId: cid, items: [] });
    setRulesReady(false);
    invoke<Rules>("send_rules")
      .then((r) => live && setRules(r))
      .catch(() => {})
      .finally(() => live && setRulesReady(true));
    void loadRecent(cid);
    // «확인 중» 으로 남은 것의 결말을 체인에 묻는다.
    invoke<boolean>("check_sends")
      .then((changed) => {
        if (live && changed) void loadRecent(cid);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [chain.id, from]);

  // Esc = 닫기(보내는 중이거나 더 높은 모달이 떠 있을 땐 닫지 않는다).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (suspended || e.key !== "Escape" || busyRef.current) return;
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [suspended, onClose]);

  const addr = to.trim();
  const addrOk = ADDR.test(addr);
  useEffect(() => {
    if (token !== "USDC" || !addrOk) return;
    let live = true;
    const c = chain.id;
    const id = setTimeout(() => {
      invoke<Quote>("usdc_send_quote", { to: addr })
        .then((q) => live && setQuote({ to: addr, chain: c, q }))
        .catch((e) => live && setQuote({ to: addr, chain: c, err: String(e) }));
    }, 300);
    return () => {
      live = false;
      clearTimeout(id);
    };
  }, [token, addr, addrOk, chain.id]);
  // 확인 화면을 띄운 채 네트워크나 계정이 바뀌면 처음 단계로 — 확인한 화면과 다른 곳에서 돈이 나가지 않게.
  // 보내는 중(busy)엔 건드리지 않는다: 백엔드가 대조해 거절하고, 그 결과를 이 화면에서 보여 준다.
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

  const dec = DEC[token];
  const solHave = sol != null ? toUnits(sol, 9) : null;
  const usdcHave = usdc != null ? toUnits(usdc, 6) : null;
  const units = toUnits(amount, dec);
  const q = quote && quote.to === addr && quote.chain === chain.id ? quote : null;
  // 수수료(기본 + 우선순위) — USDC 는 받는 쪽 계좌를 만드는지에 따라 달라 견적 값을 쓴다(견적 전엔 계좌가 있는 경우의 값).
  const fee = BigInt(token === "SOL" ? rules.fee_lamports : q && "q" in q ? q.q.fee_lamports : rules.usdc_fee_lamports);

  // 금액·SOL 판정(사람 눈에 먼저 — 최종 판정은 백엔드가 다시 한다).
  let amountErr: string | null = null;
  let solErr: string | null = null;
  let max: bigint | null = null;
  if (token === "SOL") {
    max = rulesReady && solHave != null && solHave > fee ? solHave - fee : null;
    if (amount.trim() !== "") {
      if (units == null || units === 0n) amountErr = t("금액을 숫자로 적어 주십시오", "Enter an amount");
      else if (solHave != null && units + fee > solHave) amountErr = t("수수료까지 SOL 이 모자랍니다", "Not enough SOL including the fee");
    }
  } else {
    max = usdcHave != null && usdcHave > 0n ? usdcHave : null;
    if (amount.trim() !== "") {
      if (units == null || units === 0n) amountErr = t("금액을 숫자로 적어 주십시오", "Enter an amount");
      else if (usdcHave != null && units > usdcHave) amountErr = t("USDC 가 모자랍니다", "Not enough USDC");
    }
    if (q && "q" in q && solHave != null) {
      const need = BigInt(q.q.sol_need);
      const rest = solHave - need;
      if (rest < 0n || (rest > 0n && rest < BigInt(q.q.rent_exempt_min))) {
        const min = rest < 0n ? need : need + BigInt(q.q.rent_exempt_min);
        solErr = t(
          `USDC 를 보내려면 SOL 이 ${fromUnits(min, 9)} 필요합니다 — 받기로 SOL 을 채우십시오`,
          `Sending USDC needs ${fromUnits(min, 9)} SOL — top up SOL with Receive`,
        );
      }
    }
  }
  const quoteErr = token === "USDC" && q && "err" in q ? q.err : null;
  const ready =
    rulesReady &&
    addrOk &&
    units != null &&
    units > 0n &&
    !amountErr &&
    (token === "SOL" || (q != null && "q" in q && !solErr));

  async function send() {
    if (!pw || busyRef.current) return;
    const pass = pw;
    const targetChainId = seen?.chain ?? chain.id;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    setPw("");
    try {
      const r = await invoke<{ signature: string; status: string }>("send_funds", {
        password: pass,
        token,
        to: addr,
        amount: amount.trim(),
        expectedChainId: targetChainId,
        expectedFrom: seen?.from ?? from,
        intentId: seen?.intentId,
        allowCreateAta: seen?.allowCreateAta ?? false,
        maxSolNeed: seen?.maxSolNeed,
      });
      setResult({ ...r, chainId: targetChainId });
      setStep("done");
      setSeen(null);
      onSent();
      if (activeScopeRef.current.chainId === targetChainId && activeScopeRef.current.from === (seen?.from ?? from)) {
        void loadRecent(targetChainId);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  const label = "text-sm text-[var(--color-ink-500)]";
  const have = token === "SOL" ? sol : usdc;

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
          {t("보유", "Balance")} {have != null ? fmtExact(have) : "—"} {token} · {chain.name}
        </p>

        {step === "form" && (
          <div className="mt-6 flex flex-col gap-4">
            <div role="radiogroup" aria-label={t("토큰", "Token")} className="grid grid-cols-2 gap-1 rounded-full p-1 bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]">
              {(["USDC", "SOL"] as Token[]).map((k) => (
                <button
                  key={k}
                  type="button"
                  role="radio"
                  aria-checked={token === k}
                  onClick={() => {
                    setToken(k);
                    setAmount("");
                  }}
                  className={cn(
                    "h-8 rounded-full text-md transition-colors",
                    token === k
                      ? "bg-white font-semibold text-[var(--color-ink-900)] shadow-[var(--shadow-soft)] dark:bg-[var(--color-night-600)] dark:text-white"
                      : "text-[var(--color-ink-500)]",
                  )}
                >
                  {k}
                </button>
              ))}
            </div>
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
                <span className={label}>{t(`금액 (${token})`, `Amount (${token})`)}</span>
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
            <p className={cn("text-sm leading-relaxed text-[var(--color-ink-500)]", !rulesReady && "invisible")}>
              {token === "SOL"
                ? t(`수수료 ${fromUnits(fee, 9)} SOL이 발생합니다.`, `A ${fromUnits(fee, 9)} SOL network fee applies.`)
                : q && "q" in q && !q.q.ata_exists
                  ? t(
                      `받는 쪽에 아직 USDC 계좌가 없어 만들어 줍니다 — 수수료 ${fromUnits(fee, 9)} SOL 에 계좌 값 ${fromUnits(BigInt(q.q.sol_need) - fee, 9)} SOL 이 더 듭니다.`,
                      `The recipient has no USDC account yet, so this opens one — ${fromUnits(BigInt(q.q.sol_need) - fee, 9)} SOL on top of the ${fromUnits(fee, 9)} SOL fee.`,
                    )
                  : t(
                      `수수료 ${fromUnits(fee, 9)} SOL이 발생합니다.`,
                      `A ${fromUnits(fee, 9)} SOL network fee applies.`,
                    )}
            </p>
            {addr !== "" && !addrOk && <p className="text-sm text-[var(--color-danger)]">{t("솔라나 주소 모양이 아닙니다", "That doesn't look like a Solana address")}</p>}
            {/* 받는 주소가 처음인지는 보내 봐야 안다(백엔드가 최종 판정) — 그 한도 밑으로 적었을 때만 미리 경고. */}
            {token === "SOL" && units != null && units > 0n && units < BigInt(rules.rent_exempt_min) && (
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
                const intentId =
                  typeof crypto !== "undefined" && "randomUUID" in crypto
                    ? crypto.randomUUID()
                    : `send-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
                const allowCreateAta = token === "USDC" && q != null && "q" in q && !q.q.ata_exists;
                // 시트에 보인 SOL 비용의 상한 — 백엔드가 서명 전에 실제 비용(우선순위 수수료 포함)과 대조한다.
                const maxSolNeed = token === "SOL" ? rules.fee_lamports : q != null && "q" in q ? q.q.sol_need : undefined;
                setSeen({ chain: chain.id, from, intentId, allowCreateAta, maxSolNeed });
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
            dec={dec}
            token={token}
            fromAccount={seen?.from ?? from}
            addr={addr}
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

        {step === "done" && result && <SendDoneStep result={result} token={token} />}

        {recent.items.length > 0 && step !== "confirm" && <RecentSendsList recent={recent} labelClass={label} />}
      </motion.section>
    </motion.div>
  );
}
