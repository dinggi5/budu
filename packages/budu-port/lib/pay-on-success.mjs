// 부두 게이트웨이 성공 후 정산(Pay-on-Success) 정책 · 스키마 검증 · 업스트림 마감 시간 가드.
//
// 적용 범위: `budu-port` 및 향후 부두 x402 게이트웨이 전용 보장.
// 원칙:
//   1) x402 결제 서명 사전 검증(`verify`) → 업스트림 호출·응답 검증 → 성공 확인 뒤에만 `facilitator.settle()` 실행.
//   2) 단순 `"error"` 부분 문자열 포함 여부로 실패 판정하지 않는다(정상 데이터에 `"error"` 문구가 들어가도 무료 우회 불가).
//      오직 HTTP 2xx + JSON 객체 + 명시적 최상위 에러 필드 부재 + 엔드포인트 스키마 유효성으로만 판정한다.
//   3) Solana blockhash 만료 전에 안전하게 정산되도록 업스트림 전체 대기 시간을 8~10초 이내로 엄격 제한한다.

import { ROUTE_DEADLINE_MS } from "./config.mjs";
import { isValidCalendarDate, parseKstMs } from "./time.mjs";

export const PAY_ON_SUCCESS_POLICY = "budu-gateway-pay-on-success-v1";
export const PAY_ON_SUCCESS_HEADER = "X-Budu-Pay-On-Success";

const EXPLICIT_ERROR_CODE_RE = /^(UPSTREAM_|ERR_|ERROR$|TIMEOUT|INTERNAL_|FACILITATOR_)/i;
const ISO_DATE_RE = /^(\d{4})-(\d{2})-(\d{2})$/;
const HHMM_RE = /^([01]\d|2[0-3]):[0-5]\d$/;

/** 업스트림 마감 시간(8~10초) 초과 전용 오류. */
export class UpstreamTimeoutError extends Error {
  constructor(deadlineMs) {
    super(`업스트림 응답이 제한 시간(${deadlineMs}ms)을 초과했습니다.`);
    this.name = "UpstreamTimeoutError";
    this.code = "UPSTREAM_TIMEOUT";
    this.deadlineMs = deadlineMs;
  }
}

/**
 * 업스트림 호출에 엄격한 마감 시간(기본 9.5초, Solana blockhash 만료 전 정산 보장)을 적용한다.
 * 부모 요청이 취소되거나 마감 시간을 넘기면 즉시 child AbortSignal 을 취소해 업스트림 소켓을 정리한다.
 */
export async function withUpstreamDeadline(fn, parentSignal = null, deadlineMs = ROUTE_DEADLINE_MS) {
  const ac = new AbortController();
  const onParentAbort = () => ac.abort(parentSignal.reason ?? new Error("client_aborted"));
  if (parentSignal) {
    if (parentSignal.aborted) {
      ac.abort(parentSignal.reason ?? new Error("client_aborted"));
    } else {
      parentSignal.addEventListener("abort", onParentAbort, { once: true });
    }
  }
  const deadlineAt = performance.now() + deadlineMs;
  let timedOut = false;
  let timer = null;
  const timeoutPromise = new Promise((_, reject) => {
    timer = setTimeout(() => {
      timedOut = true;
      const err = new UpstreamTimeoutError(deadlineMs);
      ac.abort(err);
      reject(err);
    }, deadlineMs);
  });
  try {
    const result = await Promise.race([Promise.resolve().then(() => fn(ac.signal)), timeoutPromise]);
    if (performance.now() > deadlineAt) {
      const err = new UpstreamTimeoutError(deadlineMs);
      if (!ac.signal.aborted) ac.abort(err);
      throw err;
    }
    return result;
  } catch (err) {
    if (!ac.signal.aborted) ac.abort(err);
    if ((timedOut || performance.now() > deadlineAt) && !(err instanceof UpstreamTimeoutError)) {
      throw new UpstreamTimeoutError(deadlineMs);
    }
    throw err;
  } finally {
    if (timer !== null) clearTimeout(timer);
    parentSignal?.removeEventListener("abort", onParentAbort);
  }
}

function isPlainObject(v) {
  return v != null && typeof v === "object" && !Array.isArray(v);
}

function isNonEmptyString(v) {
  return typeof v === "string" && v.trim().length > 0;
}

/**
 * 명시적 에러 필드 존재 여부 검사.
 * 단순 문자열 `"error"` 검색은 정상 데이터 본문으로 무료 우회될 수 있으므로 사용하지 않는다.
 */
export function hasExplicitErrorField(obj) {
  if (!isPlainObject(obj)) return true;
  if ("error" in obj && obj.error != null && obj.error !== "" && obj.error !== false) {
    return true;
  }
  if (obj.ok === false || obj.success === false) {
    return true;
  }
  if (typeof obj.status === "string") {
    const st = obj.status.trim().toLowerCase();
    if (st === "error" || st === "failed" || st === "fail") return true;
  }
  if (typeof obj.code === "string" && EXPLICIT_ERROR_CODE_RE.test(obj.code.trim())) {
    return true;
  }
  return false;
}

