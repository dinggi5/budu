// 4단계 보안·정산 상태바 — 승인 창과 결제 내역 상세에서 공통 사용한다.
// 402 수신 → 정책·보호 검증 → 서명·정산 → 온체인 확인.

import { AlertTriangle, Check, Circle, X } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { formatReason, shortReason } from "@/lib/ledger";
import type { HistoryEntry, LimitRoom, PaymentRisk, RequestAgentView, SimilarCheck } from "@/lib/types";

export type StepState = "done" | "active" | "warn" | "blocked" | "pending";

export type SecurityStep = {
  label: string;
  state: StepState;
};

function stateText(state: StepState): string {
  switch (state) {
    case "done":
      return t("완료", "Done");
    case "active":
      return t("진행 중", "In progress");
    case "warn":
      return t("주의", "Warning");
    case "blocked":
      return t("차단", "Blocked");
    case "pending":
      return t("대기", "Pending");
  }
}

export function PaymentStepper({
  steps,
  note,
  noteTone = "muted",
  className,
}: {
  steps: SecurityStep[];
  note?: string;
  noteTone?: "muted" | "ok" | "bad";
  className?: string;
}) {
  return (
    <div
      className={cn(
        "rounded-[var(--radius-card)] bg-[var(--color-ivory-200)]/70 dark:bg-[var(--color-night-800)] px-3.5 py-3",
        className,
      )}
    >
      <ol className="grid grid-cols-4 gap-1.5" aria-label={t("보안 및 정산 단계", "Security and settlement steps")}>
        {steps.map((s, idx) => (
          <li key={s.label} className="min-w-0 flex flex-col items-start gap-1.5">
            <div className="w-full flex items-center gap-1.5">
              <StepDot state={s.state} />
              {idx < steps.length - 1 && (
                <span
                  aria-hidden
                  className={cn(
                    "h-px flex-1",
                    s.state === "done"
                      ? "bg-[var(--color-ok)]/50"
                      : s.state === "blocked" || s.state === "warn"
                        ? "bg-[var(--color-danger)]/40"
                        : "bg-[var(--color-ivory-300)] dark:bg-[var(--color-night-600)]",
                  )}
                />
              )}
            </div>
            <span
              className={cn(
                "text-sm leading-tight break-keep",
                s.state === "done" || s.state === "active"
                  ? "font-semibold text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]"
                  : s.state === "blocked" || s.state === "warn"
                    ? "font-semibold text-[var(--color-danger)]"
                    : "text-[var(--color-ink-500)]",
              )}
            >
              {s.label}
              <span className="sr-only"> ({stateText(s.state)})</span>
            </span>
          </li>
        ))}
      </ol>
      {note && (
        <p
          className={cn(
            "mt-2 text-sm leading-snug break-words",
            noteTone === "bad"
              ? "text-[var(--color-danger)]"
              : noteTone === "ok"
                ? "text-[var(--color-ok)]"
                : "text-[var(--color-ink-500)]",
          )}
        >
          {note}
        </p>
      )}
    </div>
  );
}

function StepDot({ state }: { state: StepState }) {
  const base = "w-5 h-5 shrink-0 rounded-full grid place-items-center";
  if (state === "done") {
    return (
      <span className={cn(base, "bg-[var(--color-ok)] text-[var(--color-ok-fg)]")} aria-hidden>
        <Check size={11} strokeWidth={2.5} />
      </span>
    );
  }
  if (state === "active") {
    return (
      <span
        className={cn(base, "bg-[var(--color-ok-tint)] text-[var(--color-ok)] ring-1 ring-inset ring-[var(--color-ok)]/40")}
        aria-hidden
      >
        <Circle size={7} className="fill-current" />
      </span>
    );
  }
  if (state === "warn") {
    return (
      <span className={cn(base, "bg-[var(--color-danger-tint)] text-[var(--color-danger)]")} aria-hidden>
        <AlertTriangle size={11} />
      </span>
    );
  }
  if (state === "blocked") {
    return (
      <span className={cn(base, "bg-[var(--color-danger)] text-[var(--color-danger-fg)]")} aria-hidden>
        <X size={11} strokeWidth={2.5} />
      </span>
    );
  }
  return (
    <span
      className={cn(base, "bg-[var(--color-ivory-300)]/70 dark:bg-[var(--color-night-700)] text-[var(--color-ink-300)]")}
      aria-hidden
    >
      <Circle size={6} className="fill-current" />
    </span>
  );
}

