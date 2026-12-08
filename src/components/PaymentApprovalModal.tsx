// 결제 승인 시트 (AI 에이전트 → 사람 승인) — 큰 창의 모든 하위 화면 위에 뜬다(승인은 큰 창만).

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { FileSignature, Loader2, Lock } from "lucide-react";
import { cn } from "@/lib/cn";
import { CHAINS, chainFromId } from "@/lib/chain";
import { fmtCountdown, fmtExact } from "@/lib/format";
import type { Account, Balances, PaymentRequest } from "@/lib/types";
import type { BalanceScope } from "@/lib/useBalances";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { modalCard, modalOverlay, primaryBtn, secondaryBtn, PwInput } from "@/components/ui";
import { SimilarAddressAlert } from "@/components/SimilarAddressAlert";
import { SimulationPreview } from "@/components/SimulationPreview";
import { holdLangReload, t } from "@/lib/i18n";
import { useClearOnHidden } from "@/lib/privacy";
import { useJobNames } from "@/lib/jobNames";
import { agentName, toBaseUnits, useApprovalData } from "./approval/useApprovalData";
import { ApprovalFacts, ApprovalWarnings } from "./approval/ApprovalFacts";
import { ApprovalSummary } from "./approval/ApprovalSummary";
import { JobBudgetPicker, useJobBudget } from "./approval/JobBudgetPicker";
import { buildApprovalStepper, PaymentStepper } from "./approval/PaymentStepper";
import { RiskWarnings } from "./approval/RiskWarnings";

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
  const [pw, setPw] = useState<string>(import.meta.env.BUDU_DEMO_APPROVAL_INPUT ?? "");
  useClearOnHidden(() => setPw(""));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // 사실 표의 «상세 보기» — 기본 접힘. 경고가 걸린 줄은 접는 쪽에 들어가지 않는다(아래 표).
  const [detailsOpen, setDetailsOpen] = useState(false);
  // 승인 처리 중엔 다시 읽지 않는다 — 방금 예약한 금액이 장부에 들어가 한 번 더 더해져 «한도 초과» 가 잠깐 뜬다.
  const busyRef = useRef(false);

  const {
    remaining, trusted, sealHeld, sealChecked, sealFailed, room, roomError,
    who, whoLoaded, whoFailed, repeatSecs, repeatLoaded, repeatFailed, openJob, risks, risksFailed, similar,
    sim, simLoading, retrySim,
  } = useApprovalData(request, busyRef);
  const [similarConfirmed, setSimilarConfirmed] = useState(false);
  useEffect(() => {
    setSimilarConfirmed(false);
  }, [request.id]);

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
  const expectedFromAddr = request.from
    ? request.from.trim()
    : accounts.find((a) => a.index === 0)?.address.trim() ?? null;
  const balanceFreshForRequest =
    balances != null &&
    balanceScope != null &&
    !balanceScope.stale &&
    targetChainId !== null &&
    balanceScope.chainId === targetChainId &&
    expectedFromAddr !== null &&
    balanceScope.address === expectedFromAddr;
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
  // 외부 응답 본문에서 추출된 교차 출처 연쇄 결제 출처 — 제어문자만 있는 경우에도 경고는 감추지 않는다.
  const taintedRaw = request.tainted_from ?? "";
  const taintedFrom = taintedRaw.replace(/[\p{C}]/gu, "").trim();
  const isTainted = taintedRaw.length > 0;
  const sigUnverified = !request.agent || whoFailed || who?.state === "keyless" || who?.state === "unregistered" || who?.state === "bad";
  const taintUnverified = !isTainted && (!request.taint_checked || sigUnverified);
  // AI가 적은 사유 — 화면 표시용(트랜잭션엔 안 들어간다). 방향·서식 문자로 금액·받는 곳을 꾸며 보이지 않게 빼고 그린다.
  const reason = (request.memo ?? "").replace(/[\p{C}]/gu, "").trim();
  // 작업 예산 — 작업 이름표가 있고 출처 검증을 통과한 일반 결제만 «이 작업 전체를 N USDC 까지» 를 고를 수 있다.
  const job = (request.job ?? "").trim();
  const allowJobBudget = Boolean(job) && !isTainted && request.taint_checked === true && who?.state === "registered";
  const jobNames = useJobNames();
  const {
    budgetMode,
    setBudgetMode,
    budget,
    budgetUnits,
    budgetBad: rawBudgetBad,
    budgetReset,
    jobBase,
    onBudgetChange,
  } = useJobBudget(request.amount, needUnits, openJob, () => setPw(""));
  const budgetBad = allowJobBudget && rawBudgetBad;
  const similarPending = similar === null;
  const similarUnconfirmed = (similar?.matches.length ?? 0) > 0 && !similarConfirmed;
  const simBlocked = (isX402Sign && tokenOk && simLoading) || sim?.status === "failed" || sim?.status === "mismatch";
  const blocked =
    !tokenOk || locked || chainLoading || chainMismatch || chainUnknown ||
    insufficient || roomError != null || memoHidden || budgetBad || similarPending || similarUnconfirmed || simBlocked;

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
        jobBudget: allowJobBudget && budgetMode === "job" ? budget.trim() : null,
        // 창이 그린 요청 그대로 — 백엔드가 파일과 대조해 다르면 서명하지 않는다.
        seen: request,
        // 예산을 고를 때 본 «이미 쓴 돈»(열린 같은 예산이 없었으면 null) — 그 사이 바뀌었으면 백엔드가 거절한다.
        jobBase,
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
  const stepper = buildApprovalStepper({
    blocked, locked, tokenOk, chainMismatch, chainUnknown, memoHidden, budgetBad,
    room, roomError, insufficient, sealHeld, sealChecked, sealFailed, isTainted, taintUnverified,
    risks, risksFailed, repeatSecs, repeatLoaded, repeatFailed, similar, similarConfirmed, who, whoLoaded, whoFailed,
  });

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.2 }}
      className={cn(modalOverlay, "py-0 px-5")}
    >
      {/* 승인 시트(시안 «공통 · 승인 시트») — 금액이 맨 위에 크게, 판매자·대상·작업·한도가 한 장의 표에, 고르기 둘, 비번 한 칸.
          판단 근거가 아닌 장식(아이콘 줄줄이)은 뺐다. 경고는 표 아래 한곳에 모은다.
          바깥 py-5 래퍼로 flex overflow 시 하단 여백이 접혀 버튼이 창 바닥에 붙는 현상을 막는다. */}
      <div className="w-full max-w-[448px] my-auto py-5">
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
        className={cn(
          modalCard,
          "my-0 max-w-none px-7 pt-7 pb-7 shadow-[0_20px_60px_rgba(0,0,0,0.22)] border-0 outline-none",
        )}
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

        <ApprovalSummary
          amountText={amountText}
          token={request.token}
          needUnits={needUnits}
          haveUnits={haveUnits}
          decimals={decimals}
          insufficient={insufficient}
          balanceUnavailable={!balanceFreshForRequest && balanceScope != null}
          isX402Sign={isX402Sign}
          room={room}
          roomError={roomError}
        />

        <PaymentStepper steps={stepper.steps} note={stepper.note} noteTone={stepper.noteTone} className="mt-3" />
        {isX402Sign && tokenOk && !chainMismatch && !chainUnknown && (
          <SimulationPreview sim={sim} loading={simLoading} onRetry={retrySim} className="mt-2.5" />
        )}

        <ApprovalFacts
          request={request}
          who={who}
          isX402={isX402}
          isX402Sign={isX402Sign}
          trusted={trusted}
          job={job}
          jobNames={jobNames}
          reason={reason}
          fromAccount={fromAccount}
          multiAccount={multiAccount}
          chainMemo={chainMemo}
          memoHidden={memoHidden}
          room={room}
          feePayer={feePayer}
          detailsOpen={detailsOpen}
          onToggleDetails={() => setDetailsOpen((o) => !o)}
        />

        {/* 안전장치 경고 — «상세 보기» 안이 아니라 늘 보이는 자리에. */}
        <RiskWarnings risks={risks ?? []} />

        {/* 유사 주소 경고 — 접히는 상세 밖에 고정 배치, 확인 체크 전까지 승인 버튼 비활성화. */}
        {similar && (
          <SimilarAddressAlert
            input={request.to}
            matches={similar.matches}
            unreadable={similar.unreadable}
            showUnreadable
            inputLabel={t("요청 주소", "Requested")}
            confirmed={similarConfirmed}
            onConfirmedChange={setSimilarConfirmed}
            className="mt-4"
          />
        )}

        {/* 알아 둘 것·막는 것 — 한곳에. */}
        <ApprovalWarnings
          openJob={openJob}
          repeatSecs={repeatSecs}
          sealHeld={sealHeld}
          tainted={isTainted}
          taintedFrom={taintedFrom}
          taintUnverified={taintUnverified}
          locked={locked}
          chainLoading={chainLoading}
          chainMismatch={chainMismatch}
          chainUnknown={chainUnknown}
          tokenOk={tokenOk}
          memoHidden={memoHidden}
          roomError={roomError}
          insufficient={insufficient}
          token={request.token}
          haveStr={haveStr}
          amount={request.amount}
          isX402Sign={isX402Sign}
        />

        {/* 작업 예산 고르기 — 출처 검증을 통과한 일반 요청에서만 표시(출처 경고·미검증 요청은 1회 승인 전용). */}
        {allowJobBudget && (
          <JobBudgetPicker
            budgetMode={budgetMode}
            onBudgetMode={setBudgetMode}
            budget={budget}
            budgetUnits={budgetUnits}
            budgetBad={budgetBad}
            budgetReset={budgetReset}
            openJob={openJob}
            busy={busy}
            onBudgetChange={onBudgetChange}
          />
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
      </div>
    </motion.div>
  );
}