const WAVE_METRIC_KEYS = ["wave_height_m", "wind_dir_deg", "wind_speed_ms", "water_temp_c", "pressure_hpa"];

function hasWaveMeasurement(st) {
  return WAVE_METRIC_KEYS.some((k) => typeof st[k] === "number" && Number.isFinite(st[k]));
}

function validateWaveSchema(obj) {
  if (!isPlainObject(obj) || hasExplicitErrorField(obj)) return false;
  if (!isNonEmptyString(obj.source)) return false;
  if (!Array.isArray(obj.stations) || obj.stations.length === 0) return false;
  return obj.stations.every(
    (st) => isPlainObject(st) && isNonEmptyString(st.id) && isNonEmptyString(st.name) && hasWaveMeasurement(st),
  );
}

function validateTideSchema(obj) {
  if (!isPlainObject(obj) || hasExplicitErrorField(obj)) return false;
  if (!isNonEmptyString(obj.source)) return false;
  if (typeof obj.date !== "string") return false;
  const dm = obj.date.match(ISO_DATE_RE);
  if (!dm || !isValidCalendarDate(Number(dm[1]), Number(dm[2]), Number(dm[3]))) return false;
  if (!Array.isArray(obj.events) || obj.events.length === 0) return false;
  return obj.events.every(
    (ev) =>
      isPlainObject(ev) &&
      (ev.type === "high" || ev.type === "low") &&
      typeof ev.time === "string" &&
      HHMM_RE.test(ev.time.trim()) &&
      typeof ev.height_cm === "number" &&
      Number.isFinite(ev.height_cm),
  );
}

function validateCongestionSchema(obj) {
  if (!isPlainObject(obj) || hasExplicitErrorField(obj)) return false;
  if (!isNonEmptyString(obj.source)) return false;
  if (!Array.isArray(obj.terminals)) return false;
  if (obj.source === "sample") {
    return obj.terminals.length > 0 && obj.terminals.every((t) => isPlainObject(t) && isNonEmptyString(t.name));
  }
  return (
    isPlainObject(obj.summary) &&
    typeof obj.summary.fetched_vessels === "number" &&
    Number.isFinite(obj.summary.fetched_vessels) &&
    Array.isArray(obj.anchorages)
  );
}

const RISK_LEVELS = new Set(["low", "moderate", "high", "unknown"]);
const OFFICIAL_SOURCE_BY_KIND = Object.freeze({ wave: "kma", tide: "khoa", congestion: "mof" });
const OFFICIAL_SOURCE_IDS = new Set(Object.values(OFFICIAL_SOURCE_BY_KIND));

function validateAttributionItem(a) {
  if (!isPlainObject(a) || !isNonEmptyString(a.id) || !isNonEmptyString(a.agency) || !isNonEmptyString(a.notice)) {
    return false;
  }
  if (OFFICIAL_SOURCE_IDS.has(a.id) && !isNonEmptyString(a.source_url)) return false;
  return true;
}

function expectedAttributionId(kind, source) {
  const s = String(source ?? "").trim().toLowerCase();
  return s === OFFICIAL_SOURCE_BY_KIND[kind] ? s : `sample:${kind}`;
}

function validateAttributionList(list, requiredEntries = null) {
  if (!Array.isArray(list) || list.length === 0 || !list.every(validateAttributionItem)) return false;
  if (!requiredEntries) return true;
  const ids = new Set(list.map((a) => a.id));
  return requiredEntries.every(({ kind, source }) => ids.has(expectedAttributionId(kind, source)));
}

function validateTideMoment(ev, expectedType = null) {
  if (ev === null) return true;
  if (!isPlainObject(ev)) return false;
  if (expectedType ? ev.type !== expectedType : ev.type !== "high" && ev.type !== "low") return false;
  if (typeof ev.time_kst !== "string" || !HHMM_RE.test(ev.time_kst.trim())) return false;
  if (typeof ev.date_kst !== "string") return false;
  const dm = ev.date_kst.trim().match(ISO_DATE_RE);
  if (!dm || !isValidCalendarDate(Number(dm[1]), Number(dm[2]), Number(dm[3]))) return false;
  if (typeof ev.time_iso !== "string" || parseKstMs(ev.time_iso) == null) return false;
  return typeof ev.minutes_until === "number" && Number.isFinite(ev.minutes_until) && ev.minutes_until >= 1;
}