/** 승인 모달용 4단계 상태 계산. */
export function buildApprovalStepper(p: {
  blocked: boolean;
  locked: boolean;
  tokenOk: boolean;
  chainMismatch: boolean;
  chainUnknown: boolean;
  memoHidden: boolean;
  budgetBad: boolean;
  room: LimitRoom | null;
  roomError: string | null;
  insufficient: boolean;
  sealHeld: boolean;
  sealChecked: boolean;
  sealFailed: boolean;
  isTainted: boolean;
  taintUnverified: boolean;
  risks: PaymentRisk[] | null;
  risksFailed: boolean;
  repeatSecs: number | null;
  repeatLoaded: boolean;
  repeatFailed: boolean;
  similar: SimilarCheck | null;
  similarConfirmed: boolean;
  who: RequestAgentView | null;
  whoLoaded: boolean;
  whoFailed: boolean;
}): { steps: SecurityStep[]; note: string; noteTone: "muted" | "ok" | "bad" } {
  const reqBad = !p.tokenOk || p.chainUnknown || p.chainMismatch || p.memoHidden;
  const similarMatch = (p.similar?.matches.length ?? 0) > 0;
  const similarUnreadableOnly = p.similar?.unreadable === true && !similarMatch;
  const similarWarn = similarMatch || similarUnreadableOnly;
  const keyWarn = p.whoFailed || p.who?.state === "bad" || p.who?.state === "unregistered";
  const hardBlocked =
    reqBad ||
    p.locked ||
    p.insufficient ||
    p.roomError != null ||
    p.budgetBad ||
    (similarMatch && !p.similarConfirmed);
  const checking =
    (!p.room && !p.roomError) ||
    !p.whoLoaded ||
    !p.sealChecked ||
    !p.repeatLoaded ||
    p.similar === null ||
    p.risks === null;
  const hasWarn =
    p.sealHeld ||
    p.sealFailed ||
    p.isTainted ||
    p.taintUnverified ||
    (p.risks?.length ?? 0) > 0 ||
    p.risksFailed ||
    p.repeatSecs !== null ||
    p.repeatFailed ||
    similarWarn ||
    keyWarn;

  let policyState: StepState = "done";
  let signState: StepState = p.blocked ? "pending" : "active";
  let note = t("한도 · 설정 보호 검증을 통과했습니다. 비밀번호로 승인하면 서명합니다.", "Passed limit and safety checks. Enter your password to sign.");
  let noteTone: "muted" | "ok" | "bad" = "muted";

  if (reqBad) {
    policyState = "pending";
    signState = "pending";
    note = !p.tokenOk
      ? t("지원하지 않는 토큰 요청입니다.", "Unsupported token request.")
      : p.memoHidden
        ? t("온체인 메모에 숨은 문자가 포함되어 차단했습니다.", "Blocked: hidden characters in on-chain memo.")
        : t("요청 네트워크가 현재 네트워크와 달라 차단했습니다.", "Blocked: request network does not match active network.");
    noteTone = "bad";
  } else if (hardBlocked) {
    policyState = "blocked";
    signState = "pending";
    noteTone = "bad";
    if (p.locked) note = t("긴급 잠금 중이라 결제를 차단했습니다.", "Blocked while emergency lock is on.");
    else if (p.roomError) note = shortReason(p.roomError);
    else if (p.insufficient) note = t("USDC 잔액이 부족해 승인할 수 없습니다.", "Blocked: insufficient USDC balance.");
    else if (similarMatch && !p.similarConfirmed) {
      note = t("유사 주소 경고를 확인해야 승인할 수 있습니다.", "Confirm the similar-address warning before approving.");
    } else if (p.budgetBad) {
      note = t("작업 예산 금액을 올바르게 입력해야 승인할 수 있습니다.", "Enter a valid job budget amount before approving.");
    } else {
      note = t("정책 검증 조건을 충족하지 못해 승인을 보류했습니다.", "Approval held until safety checks pass.");
    }
  } else if (checking || p.blocked) {
    policyState = "active";
    signState = "pending";
    note = t("한도 · 보안 검증 중입니다…", "Running limit and safety checks…");
    noteTone = "muted";
  } else if (hasWarn) {
    policyState = "warn";
    noteTone = "bad";
    if (p.isTainted) note = t("외부 응답에서 이어진 연쇄 결제 경고가 감지되었습니다.", "Warning: cross-origin payment chained from an external response.");
    else if (p.sealHeld) note = t("앱 밖 설정 변경이 감지되어 사람 승인이 필요합니다.", "Settings changed outside the app — manual approval required.");
    else if (p.sealFailed) note = t("설정 보호 상태를 확인하지 못했습니다 — 세부 내역을 직접 확인하십시오.", "Couldn't verify settings protection — review details carefully.");
    else if (p.repeatSecs !== null) note = t("방금 같은 곳에 같은 금액 결제가 있었습니다 — 중복 결제인지 확인하십시오.", "Same recipient and amount paid moments ago — check for duplicates.");
    else if (p.repeatFailed) note = t("중복 결제 여부를 확인하지 못했습니다 — 최근 내역을 확인하십시오.", "Couldn't check for recent duplicate payments — verify history.");
    else if ((p.risks?.length ?? 0) > 0) note = t("안전장치(연타 · 주소 변경) 확인이 필요합니다.", "Safety warning triggered — review details before approving.");
    else if (p.risksFailed) note = t("안전장치 검증을 완료하지 못했습니다 — 세부 내역을 직접 확인하십시오.", "Safety checks could not complete — review details carefully.");
    else if (similarMatch) note = t("기존 주소와 비슷한 주소가 감지되었습니다.", "Similar address detected — double-check every character.");
    else if (similarUnreadableOnly) note = t("유사 주소 검사를 완료하지 못했습니다 — 받는 주소를 직접 확인하십시오.", "Similar-address check could not complete — verify the address manually.");
    else if (p.whoFailed) note = t("요청 AI 서명 정보를 확인하지 못했습니다 — 세부 내역을 직접 확인하십시오.", "Couldn't verify the requesting AI's signature — review details carefully.");
    else if (keyWarn) note = t("요청 AI 키 서명을 확인해 주십시오.", "Review the requesting AI's key signature.");
    else note = t("출처 검증을 완료하지 못해 사람 승인이 필요합니다.", "Origin check unverified — manual approval required.");
  }

  return {
    steps: [
      { label: t("402 수신", "402 request"), state: reqBad ? "blocked" : "done" },
      { label: t("정책 · 보호", "Policy check"), state: policyState },
      { label: t("서명 · 정산", "Sign & settle"), state: signState },
      { label: t("온체인 확인", "On-chain"), state: "pending" },
    ],
    note,
    noteTone,
  };
}

