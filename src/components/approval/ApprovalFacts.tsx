import { motion } from "framer-motion";
import { AlertTriangle, ChevronDown, ShieldAlert } from "lucide-react";
import { cn } from "@/lib/cn";
import { accountName, fmtAmount, fmtExact, shortenAddress } from "@/lib/format";
import { Addr } from "@/components/win";
import type { Account, JobView, LimitRoom, PaymentRequest, RequestAgentView } from "@/lib/types";
import { t } from "@/lib/i18n";
import { money } from "@/lib/ledger";
import type { useJobNames } from "@/lib/jobNames";
import { agentName } from "./useApprovalData";

export function ApprovalFacts({
  request,
  who,
  isX402,
  isX402Sign,
  trusted,
  job,
  jobNames,
  reason,
  fromAccount,
  multiAccount,
  chainMemo,
  memoHidden,
  room,
  feePayer,
  detailsOpen,
  onToggleDetails,
}: {
  request: PaymentRequest;
  who: RequestAgentView | null;
  isX402: boolean;
  isX402Sign: boolean;
  trusted: boolean | null;
  job: string;
  jobNames: ReturnType<typeof useJobNames>;
  reason: string;
  fromAccount: Account | null;
  multiAccount: boolean;
  chainMemo: string;
  memoHidden: boolean;
  room: LimitRoom | null;
  feePayer: string;
  detailsOpen: boolean;
  onToggleDetails: () => void;
}) {
  const factGrid = "mt-4 grid grid-cols-[88px_minmax(0,1fr)] items-baseline gap-x-3 gap-y-2 text-sm leading-5";
  const acctRow = !!request.from && (multiAccount || !fromAccount);
  const acctWarn = !fromAccount;
  const accountFact = (
    <>
      <dt className="text-[var(--color-ink-500)]">{t("계정", "Account")}</dt>
      <dd className={cn("min-w-0", fromAccount ? "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]" : "text-[var(--color-danger)]")}>
        {fromAccount
          ? accountName(fromAccount)
          : t(`알 수 없는 계정 ${shortenAddress(request.from ?? "")}`, `Unknown account ${shortenAddress(request.from ?? "")}`)}
      </dd>
    </>
  );
  const memoRow = !!chainMemo;
  const memoFact = (
    <>
      <dt className="text-[var(--color-ink-500)]">{t("온체인 메모", "On-chain memo")}</dt>
      <dd className={cn("min-w-0 font-mono truncate", memoHidden ? "text-[var(--color-danger)]" : "text-[var(--color-ink-500)]")} title={chainMemo ?? ""}>
        {chainMemo}
      </dd>
    </>
  );
  const keyRow = who?.state === "registered";
  const labelRow = !!job && jobNames.renamed(job);
  const limitsRow = !!room && !!(room.single || room.daily);
  const hasDetails = keyRow || labelRow || (acctRow && !acctWarn) || limitsRow || isX402Sign || (memoRow && !memoHidden);

  return (
    <>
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
            <dd className="min-w-0 text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] break-all">{request.resource}</dd>
          </>
        )}
        <dt className="text-[var(--color-ink-500)]">{t("받는 주소", "Pays to")}</dt>
        <dd className="min-w-0 flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
          <Addr value={request.to} className="text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]" />
          {/* 화이트리스트 여부 — 개발 14 부터 승인해도 저절로 들어가지 않아 «승인한 적 있음» 은 거짓이 된다. 목록 기준으로만 말한다. */}
          {trusted === true && (
            <span className="text-[var(--color-ink-500)]">{t("· 화이트리스트", "· on whitelist")}</span>
          )}
          {trusted === false && (
            <span className="text-[var(--color-danger)]">{t("· 화이트리스트 밖", "· not on whitelist")}</span>
          )}
        </dd>
        {job && (
          <>
            {/* 작업 이름표 — AI가 붙인 이름이라 판단 근거가 아니라 묶음 표시다. 여기엔 사람이 단 이름만(AI 이름표는 상세에). */}
            <dt className="text-[var(--color-ink-500)]">{t("프로젝트", "Project")}</dt>
            <dd className="min-w-0 text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] break-words">
              {jobNames.label(job)}
              {!jobNames.renamed(job) && jobNames.collides(job) && (
                <span className="block text-[var(--color-danger)]">
                  {t("다른 프로젝트에 붙인 별명과 글자가 같지만 그 프로젝트와는 다른 프로젝트입니다.", "Same text as another project's display name, but it is a different project.")}
                </span>
              )}
            </dd>
          </>
        )}
        <dt className="text-[var(--color-ink-500)]">{t("메모", "Memo")}</dt>
        <dd className={cn("min-w-0 break-words", reason ? "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]" : "text-[var(--color-ink-300)]")}>
          {reason || t("AI가 사유를 안 적었습니다", "No reason given")}
        </dd>
        {request.biz_meta && (
          <>
            <dt className="text-[var(--color-ink-500)]">{t("기밀 첨부", "Confidential")}</dt>
            <dd className="min-w-0 break-words text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
              <span className="block font-mono whitespace-pre-wrap break-all">{request.biz_meta}</span>
              <span className="block text-[var(--color-ink-500)]">
                {request.svm?.memo
                  ? t("판매자 메모 결제라 온체인에 기록되지 않으며, X25519 모드에서는 링크 번들에만 암호화됩니다(SHA-256 모드는 차단).", "Seller-set memo: not anchored on-chain. X25519 stores ciphertext in the link bundle only; SHA-256 mode blocks this payment.")
                  : t("온체인에는 평문 대신 해시 또는 암호문만 기록됩니다.", "Hashed or encrypted before going on-chain.")}
              </span>
            </dd>
          </>
        )}
        {acctRow && acctWarn && accountFact}
        {memoRow && memoHidden && memoFact}
      </dl>

      {hasDetails && (
        <>
          <button
            type="button"
            onClick={onToggleDetails}
            aria-expanded={detailsOpen}
            className="mt-3 inline-flex items-center gap-1 text-sm leading-5 text-[var(--color-ink-500)] hover:text-[var(--color-ink-700)] dark:hover:text-[var(--color-night-ink)]"
          >
            {detailsOpen ? t("접기", "Hide details") : t("상세 보기", "Show details")}
            <ChevronDown size={13} className={cn("transition-transform duration-[var(--duration-fast)]", detailsOpen && "rotate-180")} />
          </button>
          {detailsOpen && (
            <motion.dl
              initial={{ opacity: 0, y: -2 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.14 }}
              className={cn(factGrid, "mt-2")}
            >
              {keyRow && who?.state === "registered" && (
                <>
                  <dt className="text-[var(--color-ink-500)]">{t("AI 키", "AI key")}</dt>
                  <dd className="min-w-0 text-[var(--color-ink-500)]">
                    <span className="font-mono">{`…${who.key_tail}`}</span>
                    {who.mandate && t(" · AI 예산 안", " · within mandate")}
                  </dd>
                </>
              )}
              {labelRow && job && (
                <>
                  <dt className="text-[var(--color-ink-500)]">{t("AI 이름표", "AI label")}</dt>
                  <dd className="min-w-0 text-[var(--color-ink-500)] break-words">{job}</dd>
                </>
              )}
              {acctRow && !acctWarn && accountFact}
              {/* 한도 상황 — 이 결제 뒤에 오늘 얼마가 남는지. 한도가 없으면(0 = 무제한) 그 조각을 뺀다. */}
              {limitsRow && room && (
                <>
                  <dt className="text-[var(--color-ink-500)]">{t("한도", "Limits")}</dt>
                  <dd className="min-w-0 num text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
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
                  <dd className="min-w-0 text-[var(--color-ink-500)]">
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
    </>
  );
}

function describeTaint(raw: string): { title: string; body: string } {
  if (raw.startsWith("redirect:")) {
    const origin = raw.slice("redirect:".length).trim();
    return {
      title: t("다른 출처로 리다이렉트된 결제 요청입니다", "Payment request redirected from another origin"),
      body: origin
        ? t(
            `다른 출처(${origin})에서 리다이렉트되어 이어진 요청입니다. 직접 의도한 결제가 맞는지 확인하십시오.`,
            `This request was redirected from another origin (${origin}). Confirm that you intended this payment.`,
          )
        : t(
            "다른 출처에서 리다이렉트되어 이어진 요청입니다. 직접 의도한 결제가 맞는지 확인하십시오.",
            "This request was redirected from another origin. Confirm that you intended this payment.",
          ),
    };
  }
  if (raw === "partial:store") {
    return {
      title: t("출처 기록을 읽거나 저장하지 못했습니다", "Couldn't read or save the origin log"),
      body: t(
        "최근 외부 응답 기록 파일에 문제가 있어 연쇄 결제 여부를 확정할 수 없습니다. 직접 의도한 결제가 맞는지 확인하십시오.",
        "The recent external response log couldn't be read or saved, so cross-origin chaining couldn't be ruled out. Confirm that you intended this payment.",
      ),
    };
  }
  if (raw.startsWith("partial:")) {
    const origin = raw.slice("partial:".length).trim();
    return {
      title: t("최근 외부 응답을 끝까지 검사하지 못했습니다", "A recent external response could not be fully scanned"),
      body: origin
        ? t(
            `최근 외부 응답(${origin})이 크거나 저장 중이어서 일부를 검사하지 못했습니다. 숨겨진 지시로 유도된 결제가 아닌지 확인하십시오.`,
            `A recent response from ${origin} was too large or still saving to scan in full. Check that this payment wasn't triggered by hidden instructions.`,
          )
        : t(
            "최근 외부 응답의 일부를 검사하지 못해 연쇄 결제 여부를 확정할 수 없습니다. 숨겨진 지시로 유도된 결제가 아닌지 확인하십시오.",
            "A recent external response couldn't be scanned in full. Check that this payment wasn't triggered by hidden instructions.",
          ),
    };
  }
  return {
    title: t("외부 응답에서 이어진 다른 출처 결제입니다", "Cross-origin payment chained from an external response"),
    body: raw
      ? t(
          `최근 외부 응답(${raw})에서 발견한 주소로 결제를 요청했습니다. 숨겨진 지시로 유도된 결제가 아닌지 확인하십시오.`,
          `This request targeted an address found in a recent response from ${raw}. Check that it wasn't triggered by hidden instructions.`,
        )
      : t(
          "최근 외부 응답에서 발견한 다른 출처 주소로 결제를 요청했습니다. 숨겨진 지시로 유도된 결제가 아닌지 확인하십시오.",
          "This request targeted a cross-origin address found in a recent external response. Check that it wasn't triggered by hidden instructions.",
        ),
  };
}

export function ApprovalWarnings({
  openJob,
  repeatSecs,
  sealHeld,
  tainted = false,
  taintedFrom = "",
  taintUnverified = false,
  locked,
  chainLoading,
  chainMismatch,
  chainUnknown,
  tokenOk,
  memoHidden,
  roomError,
  insufficient,
  token,
  haveStr,
  amount,
  isX402Sign,
}: {
  openJob: JobView | null;
  repeatSecs: number | null;
  sealHeld: boolean;
  tainted?: boolean;
  taintedFrom?: string;
  taintUnverified?: boolean;
  locked: boolean;
  chainLoading: boolean;
  chainMismatch: boolean;
  chainUnknown: boolean;
  tokenOk: boolean;
  memoHidden: boolean;
  roomError: string | null;
  insufficient: boolean;
  token: string;
  haveStr: string | undefined;
  amount: string;
  isX402Sign: boolean;
}) {
  if (!(openJob || repeatSecs != null || sealHeld || tainted || taintUnverified || locked || chainLoading || chainMismatch || chainUnknown || !tokenOk || memoHidden || roomError || insufficient)) {
    return null;
  }
  const taintCopy = tainted ? describeTaint(taintedFrom) : null;
  const warn = "flex items-start gap-1.5 text-sm leading-snug text-[var(--color-danger)]";
  const caution = "flex items-start gap-1.5 text-sm leading-snug text-[var(--color-danger)]";
  return (
    <div className="mt-4 flex flex-col gap-1.5">
      {taintCopy && (
        <div role="alert" className="rounded-[var(--radius-card)] bg-[var(--color-danger)]/10 px-3.5 py-2.5 text-sm leading-snug">
          <p className="flex items-start gap-1.5 font-semibold text-[var(--color-danger)]">
            <ShieldAlert size={13} className="shrink-0 mt-0.5" />
            <span>{taintCopy.title}</span>
          </p>
          <p className="mt-1 text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] break-all">
            {taintCopy.body}
          </p>
        </div>
      )}
      {!tainted && taintUnverified && (
        <p className={caution}>
          <ShieldAlert size={12} className="shrink-0 mt-px" />
          {t(
            "출처 검증 불가 — 서명이 없거나 구버전 에이전트 요청이라 외부 응답 연쇄 결제 여부를 확인하지 못했습니다.",
            "Origin check unverified — this request is unsigned or from an older agent, so cross-origin chaining couldn't be verified.",
          )}
        </p>
      )}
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
          {t(`프로젝트 예산 ${money(openJob.spent)} / ${money(openJob.budget)} USDC 사용 중`, `Project budget ${money(openJob.spent)} / ${money(openJob.budget)} USDC used`)}
        </p>
      )}
      {repeatSecs != null && (
        <p className={caution}>
          <AlertTriangle size={12} className="shrink-0 mt-px" />
          {t(`${Math.max(1, Math.round(repeatSecs / 60))}분 전에도 같은 곳에 같은 금액 결제가 있었습니다`, `A payment of the same amount to this address was made ${Math.max(1, Math.round(repeatSecs / 60))} min ago`)}
        </p>
      )}
      {locked && (
        <p className={warn}>
          <ShieldAlert size={12} className="shrink-0 mt-px" />
          {t("긴급 잠금 중 — 승인해도 차단됩니다. 먼저 잠금을 해제하십시오.", "Emergency lock is on — approving won't send. Turn the lock off first.")}
        </p>
      )}
      {!tokenOk && <p className={warn}>{t(`알 수 없는 토큰: ${token}`, `Unknown token: ${token}`)}</p>}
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
              `${token} 잔액이 부족합니다 · 보유 ${fmtAmount(haveStr ?? "0", 6)} / 필요 ${fmtAmount(amount, 6)}`,
              `Not enough ${token} · you have ${fmtAmount(haveStr ?? "0", 6)}, this needs ${fmtAmount(amount, 6)}`,
            )}
            {isX402Sign && t(" (정산 시 실패)", " (settlement would fail)")}
          </span>
        </p>
      )}
    </div>
  );
}
