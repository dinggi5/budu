// 결제 승인 시트 (AI 에이전트 → 사람 승인) — 큰 창의 모든 하위 화면 위에 뜬다(승인은 큰 창만).

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { AlertTriangle, ChevronDown, FileSignature, Loader2, Lock, ShieldAlert } from "lucide-react";
import { cn } from "@/lib/cn";
import { CHAINS, chainFromId } from "@/lib/chain";
import { accountName, fmtAmount, fmtCountdown, fmtExact, secsLeft, shortenAddress } from "@/lib/format";
import { Addr } from "@/components/win";
import type { Account, Balances, JobView, LimitRoom, PaymentRequest, RequestAgentView } from "@/lib/types";
import type { BalanceScope } from "@/lib/useBalances";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { inputBase, modalCard, modalOverlay, primaryBtn, secondaryBtn, PwInput } from "@/components/ui";
import { holdLangReload, t } from "@/lib/i18n";
import { money } from "@/lib/ledger";
import { useJobNames } from "@/lib/jobNames";

/// 십진 문자열을 토큰 decimals 기준 base unit(BigInt)으로. Rust `parse_amount` 와 같은 규칙(선택적 `+`, `.5` 허용, 자릿수 초과 거부).
function toBaseUnits(decimal: string, decimals: number): bigint | null {
  const trimmed = decimal.trim();
  const body = trimmed.startsWith("+") ? trimmed.slice(1) : trimmed;
  const m = /^(\d*)(?:\.(\d*))?$/.exec(body);
  if (!m || (m[1] === "" && !m[2])) return null;
  const whole = m[1] || "0";
  const frac = (m[2] ?? "").replace(/0+$/, "");
  if (frac.length > decimals) return null;
  const fracPadded = (frac + "0".repeat(decimals)).slice(0, decimals);
  try {
    return BigInt(whole + fracPadded);
  } catch {
    return null;
  }
}