function validateBriefSchema(obj) {
  if (!isPlainObject(obj) || hasExplicitErrorField(obj)) return false;
  if (!isNonEmptyString(obj.port)) return false;
  if (
    !validateWaveSchema(obj.wave) ||
    !validateTideSchema(obj.tide) ||
    !validateCongestionSchema(obj.congestion)
  ) {
    return false;
  }
  const adv = obj.advisory;
  if (!isPlainObject(adv)) return false;
  if (typeof adv.has_sample !== "boolean" || !isNonEmptyString(adv.overall_summary)) return false;
  const anySubSample =
    obj.wave.source === "sample" || obj.tide.source === "sample" || obj.congestion.source === "sample";
  if (adv.has_sample !== anySubSample) return false;
  if (!isPlainObject(adv.weather_risk) || !RISK_LEVELS.has(adv.weather_risk.level) || !isNonEmptyString(adv.weather_risk.summary)) {
    return false;
  }
  if (
    !isPlainObject(adv.next_tide) ||
    !isNonEmptyString(adv.next_tide.summary) ||
    !validateTideMoment(adv.next_tide.next_event) ||
    !validateTideMoment(adv.next_tide.next_high, "high") ||
    !validateTideMoment(adv.next_tide.next_low, "low")
  ) {
    return false;
  }
  if (
    !isPlainObject(adv.congestion_assessment) ||
    !RISK_LEVELS.has(adv.congestion_assessment.level) ||
    !isNonEmptyString(adv.congestion_assessment.summary)
  ) {
    return false;
  }
  if (
    !isPlainObject(adv.demurrage_risk) ||
    !RISK_LEVELS.has(adv.demurrage_risk.level) ||
    typeof adv.demurrage_risk.is_sample !== "boolean" ||
    adv.demurrage_risk.is_sample !== adv.has_sample ||
    !Array.isArray(adv.demurrage_risk.factors) ||
    !isNonEmptyString(adv.demurrage_risk.recommendation) ||
    !isNonEmptyString(adv.demurrage_risk.summary)
  ) {
    return false;
  }
  return validateAttributionList(obj.attribution, [
    { kind: "wave", source: obj.wave.source },
    { kind: "tide", source: obj.tide.source },
    { kind: "congestion", source: obj.congestion.source },
  ]);
}

const ROUTE_VALIDATORS = {
  "/wave": validateWaveSchema,
  "/tide": validateTideSchema,
  "/congestion": validateCongestionSchema,
  "/busan-arrival-brief": validateBriefSchema,
};

/**
 * 유료 응답이 정산(`facilitator.settle`) 자격이 있는지 엄격하게 검증한다.
 * - HTTP 2xx(실제 JSON 엔드포인트는 200)
 * - Content-Type: application/json
 * - 비어 있지 않은 유효 JSON 객체
 * - 최상위 명시적 에러 필드 부재
 * - 경로별 필수 스키마 충족
 */
export function validatePaidResponse(paidPath, statusCode, contentType, rawBodyOrObj) {
  if (typeof statusCode !== "number" || statusCode < 200 || statusCode >= 300 || statusCode === 204) {
    return {
      ok: false,
      reason: "non_2xx_response",
      message: "HTTP 2xx 성공 응답이 아니어서 정산을 취소했습니다.",
    };
  }
  const mediaType = String(contentType ?? "").split(";")[0].trim().toLowerCase();
  if (mediaType && mediaType !== "application/json") {
    return {
      ok: false,
      reason: "non_json_content_type",
      message: "JSON 응답이 아니어서 정산을 취소했습니다.",
    };
  }

  let parsed;
  if (typeof rawBodyOrObj === "string" || Buffer.isBuffer(rawBodyOrObj) || rawBodyOrObj instanceof Uint8Array) {
    const buf = Buffer.isBuffer(rawBodyOrObj) ? rawBodyOrObj : Buffer.from(rawBodyOrObj);
    if (buf.length === 0) {
      return {
        ok: false,
        reason: "empty_response_body",
        message: "응답 본문이 비어 있어 정산을 취소했습니다.",
      };
    }
    try {
      parsed = JSON.parse(buf.toString("utf8"));
    } catch {
      return {
        ok: false,
        reason: "invalid_json_body",
        message: "응답 JSON 형식이 손상되어 정산을 취소했습니다.",
      };
    }
  } else {
    parsed = rawBodyOrObj;
  }

  if (!isPlainObject(parsed)) {
    return {
      ok: false,
      reason: "invalid_response_shape",
      message: "응답 본문이 JSON 객체가 아니어서 정산을 취소했습니다.",
    };
  }

  if (hasExplicitErrorField(parsed)) {
    return {
      ok: false,
      reason: "explicit_error_payload",
      message: "응답에 명시적 오류 필드가 포함되어 정산을 취소했습니다.",
    };
  }

  const checkSchema = ROUTE_VALIDATORS[paidPath];
  if (checkSchema && !checkSchema(parsed)) {
    return {
      ok: false,
      reason: "invalid_response_schema",
      message: "응답 스키마 검증을 통과하지 못해 정산을 취소했습니다.",
    };
  }

  return { ok: true, parsed };
}

/** 업스트림 장애·타임아웃·스키마 실패 시 구매자에게 반환하는 0원 미정산 안내 본문. */
export function buildUnsettledErrorBody(userMessage, code = "UPSTREAM_UNAVAILABLE") {
  return {
    error: userMessage,
    code,
    settled: false,
    charged_usdc: "0",
    pay_on_success: {
      policy: PAY_ON_SUCCESS_POLICY,
      settlement_status: "not_settled",
      charged_usdc: "0",
    },
  };
}