/** 결제 내역 상세용 4단계 상태 계산. */
export function buildHistoryStepper(entry: HistoryEntry): {
  steps: SecurityStep[];
  note: string;
  noteTone: "muted" | "ok" | "bad";
} {
  const undelivered = !!entry.undelivered && ["settled", "signed", "settle_failed"].includes(entry.status);
  const reason = entry.status === "blocked" || entry.status === "failed" ? shortReason(formatReason(entry.detail)) : "";

  if (entry.status === "settled") {
    const autoCheckable = (entry.valid_until ?? 0) > 0 && /^[1-9A-HJ-NP-Za-km-z]{80,90}$/.test(entry.detail);
    return {
      steps: [
        { label: t("402 수신", "402 request"), state: "done" },
        { label: t("정책 · 보호", "Policy check"), state: "done" },
        { label: t("서명 · 정산", "Sign & settle"), state: undelivered ? "warn" : "done" },
        { label: t("온체인 확인", "On-chain"), state: entry.checked ? "done" : autoCheckable ? "active" : "pending" },
      ],
      note: undelivered
        ? entry.checked
          ? t("온체인 정산은 확정되었지만 응답 내용을 받지 못했습니다.", "Confirmed on-chain, but the response content did not arrive.")
          : t("돈이 나갔을 수 있지만 응답 내용을 받지 못했습니다. 온체인 확인 전에는 다시 내지 마십시오.", "Funds may have moved, but the response did not arrive. Wait for on-chain check before retrying.")
        : entry.checked
          ? entry.mandate
            ? t("AI 예산 · 정책 통과 후 온체인 정산까지 확정되었습니다.", "Mandate & policy passed; confirmed on-chain.")
            : t("정책 통과 후 온체인 정산까지 확정되었습니다.", "Policy passed and confirmed on-chain.")
          : autoCheckable
            ? t("정산이 기록되었으며 온체인 최종 확정을 기다리는 중입니다.", "Settlement recorded; waiting for on-chain finality.")
            : t("정산이 기록되었으나 자동 온체인 확인 대상이 아닙니다(탐색기에서 확인).", "Settlement recorded; automatic on-chain check is unavailable (verify on explorer)."),
      noteTone: undelivered ? "bad" : entry.checked ? "ok" : "muted",
    };
  }

  if (entry.status === "signed") {
    return {
      steps: [
        { label: t("402 수신", "402 request"), state: "done" },
        { label: t("정책 · 보호", "Policy check"), state: "done" },
        { label: t("서명 · 정산", "Sign & settle"), state: undelivered ? "warn" : "active" },
        { label: t("온체인 확인", "On-chain"), state: "pending" },
      ],
      note: undelivered
        ? t("서명은 마쳤으나 정산·응답 결과를 확인하지 못했습니다.", "Signed, but settlement and delivery are unconfirmed.")
        : t("서명을 마쳤으며 판매자 정산을 기다리는 중입니다.", "Signed and waiting for seller settlement."),
      noteTone: undelivered ? "bad" : "muted",
    };
  }

  if (entry.status === "blocked") {
    return {
      steps: [
        { label: t("402 수신", "402 request"), state: "done" },
        { label: t("정책 · 보호", "Policy check"), state: "blocked" },
        { label: t("서명 · 정산", "Sign & settle"), state: "pending" },
        { label: t("온체인 확인", "On-chain"), state: "pending" },
      ],
      note: reason || t("정책 검증 단계에서 결제를 차단했습니다.", "Blocked during policy check."),
      noteTone: "bad",
    };
  }

  // 확정 미출금·실패: expired | reverted | failed
  if (entry.status === "expired" || entry.status === "reverted" || entry.status === "failed") {
    const verifiedNonSettle = (entry.status === "expired" || entry.status === "reverted") && !!entry.checked;
    return {
      steps: [
        { label: t("402 수신", "402 request"), state: "done" },
        { label: t("정책 · 보호", "Policy check"), state: "done" },
        { label: t("서명 · 정산", "Sign & settle"), state: "blocked" },
        { label: t("온체인 확인", "On-chain"), state: verifiedNonSettle ? "done" : "pending" },
      ],
      note:
        reason ||
        (entry.status === "expired"
          ? t("블록해시가 만료되어 결제가 나가지 않았습니다.", "Blockhash expired — no funds moved.")
          : entry.status === "reverted"
            ? t("체인에서 실패하여 결제가 나가지 않았습니다.", "Reverted on-chain — no funds moved.")
            : t("서명·정산 단계에서 완료되지 못했습니다.", "Did not complete during signing or settlement.")),
      noteTone: "bad",
    };
  }

  // settle_failed — 판매자 보고만으로 미출금 단정 금지(온체인 확인 전)
  if (entry.status === "settle_failed") {
    return {
      steps: [
        { label: t("402 수신", "402 request"), state: "done" },
        { label: t("정책 · 보호", "Policy check"), state: "done" },
        { label: t("서명 · 정산", "Sign & settle"), state: "warn" },
        { label: t("온체인 확인", "On-chain"), state: "pending" },
      ],
      note: t("판매자가 정산 실패를 보고했으나 온체인 확인 전입니다 — 다시 내지 마십시오.", "Seller reported settlement failure, not yet confirmed on-chain — do not pay again."),
      noteTone: "bad",
    };
  }

  // unknown, 구버전 sent 등 미확정 상태
  return {
    steps: [
      { label: t("402 수신", "402 request"), state: "done" },
      { label: t("정책 · 보호", "Policy check"), state: "done" },
      { label: t("서명 · 정산", "Sign & settle"), state: "warn" },
      { label: t("온체인 확인", "On-chain"), state: "pending" },
    ],
    note: t("결제 결과를 아직 확인하지 못했습니다 — 온체인 확인 전에는 다시 내지 마십시오.", "Payment outcome is still unknown — check on-chain before paying again."),
    noteTone: "bad",
  };
}