export function PaymentApprovalModal({
  request,
  locked,
  activeChainId,
  balances,
  balanceScope,
  accounts,
  onResolved,
}: {
  request: PaymentRequest;
  locked: boolean;
  /** 앱이 읽어 둔 현재 활성 체인 ID(아직 못 읽었으면 null). */
  activeChainId: number | null;
  balances: Balances | null;
  /** 잔액이 어느 체인·주소에서 언제 읽혔는지(실패로 오래된 값이면 사전 차단에 쓰지 않는다). */
  balanceScope: BalanceScope | null;
  accounts: Account[];
  onResolved: () => void;
}) {
  const dialogRef = useRef<HTMLElement>(null);
  useFocusTrap(dialogRef, true);
  useEffect(() => holdLangReload(), []);

  // 요청에 각인된 체인을 우선 표시한다 — 설정 로드 전·실패 상태에서 메인넷 요청을 데브넷으로 보이지 않게.
  const reqChainId = request.chain_id && request.chain_id > 0 ? request.chain_id : null;
  const reqChainKnown = reqChainId != null ? CHAINS.find((c) => c.id === reqChainId) ?? null : null;
  const chainUnknown = reqChainId != null && !reqChainKnown;
  const chainLoading = activeChainId === null;
  const chainMismatch = reqChainId != null && activeChainId !== null && reqChainId !== activeChainId;
  const displayChain = reqChainKnown ?? (activeChainId !== null ? chainFromId(activeChainId) : null);
  // 어느 계정에서 나가는 결제인지. 요청이 각인한 주소가 지갑 계정 중 하나면 그 이름,
  // 아니면(다른 지갑·손상) 주소만 — 백엔드가 승인 시 거부하니 여기선 사실만 보여준다.
  // base58 은 대소문자를 가린다 — 백엔드와 같은 정확 일치.
  const fromAccount = request.from
    ? accounts.find((a) => a.address.trim() === request.from!.trim()) ?? null
    : null;
  const multiAccount = accounts.length > 1;
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [remaining, setRemaining] = useState(() => secsLeft(request.created));
  // 받는 주소가 이전에 비번으로 승인된 적 있는지 (null = 조회 중).
  const [trusted, setTrusted] = useState<boolean | null>(null);
  // 사실 표의 «상세 보기» — 기본 접힘. 경고가 걸린 줄은 접는 쪽에 들어가지 않는다(아래 표).
  const [detailsOpen, setDetailsOpen] = useState(false);

  // 카운트다운(보통 5분, seed 결제는 마감까지). 0이 되면 MCP가 요청을 거둬가고 폴링이 팝업을 닫는다.
  useEffect(() => {
    const h = setInterval(() => setRemaining(secsLeft(request.created)), 1000);
    return () => clearInterval(h);
  }, [request.created]);

  // 설정 보호 — 앱 밖에서 설정이 바뀌어 자율 결제가 멈춘 상태면 이 창이 왜 떴는지 한 줄로 알린다.
  const [sealHeld, setSealHeld] = useState(false);
  useEffect(() => {
    invoke<{ state: string }>("seal_check")
      .then((c) => setSealHeld(c.state !== "ok"))
      .catch(() => {});
  }, []);

  useEffect(() => {
    // 요청의 체인으로 묻는다 — 자율 결제 판정과 같은 목록(창이 떠 있는 동안 네트워크를 바꿔도).
    invoke<boolean>("is_trusted_addr", { to: request.to, chainId: request.chain_id || null })
      .then(setTrusted)
      .catch(() => setTrusted(null));
  }, [request.to, request.chain_id]);

  // 한도 상황 — «건당 한도 · 오늘 남은 한도 → 결제 뒤». 한도를 넘는 요청은 백엔드가 창 전에 돌려보내므로
  // 여기서 오류가 나는 건 창이 뜬 뒤 다른 결제로 한도가 줄었거나 장부를 못 읽은 경우뿐이다(서명 단계가 어차피 막는다).
  const [room, setRoom] = useState<LimitRoom | null>(null);
  const [roomError, setRoomError] = useState<string | null>(null);
  // 승인 처리 중엔 다시 읽지 않는다 — 방금 예약한 금액이 장부에 들어가 한 번 더 더해져 «한도 초과» 가 잠깐 뜬다.
  const busyRef = useRef(false);
  // 창이 떠 있는 동안 한도를 바꾸거나 다른 결제가 나가면 숫자가 바뀐다 — 5초마다 다시 읽는다.
  useEffect(() => {
    const load = () =>
      busyRef.current ||
      invoke<LimitRoom>("limit_room", { amount: request.amount })
        .then((r) => {
          setRoom(r);
          setRoomError(null);
        })
        .catch((e) => {
          setRoom(null);
          setRoomError(String(e));
        });
    load();
    const h = setInterval(load, 5000);
    return () => clearInterval(h);
  }, [request.amount]);

  // 누가 요청했나 — 에이전트 키 서명으로 가른다(AI 이름은 키가 증명한 것만 보인다).
  const [who, setWho] = useState<RequestAgentView | null>(null);
  useEffect(() => {
    invoke<RequestAgentView | null>("get_request_agent", { id: request.id })
      .then(setWho)
      .catch(() => setWho(null));
  }, [request.id]);
  const agentName = (id: string) => (id === "claude-code" ? "Claude Code" : id === "codex" ? "Codex" : id === "antigravity" ? "Antigravity" : id);

  // 같은 곳으로 같은 금액이 방금(10분 안) 나갔는가 — 자율 결제가 이 창으로 넘어온 흔한 이유이고,
  // AI가 응답을 놓치고 다시 요청한 중복 결제를 사람이 알아보는 유일한 자리다. 몇 초 전인지, 없으면 null.
  const [repeatSecs, setRepeatSecs] = useState<number | null>(null);
  useEffect(() => {
    invoke<number | null>("recent_same_payment_secs", {
      token: request.token,
      to: request.to,
      amount: request.amount,
    })
      .then(setRepeatSecs)
      .catch(() => setRepeatSecs(null));
  }, [request.token, request.to, request.amount]);

  // x402 = 서명만. 온체인 제출·가스는 페이실리테이터 몫 → 우리 잔액에서 가스가 안 나간다.
  // 부두가 받는 결제는 이것뿐이고(백엔드가 다른 kind 를 거절한다), 화면도 그 갈래만 그린다.
  // 🔴 백엔드 KIND_X402 와 같은 값. 옛 값과 비교하면 URL 줄·문구가 통째로 사라진다.
  const isX402Sign = request.kind === "x402-svm";
  const isX402 = isX402Sign;
  // 부두가 받는 결제는 x402 USDC 뿐이다(백엔드도 다른 토큰을 거절한다). 여기서 걸러야 "승인할 수 없는 요청"으로 정직하게 뜬다.
  const tokenOk = request.token === "USDC";

  // 사전 잔액 검사 — 잔액이 최신이고 이 요청의 체인·계정과 일치할 때만 사전 차단한다.
  // 오래된 0 잔액이나 다른 체인·계정의 잔액으로 정상 결제를 막지 않는다(백엔드가 최종 방어).
  const targetChainId = displayChain?.id ?? null;
  const balanceFreshForRequest =
    balances != null &&
    balanceScope != null &&
    !balanceScope.stale &&
    targetChainId !== null &&
    balanceScope.chainId === targetChainId &&
    (!request.from || balanceScope.address === request.from.trim());
  const haveStr = balanceFreshForRequest ? balances?.usdc : undefined;
  const decimals = 6; // 솔라나 USDC 민트는 데브넷·메인넷 모두 6
  const needUnits = toBaseUnits(request.amount, decimals);
  const haveUnits = haveStr != null ? toBaseUnits(haveStr, decimals) : null;
  const insufficient = needUnits != null && haveUnits != null && needUnits > haveUnits;
  // 수수료 지불자·온체인 메모 — 서명할 트랜잭션에 그대로 들어가는 값이라 사람이 볼 수 있어야 한다.
  const feePayer = request.svm?.fee_payer ?? "";
  // 판매자가 쓴 문자열. 보이지 않는 문자가 섞였으면 지우고 그리지 않는다 — 그러면 사람이 본 것과 tx 에 새겨질 바이트가
  // 달라진다. MCP 가 이미 거절하지만, 여기 왔다면 경고하고 승인을 막는다.
  const chainMemo = request.svm?.memo ?? "";
  const memoHidden = /[\p{C}]/u.test(chainMemo);
  // AI가 적은 사유 — 화면 표시용(트랜잭션엔 안 들어간다). 방향·서식 문자로 금액·받는 곳을 꾸며 보이지 않게 빼고 그린다.
  const reason = (request.memo ?? "").replace(/[\p{C}]/gu, "").trim();
  // 작업 예산 — 작업 이름표가 있는 결제만 «이 작업 전체를 N USDC 까지» 를 고를 수 있다. 예산은 사람만 연다.
  const job = (request.job ?? "").trim();
  const jobNames = useJobNames();
  const [budgetMode, setBudgetMode] = useState<"once" | "job">("once");
  // 열린 같은 예산이 없을 때의 기본값 — 이 결제보다 크면 이 결제 금액, 아니면 0.20.
  const freshBudget = () => {
    const need = toBaseUnits(request.amount, 6);
    return need != null && need > 200_000n ? request.amount : "0.20";
  };
  const [budget, setBudget] = useState(freshBudget);
  const budgetUnits = toBaseUnits(budget, 6);
  // 같은 작업에 이미 열린 예산 — 이 창이 뜬 이유(처음 보는 판매자·예산 초과)를 사람이 알아보게.
  const [openJob, setOpenJob] = useState<JobView | null>(null);
  // 사람이 예산 칸을 손댔나 — 손대기 전에만 열린 작업에 맞춘 기본값으로 바꾼다.
  const budgetTouched = useRef(false);
  useEffect(() => {
    if (!job) return;
    // 창이 떠 있는 동안 1초마다 — 환불·시간 초과로 «이미 쓴 돈» 이 바뀌면 승인 때 보낸 기준(jobBase)이 백엔드와 어긋나
    // 프로젝트 전체 승인이 영영 거절됐다.
    let live = true;
    const load = () =>
      invoke<JobView | null>("job_status")
        // 이름만이 아니라 체인·계정까지 — 백엔드(job.rs)는 셋이 다 같을 때만 기존 예산을 이어 쓰고, 하나라도 다르면 새 예산을 연다.
        // 체인을 각인하지 않은 옛 요청(0)은 백엔드가 지금 체인으로 보므로 여기서도 체인을 따지지 않는다.
        .then((v) => {
          if (!live) return;
          const next =
            v &&
            v.job === job &&
            (!request.chain_id || v.chain_id === request.chain_id) &&
            !!request.from &&
            v.from.trim() === request.from.trim() &&
            // 예산은 연 AI의 키에 묶인다(job.rs) — 다른 AI의 예산을 «열린 같은 예산» 으로 보면 남의 사용액을 기준으로 보낸다.
            (v.agent_key ?? null) === (request.agent?.pubkey ?? null)
              ? v
              : null;
          // 남은 시간(secs_left)은 매초 줄어 비교에서 뺀다 — 넣으면 매초 새 객체라 시트 전체가 다시 그려졌다.
          const same = (a: JobView | null, b: JobView | null) =>
            JSON.stringify(a && { ...a, secs_left: 0 }) === JSON.stringify(b && { ...b, secs_left: 0 });
          setOpenJob((prev) => (same(prev, next) ? prev : next));
        })
        // 한 번 못 읽은 건 «예산이 바뀌었다» 가 아니다 — 지난 값을 두고 다음 폴링을 기다린다. 비우면 손댄 예산 칸이
        // 기본값으로 되돌아가 사람이 넣은 금액이 사라진다(승인 기준은 백엔드가 어차피 다시 대조한다).
        .catch(() => undefined);
    void load();
    const h = setInterval(load, 1000);
    return () => {
      live = false;
      clearInterval(h);
    };
  }, [job, request.chain_id, request.from, request.agent?.pubkey]);
  // 🔴 같은 작업에 다시 «이 작업 전체» 를 고르면 예산은 **총액으로 덮어써진다**(job.rs — 이미 쓴 돈은 그대로 남는다).
  // 그래서 이미 쓴 돈 + 이 결제가 최소이고, 기본값도 «지금 예산과 그 최소 중 큰 쪽» — 0.18 을 쓴 뒤 0.20 기본값으로 승인해
  // 남는 예산이 0.02 가 되는 일을 막는다.
  const spentUnits = openJob ? toBaseUnits(openJob.spent, 6) ?? 0n : 0n;
  const minBudget = needUnits != null ? needUnits + spentUnits : null;
  const base = openJob ? openJob.spent : null;
  const baseAtEdit = useRef<string | null>(null);
  const prevJobSig = useRef<string | null>(null);
  const [budgetReset, setBudgetReset] = useState(false);

  // 열린 예산이 끝나거나(non-null → null), 늦게 도착해 이미 편집한 기준과 달라지거나(null → non-null),
  // 사용액·총액이 바뀌면 편집 기준과 비밀번호를 초기화하고 새 기본값으로 맞춘다.
  const openJobSig = openJob ? `${openJob.job}|${openJob.chain_id}|${openJob.from}|${openJob.agent_key ?? ""}|${openJob.spent}|${openJob.budget}` : null;
  useEffect(() => {
    const prev = prevJobSig.current;
    prevJobSig.current = openJobSig;
    if (prev === openJobSig) return;
    if (prev !== null || budgetTouched.current || budgetMode === "job") {
      budgetTouched.current = false;
      baseAtEdit.current = null;
      setPw("");
      if (budgetMode === "job") setBudgetReset(true);
      if (openJob === null) {
        setBudget(freshBudget());
        return;
      }
    }
    if (openJob && !budgetTouched.current && minBudget != null) {
      const cur = toBaseUnits(openJob.budget, 6) ?? 0n;
      const want = cur > minBudget ? cur : minBudget;
      const s = want.toString().padStart(7, "0");
      setBudget(`${s.slice(0, -6)}.${s.slice(-6)}`.replace(/\.?0+$/, "") || "0");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openJobSig, minBudget]);

  const budgetBad = budgetMode === "job" && (budgetUnits == null || minBudget == null || budgetUnits < minBudget || budgetUnits === 0n);
  const blocked =
    !tokenOk ||
    locked ||
    chainLoading ||
    chainMismatch ||
    chainUnknown ||
    insufficient ||
    roomError != null ||
    memoHidden ||
    budgetBad;

  async function approve() {
    if (!pw || busyRef.current || blocked) return;
    const pass = pw;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    setPw("");
    try {
      await invoke("approve_payment", {
        id: request.id,
        password: pass,
        jobBudget: job && budgetMode === "job" ? budget.trim() : null,
        // 창이 그린 요청 그대로 — 백엔드가 파일과 대조해 다르면 서명하지 않는다.
        seen: request,
        // 예산을 고를 때 본 «이미 쓴 돈»(열린 같은 예산이 없었으면 null) — 그 사이 바뀌었으면 백엔드가 거절한다.
        jobBase: budgetTouched.current ? baseAtEdit.current : base,
      });
      onResolved(); // 성공 → 팝업 닫고 잔액/내역 갱신
    } catch (e) {
      setError(String(e));
      busyRef.current = false;
      setBusy(false);
    }
  }

  async function reject() {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    setPw("");
    try {
      await invoke("reject_payment", {
        id: request.id,
        reason: t("사용자가 거부함", "Rejected by the user"),
      });
      onResolved();
    } catch (e) {
      // 거절 실패를 삼키고 닫지 않는다 — 같은 요청이 여전히 대기 중인지 확인한다.
      try {
        const still = await invoke<PaymentRequest | null>("get_pending_request");
        if (!still || still.id !== request.id) {
          onResolved();
          return;
        }
      } catch {
        /* 확인 실패 시에도 사용자가 상태를 알 수 있게 창을 유지한다 */
      }
      setError(String(e));
      busyRef.current = false;
      setBusy(false);
    }
  }

  // 받는 판매자 이름 — 결제 대상 URL 의 호스트. AI가 정한 값이라 판정이 아니라 표시다(받는 주소는 아래 줄에 그대로).
  let sellerHost = "";
  try {
    if (request.resource) sellerHost = new URL(request.resource).host;
  } catch {
    sellerHost = "";
  }
  const amountText = fmtExact(request.amount);
  const factGrid = "mt-5 grid grid-cols-[92px_minmax(0,1fr)] gap-x-3 gap-y-2.5 text-md";
  // 어느 계정에서 나가는지 — 계정이 둘 이상이거나 각인된 주소가 이 지갑 계정이 아닐 때만. 모르는 계정이면 경고라 접지 않는다.
  const acctRow = !!request.from && (multiAccount || !fromAccount);
  const acctWarn = !fromAccount;
  const accountFact = (
    <>
      <dt className="text-[var(--color-ink-500)]">{t("계정", "Account")}</dt>
      <dd className={fromAccount ? "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]" : "text-[var(--color-danger)]"}>
        {fromAccount
          ? accountName(fromAccount)
          : t(`알 수 없는 계정 ${shortenAddress(request.from ?? "")}`, `Unknown account ${shortenAddress(request.from ?? "")}`)}
      </dd>
    </>
  );
  // 판매자가 정한 온체인 메모 — tx 에 그대로 새겨진다. 없으면 지갑이 정하니(난수 또는 AI 예산 해시) 말할 게 없다.
  const memoRow = !!chainMemo;
  const memoFact = (
    <>
      <dt className="text-[var(--color-ink-500)]">{t("온체인 메모", "On-chain memo")}</dt>
      <dd className={cn("font-mono text-sm truncate", memoHidden ? "text-[var(--color-danger)]" : "text-[var(--color-ink-500)]")} title={chainMemo ?? ""}>
        {chainMemo}
      </dd>
    </>
  );
  const keyRow = who?.state === "registered";
  const labelRow = !!job && jobNames.renamed(job);
  const limitsRow = !!room && !!(room.single || room.daily);
  const hasDetails = keyRow || labelRow || (acctRow && !acctWarn) || limitsRow || isX402Sign || (memoRow && !memoHidden);
  const warn = "flex items-start gap-1.5 text-sm leading-snug text-[var(--color-danger)]";
  const caution = "flex items-start gap-1.5 text-sm leading-snug text-[var(--color-danger)]";

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.2 }}
      className={modalOverlay}
    >
      {/* 승인 시트(시안 «공통 · 승인 시트») — 금액이 맨 위에 크게, 판매자·대상·작업·한도가 한 장의 표에, 고르기 둘, 비번 한 칸.
          판단 근거가 아닌 장식(아이콘 줄줄이)은 뺐다. 경고는 표 아래 한곳에 모은다. */}
      <motion.section
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={t("결제 승인", "Approve payment")}
        initial={{ opacity: 0, y: 12 }}
        animate={{ opacity: 1, y: 0 }}
        exit={{ opacity: 0, y: 8 }}
        transition={{ duration: 0.24, ease: [0.4, 0, 0.2, 1] }}
        className={cn(modalCard, "max-w-[448px] px-7 pt-7 pb-6 shadow-[0_20px_60px_rgba(0,0,0,0.22)] border-0 outline-none")}
      >
        {/* 누가 · 남은 시간 — 공용 하트비트가 아니라 이 요청의 서명 검증 결과(who)로 표시한다. */}
        <div className="flex items-center justify-between text-sm text-[var(--color-ink-500)]">
          <span className="truncate">
            {who?.state === "registered"
              ? t(`${agentName(who.id)} 가 결제를 요청했습니다`, `${agentName(who.id)} is asking to pay`)
              : who?.state === "unregistered"
                ? t(`${agentName(who.id)} (미등록 키)가 결제를 요청했습니다`, `${agentName(who.id)} (unregistered key) is asking to pay`)
                : who?.state === "bad"
                  ? t("서명이 맞지 않는 결제 요청입니다", "Payment request has an invalid signature")
                  : who?.state === "keyless"
                    ? t("키 없는 연결에서 결제를 요청했습니다", "A keyless connection is asking to pay")
                    : t("AI가 결제를 요청했습니다", "An AI is asking to pay")}
          </span>
          <span className="num shrink-0 ml-3">{fmtCountdown(remaining)}</span>
        </div>

        {/* 금액 — 이 시트의 주인공. 정확한 값(반올림 없음). */}
        <div className="mt-3.5 flex items-baseline gap-1.5 min-w-0">
          <span
            className={cn(
              "balance num text-lg font-semibold leading-none break-all text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]",
            )}
          >
            {amountText}
          </span>
          {/* 글자는 세 단계뿐(잔액 숫자만 예외) — 금액은 큰 단계 굵게, 단위는 한 단계 낮춰 금액이 주인공이 되게. */}
          <span className="text-md font-semibold text-[var(--color-ink-500)]">{request.token}</span>
        </div>
        <p className="mt-1.5 text-md text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] truncate">
          {sellerHost ? t(`${sellerHost} 에게`, `To ${sellerHost}`) : t("받는 곳에게", "To the recipient")}
          <span className="text-[var(--color-ink-500)]"> · </span>
          {chainUnknown ? (
            <span className="text-[var(--color-danger)] font-semibold">
              {t(`알 수 없는 네트워크 (${reqChainId})`, `Unknown network (${reqChainId})`)}
            </span>
          ) : !displayChain ? (
            <span className="text-[var(--color-ink-500)]">{t("네트워크 확인 중…", "Checking network…")}</span>
          ) : (
            <span className={cn(displayChain.testnet ? "text-[var(--color-ink-500)]" : "text-[var(--color-danger)] font-semibold")}>
              {displayChain.name}
              {!displayChain.testnet && t(" · 실제 자금", " · real funds")}
            </span>
          )}
        </p>

        {/* 사실 표 — 사람이 승인 전에 맞춰 볼 것. 판단에 꼭 필요한 줄만 펴 두고 나머지는 «상세 보기» 로 접는다.
            🔴 경고가 걸린 줄(등록 안 된·틀린 키 · 화이트리스트 밖 · 알 수 없는 계정 · 숨은 문자 메모 · 이름 겹침)은
            절대 접지 않는다 — 접힌 곳의 경고는 없는 경고다. */}
        <dl className={factGrid}>
          {who && (
            <>
              <dt className="text-[var(--color-ink-500)]">{t("요청한 AI", "Requested by")}</dt>
              <dd className="min-w-0">
                {who.state === "registered" ? (
                  <span className="text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">{agentName(who.id)}</span>
                ) : who.state === "unregistered" ? (
                  <span className="text-[var(--color-danger)]">
                    {t(`등록되지 않은 키 (${agentName(who.id)} …${who.key_tail})`, `Unregistered key (${agentName(who.id)} …${who.key_tail})`)}
                  </span>
                ) : who.state === "bad" ? (
                  <span className="text-[var(--color-danger)]">{t("서명이 맞지 않습니다 — 요청이 바뀌었습니다", "Signature doesn't match — the request was altered")}</span>
                ) : (
                  <span className="text-[var(--color-ink-500)]">{t("키 없는 연결 — 자동 결제·AI 예산이 쓰이지 않습니다", "No agent key — autopay and mandates don't apply")}</span>
                )}
              </dd>
            </>
          )}
          {isX402 && request.resource && (
            <>
              <dt className="text-[var(--color-ink-500)]">{t("결제 대상", "Paying for")}</dt>
              <dd className="text-sm text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] break-all">{request.resource}</dd>
            </>
          )}
          <dt className="text-[var(--color-ink-500)]">{t("받는 주소", "Pays to")}</dt>
          <dd className="min-w-0">
            <Addr value={request.to} className="text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]" />
            {/* 화이트리스트 여부 — 개발 14 부터 승인해도 저절로 들어가지 않아 «승인한 적 있음» 은 거짓이 된다. 목록 기준으로만 말한다. */}
            {trusted === true && (
              <span className="ml-2 text-sm text-[var(--color-ink-500)]">{t("· 화이트리스트", "· on whitelist")}</span>
            )}
            {trusted === false && (
              <span className="ml-2 text-sm text-[var(--color-danger)]">{t("· 화이트리스트 밖", "· not on whitelist")}</span>
            )}
          </dd>
          {job && (
            <>
              {/* 작업 이름표 — AI가 붙인 이름이라 판단 근거가 아니라 묶음 표시다. 여기엔 사람이 단 이름만(AI 이름표는 상세에). */}
              <dt className="text-[var(--color-ink-500)]">{t("프로젝트", "Project")}</dt>
              <dd className="text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] break-words">
                {jobNames.label(job)}
                {!jobNames.renamed(job) && jobNames.collides(job) && (
                  <span className="block text-sm text-[var(--color-danger)]">
                    {t("다른 프로젝트에 붙인 별명과 글자가 같지만 그 프로젝트와는 다른 프로젝트입니다.", "Same text as another project's display name, but it is a different project.")}
                  </span>
                )}
              </dd>
            </>
          )}
          <dt className="text-[var(--color-ink-500)]">{t("메모", "Memo")}</dt>
          <dd className={cn("break-words", reason ? "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]" : "text-[var(--color-ink-300)]")}>
            {reason || t("AI가 사유를 안 적었습니다", "No reason given")}
          </dd>
          {acctRow && acctWarn && accountFact}
          {memoRow && memoHidden && memoFact}
        </dl>

        {hasDetails && (
          <>
            <button
              type="button"
              onClick={() => setDetailsOpen((o) => !o)}
              aria-expanded={detailsOpen}
              className="mt-3 inline-flex items-center gap-1 text-sm text-[var(--color-ink-500)] hover:text-[var(--color-ink-700)] dark:hover:text-[var(--color-night-ink)]"
            >
              {detailsOpen ? t("접기", "Hide details") : t("상세 보기", "Show details")}
              <ChevronDown size={13} className={cn("transition-transform duration-[var(--duration-fast)]", detailsOpen && "rotate-180")} />
            </button>
            {detailsOpen && (
              <motion.dl
                initial={{ opacity: 0, y: -2 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.14 }}
                className={cn(factGrid, "mt-2.5")}
              >
                {keyRow && who?.state === "registered" && (
                  <>
                    <dt className="text-[var(--color-ink-500)]">{t("AI 키", "AI key")}</dt>
                    <dd className="text-sm text-[var(--color-ink-500)]">
                      <span className="font-mono">{`…${who.key_tail}`}</span>
                      {who.mandate && t(" · AI 예산 안", " · within mandate")}
                    </dd>
                  </>
                )}
                {labelRow && job && (
                  <>
                    <dt className="text-[var(--color-ink-500)]">{t("AI 이름표", "AI label")}</dt>
                    <dd className="text-sm text-[var(--color-ink-500)] break-words">{job}</dd>
                  </>
                )}
                {acctRow && !acctWarn && accountFact}
                {/* 한도 상황 — 이 결제 뒤에 오늘 얼마가 남는지. 한도가 없으면(0 = 무제한) 그 조각을 뺀다. */}
                {limitsRow && room && (
                  <>
                    <dt className="text-[var(--color-ink-500)]">{t("한도", "Limits")}</dt>
                    <dd className="num text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
                      {[
                        room.daily && t(`결제 뒤 오늘 ${fmtExact(room.left_after)} USDC 남음`, `${fmtExact(room.left_after)} USDC left today after this`),
                        room.single && t(`건당 ${fmtExact(room.single)}`, `${fmtExact(room.single)} per payment`),
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </dd>
                  </>
                )}
                {/* 🔴 이 결제가 어떻게 나가는가 — 서명 갈래는 우리 가스가 안 나간다. */}
                {isX402Sign && (
                  <>
                    <dt className="text-[var(--color-ink-500)]">{t("수수료", "Fee")}</dt>
                    <dd className="text-[var(--color-ink-500)]">
                      {feePayer
                        ? t(`서명만 합니다 · 페이실리테이터(${shortenAddress(feePayer)})가 냅니다`, `Signature only · the facilitator (${shortenAddress(feePayer)}) pays`)
                        : t("서명만 합니다 · 페이실리테이터가 냅니다", "Signature only · the facilitator pays")}
                    </dd>
                  </>
                )}
                {memoRow && !memoHidden && memoFact}
              </motion.dl>
            )}
          </>
        )}

        {/* 알아 둘 것·막는 것 — 한곳에. */}
        {(openJob || repeatSecs != null || sealHeld || locked || chainLoading || chainMismatch || chainUnknown || !tokenOk || memoHidden || roomError || insufficient) && (
          <div className="mt-4 flex flex-col gap-1.5">
            {chainLoading && (
              <p className="text-sm leading-snug text-[var(--color-ink-500)]">
                {t("현재 활성 네트워크를 확인하는 중입니다.", "Checking the active network…")}
              </p>
            )}
            {(chainMismatch || chainUnknown) && (
              <p className={warn}>
                <ShieldAlert size={12} className="shrink-0 mt-px" />
                {chainUnknown
                  ? t("알 수 없는 네트워크의 결제 요청은 승인할 수 없습니다.", "Requests for an unknown network can't be approved.")
                  : t("현재 선택된 네트워크와 요청의 네트워크가 달라 승인할 수 없습니다.", "This request is for a different network than the one currently active.")}
              </p>
            )}
            {sealHeld && (
              <p className={caution}>
                <ShieldAlert size={12} className="shrink-0 mt-px" />
                {t("앱 밖에서 설정이 바뀌어 자율 결제를 멈췄습니다.", "Settings were changed outside the app, so autopay is paused.")}
              </p>
            )}
            {openJob && (
              <p className="text-sm leading-snug text-[var(--color-ink-500)] num">
                {t(
                  `프로젝트 예산 ${money(openJob.spent)} / ${money(openJob.budget)} USDC 사용 중`,
                  `Project budget ${money(openJob.spent)} / ${money(openJob.budget)} USDC used`,
                )}
              </p>
            )}
            {repeatSecs != null && (
              <p className={caution}>
                <AlertTriangle size={12} className="shrink-0 mt-px" />
                {t(
                  `${Math.max(1, Math.round(repeatSecs / 60))}분 전에도 같은 곳에 같은 금액 결제가 있었습니다`,
                  `A payment of the same amount to this address was made ${Math.max(1, Math.round(repeatSecs / 60))} min ago`,
                )}
              </p>
            )}
            {locked && (
              <p className={warn}>
                <ShieldAlert size={12} className="shrink-0 mt-px" />
                {t("긴급 잠금 중 — 승인해도 차단됩니다. 먼저 잠금을 해제하십시오.", "Emergency lock is on — approving won't send. Turn the lock off first.")}
              </p>
            )}
            {!tokenOk && <p className={warn}>{t(`알 수 없는 토큰: ${request.token}`, `Unknown token: ${request.token}`)}</p>}
            {memoHidden && (
              <p className={warn}>
                <AlertTriangle size={12} className="shrink-0 mt-px" />
                {t("온체인 메모에 보이지 않는 문자가 섞여 있어 승인할 수 없습니다.", "The on-chain memo contains hidden characters, so it can't be approved.")}
              </p>
            )}
            {roomError && (
              <p className={warn}>
                <AlertTriangle size={12} className="shrink-0 mt-px" />
                {roomError}
              </p>
            )}
            {insufficient && (
              <p className={warn}>
                <AlertTriangle size={12} className="shrink-0 mt-px" />
                <span>
                  {t(
                    `${request.token} 잔액이 부족합니다 · 보유 ${fmtAmount(haveStr ?? "0", 6)} / 필요 ${fmtAmount(request.amount, 6)}`,
                    `Not enough ${request.token} · you have ${fmtAmount(haveStr ?? "0", 6)}, this needs ${fmtAmount(request.amount, 6)}`,
                  )}
                  {isX402Sign && t(" (정산 시 실패)", " (settlement would fail)")}
                </span>
              </p>
            )}
          </div>
        )}

        {/* 작업 예산 고르기 — «이 결제만» 이 기본. 고르면 같은 작업·이 판매자·예산 안의 다음 결제는 비번 없이 나간다(자동 잠금 시간 동안 안 쓰면 닫힘). */}
        {job && (
          <div className="mt-5">
            <div className="grid grid-cols-2 gap-2" role="radiogroup" aria-label={t("승인 범위", "Approval scope")}>
              {(["once", "job"] as const).map((m) => {
                const on = budgetMode === m;
                return (
                  <button
                    key={m}
                    type="button"
                    role="radio"
                    aria-checked={on}
                    disabled={busy}
                    onClick={() => setBudgetMode(m)}
                    className={cn(
                      "text-left rounded-xl px-3.5 py-3 transition-colors duration-[var(--duration-fast)]",
                      on
                        ? "bg-[var(--color-ok-tint)] shadow-[inset_0_0_0_1.5px_var(--color-ok)] dark:bg-[var(--color-ok)]/15"
                        : "shadow-[inset_0_0_0_1px_var(--color-ivory-400)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)] hover:bg-[var(--color-ivory-200)] dark:hover:bg-[var(--color-night-700)]",
                    )}
                  >
                    <b className="block text-md font-semibold text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
                      {m === "once" ? t("해당 결제만", "Just this one") : t("프로젝트 전체", "Whole project")}
                    </b>
                    <span
                      className={cn(
                        "block mt-0.5 text-sm num",
                        m === "job" && on ? "text-[var(--color-ok)]" : "text-[var(--color-ink-500)]",
                      )}
                    >
                      {m === "once"
                        ? openJob
                          ? t("이 결제만 승인 · 열린 예산 유지", "Approve only this · open budget stays")
                          : t("다음 결제도 다시 묻습니다", "Asks again next time")
                        : openJob
                          ? t(
                              `총 ${budgetUnits != null ? money(budget.trim()) : "—"} 까지 · 쓴 ${money(openJob.spent)} 포함`,
                              `${budgetUnits != null ? money(budget.trim()) : "—"} total · ${money(openJob.spent)} spent incl.`,
                            )
                          : t(`${budgetUnits != null ? money(budget.trim()) : "—"} USDC 까지`, `Up to ${budgetUnits != null ? money(budget.trim()) : "—"} USDC`)}
                    </span>
                  </button>
                );
              })}
            </div>
            {budgetMode === "job" && (
              <>
                <div className="mt-2.5 flex items-center gap-2">
                  <input
                    value={budget}
                    onChange={(e) => {
                      if (!budgetTouched.current) baseAtEdit.current = base;
                      budgetTouched.current = true;
                      setBudgetReset(false);
                      setBudget(e.target.value);
                    }}
                    inputMode="decimal"
                    disabled={busy}
                    aria-label={t("프로젝트 예산", "Project budget")}
                    className={cn(inputBase, "num text-right")}
                  />
                  <span className="shrink-0 text-sm text-[var(--color-ink-500)]">{t("USDC 까지", "USDC max")}</span>
                </div>
                {(budgetBad || budgetReset) && (
                  <p className={cn("mt-1.5 text-sm leading-snug", budgetBad ? "text-[var(--color-danger)]" : "text-[var(--color-ink-500)]")}>
                    {budgetBad
                      ? openJob
                        ? t(
                            `이미 쓴 ${money(openJob.spent)} 와 이 결제를 합친 금액 이상을 넣어 주십시오.`,
                            `Enter at least what's already spent (${money(openJob.spent)}) plus this payment.`,
                          )
                        : t("이 결제 금액 이상인 USDC 금액을 넣어 주십시오.", "Enter a USDC amount at least this payment.")
                      : t("그 사이 예산이 바뀌어 기본값으로 되돌렸습니다.", "The budget changed, so this was reset to the default.")}
                  </p>
                )}
              </>
            )}
          </div>
        )}

        <div className="mt-4">
          <PwInput
            value={pw}
            onChange={setPw}
            placeholder={isX402Sign ? t("비밀번호로 서명 승인", "Password to approve the signature") : t("비밀번호로 승인", "Password to approve")}
            autoFocus
            onEnter={() => pw && !busy && !blocked && approve()}
          />
        </div>

        {error && <p className="mt-3 text-sm text-[var(--color-danger)] break-all">{error}</p>}

        <div className="mt-3.5 grid grid-cols-[1fr_2fr] gap-2">
          <button type="button" onClick={reject} disabled={busy} className={cn(secondaryBtn, "w-full h-12 text-md")}>
            {t("거절", "Reject")}
          </button>
          <button type="button" onClick={approve} disabled={!pw || busy || blocked} className={cn(primaryBtn, "h-12 text-md")}>
            {busy ? <Loader2 size={15} className="animate-spin" /> : isX402Sign ? <FileSignature size={15} /> : <Lock size={15} />}
            {isX402Sign ? t("승인하고 서명", "Approve and sign") : t("승인하고 보내기", "Approve and send")}
          </button>
        </div>
      </motion.section>
    </motion.div>
  );
}
