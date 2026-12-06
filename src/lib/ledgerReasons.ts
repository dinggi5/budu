// 차단·실패 사유 번역 — 구조화 코드(`reason:...`)와 기존 한/영 레거시 문장을 현재 UI 언어로 바꾼다.

import { t } from "./i18n";

/** 구조화된 차단 사유 코드(`reason:...`)와 기존에 저장된 한/영 레거시 문장을 현재 UI 언어로 변환한다.
 *  매칭되지 않는 임의 문자열(RPC 오류 등)은 원문 그대로 돌려준다. */
export function formatReason(raw: string): string {
  const s = raw.trim();
  if (!s) return "";
  if (s.startsWith("reason:")) {
    const formatted = formatReasonCode(s.slice("reason:".length));
    if (formatted) return formatted;
  }
  return translateLegacyReason(s);
}

function formatReasonCode(body: string): string | null {
  const sep = body.indexOf("|");
  const key = sep >= 0 ? body.slice(0, sep) : body;
  const rest = sep >= 0 ? body.slice(sep + 1) : "";
  const two = (): [string, string] | null => {
    const i = rest.indexOf("|");
    if (i <= 0 || i === rest.length - 1) return null;
    return [rest.slice(0, i), rest.slice(i + 1)];
  };
  switch (key) {
    case "limit.single": {
      const p = two();
      return p ? t(`단일 거래 한도(${p[0]} ${p[1]})를 초과했습니다`, `Over the per-payment limit (${p[0]} ${p[1]})`) : null;
    }
    case "limit.daily": {
      const p = two();
      return p ? t(`오늘 한도를 초과했습니다 — 남은 한도 ${p[0]} ${p[1]}`, `Over today's limit — ${p[0]} ${p[1]} left`) : null;
    }
    case "limit.unreadable_spend":
      return t(
        "오늘 쓴 금액 장부를 읽지 못해 결제를 막았습니다. 한도를 지킬 수 없어서입니다 — 내일(UTC) 새 장부로 풀리거나, 파일을 고치면 됩니다",
        "Couldn't read today's spending ledger, so the payment was blocked — the limits can't be enforced without it. It clears with a fresh ledger tomorrow (UTC), or once the file is fixed",
      );
    case "limit.unreadable_setting":
      return t(
        "설정에서 한도를 읽지 못해 결제를 막았습니다. 설정에서 한도를 다시 저장해 주십시오",
        "Payments are blocked because your limits couldn't be read. Save your limits again in Settings",
      );
    case "limit.app_lock":
      return t(
        "다른 Budu 가 같은 지갑을 쓰고 있지 않은지 확인하지 못해 결제를 막았습니다. ~/.budu/app.lock 을 만들 수 있는지(권한) 확인하고 앱을 다시 시작해 주십시오",
        "Payments are blocked because Budu couldn't confirm it's the only copy using this wallet. Check that ~/.budu/app.lock can be created (permissions), then restart the app",
      );
    case "precheck.limit.single": {
      const p = two();
      return p
        ? t(
            `승인 창 전 한도 검사 — 단일 거래 한도(${p[0]} ${p[1]})를 초과했습니다`,
            `Limit check before approval — Over the per-payment limit (${p[0]} ${p[1]})`,
          )
        : null;
    }
    case "precheck.limit.daily": {
      const p = two();
      return p
        ? t(
            `승인 창 전 한도 검사 — 오늘 한도를 초과했습니다 — 남은 한도 ${p[0]} ${p[1]}`,
            `Limit check before approval — Over today's limit — ${p[0]} ${p[1]} left`,
          )
        : null;
    }
    case "precheck.limit.unreadable_spend":
      return t(
        "승인 창 전 한도 검사 — 오늘 쓴 금액 장부를 읽지 못해 결제를 막았습니다. 한도를 지킬 수 없어서입니다 — 내일(UTC) 새 장부로 풀리거나, 파일을 고치면 됩니다",
        "Limit check before approval — Couldn't read today's spending ledger, so the payment was blocked — the limits can't be enforced without it. It clears with a fresh ledger tomorrow (UTC), or once the file is fixed",
      );
    case "precheck.limit.unreadable_setting":
      return t(
        "승인 창 전 한도 검사 — 설정에서 한도를 읽지 못해 결제를 막았습니다. 설정에서 한도를 다시 저장해 주십시오",
        "Limit check before approval — Payments are blocked because your limits couldn't be read. Save your limits again in Settings",
      );
    case "precheck.limit.invalid_amount":
      return t("승인 창 전 한도 검사 — 금액 형식이 올바르지 않습니다", "Limit check before approval — Invalid amount format");
    case "lock.emergency":
      return t("긴급 잠금 (x402 서명)", "Emergency lock (x402 signature)");
    case "precheck.legacy":
      return t(
        "승인 창 전 지갑 검사 — 이 지갑은 옛 형식(이더리움 주소)이라 결제할 수 없었어요 — 부두 앱의 시드 백업에서 단어를 적어 두고 ~/.budu/wallet.enc 를 wallet.enc.old 로 이름을 바꾼 뒤 앱을 다시 열어 그 단어로 가져오면 돼요",
        "Wallet check before approval — This wallet still uses the old format (an Ethereum address), so it couldn't pay — write down the words from Back up your words in the Budu app, rename ~/.budu/wallet.enc to wallet.enc.old, reopen the app, then import those words",
      );
    case "precheck.agent.bad_sig":
      return t(
        "승인 창 전 에이전트 검사 — 결제 요청의 에이전트 서명이 맞지 않습니다 — 누가 요청을 고쳤을 수 있어 처리하지 않았습니다. 아무것도 결제하지 않았습니다",
        "Agent check before approval — The payment request's agent signature doesn't match — it may have been altered, so it wasn't processed. Nothing was paid",
      );
    case "mandate.stale":
      return t(
        "AI 예산 밖 — AI 예산이 이 AI의 예전 키에 묶여 있습니다(다시 등록한 뒤 AI 예산을 다시 서명하지 않았습니다)",
        "Outside the mandate — the mandate is bound to this AI's previous key (it was re-registered without re-signing the mandate)",
      );
    case "mandate.expired":
      return t("AI 예산 밖 — AI 예산 기간이 끝났습니다", "Outside the mandate — the mandate has expired");
    case "mandate.seller":
      return t("AI 예산 밖 — AI 예산이 허용하지 않은 판매자입니다", "Outside the mandate — this seller isn't allowed by the mandate");
    case "mandate.budget":
      return rest
        ? t(`AI 예산 밖 — AI 예산을 넘습니다(남은 ${rest} USDC)`, `Outside the mandate — it's over the mandate budget (${rest} USDC left)`)
        : null;
    case "mandate.daily":
      return rest
        ? t(`AI 예산 밖 — AI 예산의 오늘 한도를 넘습니다(남은 ${rest} USDC)`, `Outside the mandate — it's over the mandate's daily limit (${rest} USDC left today)`)
        : null;
    case "mandate.usage_unreadable":
      return t(
        "AI 예산 밖 — 내역을 못 읽어 AI 예산 사용액을 셀 수 없습니다(AI 예산을 끝내고 새로 주면 다시 셉니다)",
        "Outside the mandate — the history couldn't be read, so the mandate's spending can't be counted (end it and give a new one to start over)",
      );
    case "mandate.archive_damaged":
      return rest
        ? t(
            `AI 예산 밖 — 보관 파일(${rest})에 손상된 줄이 있어 사용액을 확정할 수 없습니다 — 원본을 보존한 채 영수증·서명 기록으로 확인해 복구하기 전까지 결제를 막습니다`,
            `Outside the mandate — the history archive (${rest}) has a damaged line so spending can't be verified — keep the original file and restore from verified receipts before resuming`,
          )
        : null;
    default:
      return null;
  }
}

/** 구조화 코드 도입 이전에 한국어·영어 문장 그대로 저장된 차단·실패 사유를 현재 언어로 변환한다. */
function translateLegacyReason(raw: string): string {
  // 1) 접두어 분리
  const prefixes: [string, string, string][] = [
    ["승인 창 전 한도 검사 — ", "Limit check before approval — ", "precheck.limit"],
    ["승인 창 전 지갑 검사 — ", "Wallet check before approval — ", "precheck.legacy"],
    ["승인 창 전 에이전트 검사 — ", "Agent check before approval — ", "precheck.agent"],
    ["AI 예산 밖 — ", "Outside the mandate — ", "mandate"],
  ];
  let prefixKind = "";
  let body = raw;
  for (const [ko, en, kind] of prefixes) {
    if (raw.startsWith(ko)) {
      prefixKind = kind;
      body = raw.slice(ko.length);
      break;
    }
    if (raw.startsWith(en)) {
      prefixKind = kind;
      body = raw.slice(en.length);
      break;
    }
  }
  const clean = body.replace(/[. ]+$/, "");
  const pre = prefixKind === "precheck.limit";

  let m: RegExpExecArray | null;
  if ((m = /^단일 거래 한도\((.+?) ([^)\s]+)\)를 초과했습니다$/.exec(clean)) || (m = /^Over the per-payment limit \((.+?) ([^)\s]+)\)$/.exec(clean))) {
    return formatReasonCode(`${pre ? "precheck.limit" : "limit"}.single|${m[1]}|${m[2]}`)!;
  }
  if ((m = /^오늘 한도를 초과했습니다 — 남은 한도 (.+?) ([^\s]+)$/.exec(clean)) || (m = /^Over today's limit — (.+?) ([^\s]+) left$/.exec(clean))) {
    return formatReasonCode(`${pre ? "precheck.limit" : "limit"}.daily|${m[1]}|${m[2]}`)!;
  }
  if (clean.startsWith("오늘 쓴 금액 장부를 읽지 못해 결제를 막았습니다") || clean.startsWith("Couldn't read today's spending ledger, so the payment was blocked")) {
    return formatReasonCode(`${pre ? "precheck.limit" : "limit"}.unreadable_spend`)!;
  }
  if (clean.startsWith("설정에서 한도를 읽지 못해 결제를 막았습니다") || clean.startsWith("Payments are blocked because your limits couldn't be read")) {
    return formatReasonCode(`${pre ? "precheck.limit" : "limit"}.unreadable_setting`)!;
  }
  if (clean.startsWith("다른 Budu 가 같은 지갑을 쓰고 있지 않은지") || clean.startsWith("Payments are blocked because Budu couldn't confirm")) {
    return formatReasonCode("limit.app_lock")!;
  }
  if (clean === "긴급 잠금 (x402 서명)" || clean === "Emergency lock (x402 signature)") {
    return formatReasonCode("lock.emergency")!;
  }
  if (clean.startsWith("이 지갑은 옛 형식(이더리움 주소)") || clean.startsWith("This wallet still uses the old format (an Ethereum address)")) {
    return formatReasonCode("precheck.legacy")!;
  }
  if (clean.startsWith("결제 요청의 에이전트 서명이 맞지 않습니다") || clean.startsWith("The payment request's agent signature doesn't match")) {
    return formatReasonCode("precheck.agent.bad_sig")!;
  }
  if (clean.startsWith("AI 예산이 이 AI의 예전 키에 묶여 있습니다") || clean.startsWith("the mandate is bound to this AI's previous key")) {
    return formatReasonCode("mandate.stale")!;
  }
  if (clean === "AI 예산 기간이 끝났습니다" || clean === "the mandate has expired") {
    return formatReasonCode("mandate.expired")!;
  }
  if (clean === "AI 예산이 허용하지 않은 판매자입니다" || clean === "this seller isn't allowed by the mandate") {
    return formatReasonCode("mandate.seller")!;
  }
  if ((m = /^AI 예산을 넘습니다\(남은 (.+?) USDC\)$/.exec(clean)) || (m = /^it's over the mandate budget \((.+?) USDC left\)$/.exec(clean))) {
    return formatReasonCode(`mandate.budget|${m[1]}`)!;
  }
  if ((m = /^AI 예산의 오늘 한도를 넘습니다\(남은 (.+?) USDC\)$/.exec(clean)) || (m = /^it's over the mandate's daily limit \((.+?) USDC left today\)$/.exec(clean))) {
    return formatReasonCode(`mandate.daily|${m[1]}`)!;
  }
  if (clean.startsWith("내역을 못 읽어 AI 예산 사용액을 셀 수 없습니다") || clean.startsWith("the history couldn't be read, so the mandate's spending can't be counted")) {
    return formatReasonCode("mandate.usage_unreadable")!;
  }
  if ((m = /^보관 파일\((.+)\)에 깨진 줄이 있습니다/.exec(clean)) || (m = /^the history archive \((.+)\) has a damaged line/.exec(clean))) {
    return formatReasonCode(`mandate.archive_damaged|${m[1]}`)!;
  }
  if (clean === "비밀번호가 올바르지 않습니다" || clean === "That password isn't right") {
    return t("비밀번호가 올바르지 않습니다", "That password isn't right");
  }
  if (clean === "사용자가 거부함" || clean === "사용자가 거부했습니다" || clean === "Rejected by the user") {
    return t("사용자가 거부했습니다", "Rejected by the user");
  }
  return raw;
}

const REASON_PREFIXES = [
  "승인 창 전 한도 검사 — ",
  "승인 창 전 지갑 검사 — ",
  "승인 창 전 에이전트 검사 — ",
  "AI 예산 밖 — ",
  "Limit check before approval — ",
  "Wallet check before approval — ",
  "Agent check before approval — ",
  "Outside the mandate — ",
];

/** 사유의 카테고리 앞머리(«승인 창 전 한도 검사 — » 등)만 뗀 짧은 꼴 — 줄 미리보기용. 전체는 상세에. */
export function shortReason(s: string): string {
  for (const p of REASON_PREFIXES) {
    if (s.startsWith(p)) return s.slice(p.length);
  }
  return s;
}
