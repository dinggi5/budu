// 부산항 가공 입항 브리핑(advisory · 입항 지연·체선 리스크 등급) 및 공공기관 공식 출처(attribution) 생성기.

import { attachSourceAudit, readSourceAudit } from "./meta-receipt.mjs";
import { parseKstMs } from "./time.mjs";
import { attachUpstreamExpiresAt, readUpstreamExpiresAt } from "./upstream-cache.mjs";

const ISO_DATE_RE = /^\d{4}-\d{2}-\d{2}$/;
const HHMM_RE = /^([01]\d|2[0-3]):([0-5]\d)$/;

/** 3개 공공기관 공식 출처 및 공공누리 제1유형(출처표시 · 원천 링크 포함) 표준 고지. */
export const OFFICIAL_ATTRIBUTIONS = Object.freeze({
  kma: Object.freeze({
    id: "kma",
    agency: "기상청",
    dataset: "기상청 API허브 해양관측(sea_obs)",
    license: "기상청 API허브 이용약관 (출처표시)",
    source_url: "https://apihub.kma.go.kr/",
    notice: "본 자료는 기상청 API허브(https://apihub.kma.go.kr/) 해양관측 자료를 활용하여 작성되었습니다.",
  }),
  khoa: Object.freeze({
    id: "khoa",
    agency: "해양수산부 국립해양조사원",
    dataset: "조석예보(고·저조, 공공데이터포털 15156018)",
    license: "공공누리 제1유형 (출처표시 · 상업적 이용 및 변경 가능)",
    license_url: "https://www.kogl.or.kr/info/licenseType1.do",
    source_url: "https://www.data.go.kr/data/15156018/openapi.do",
    notice:
      "본 저작물은 해양수산부 국립해양조사원에서 작성하여 공공누리 제1유형(https://www.kogl.or.kr/info/licenseType1.do)으로 개방한 조석예보(고·저조)를 이용하였으며, 해당 저작물은 공공데이터포털(https://www.data.go.kr/data/15156018/openapi.do)에서 무료로 다운받으실 수 있습니다.",
  }),
  mof: Object.freeze({
    id: "mof",
    agency: "해양수산부",
    dataset: "선박운항정보(Port-MIS, 공공데이터포털 15006353)",
    license: "공공데이터포털 이용허락범위 제한 없음 (출처표시)",
    source_url: "https://www.data.go.kr/data/15006353/openapi.do",
    notice:
      "본 자료는 해양수산부 선박운항정보(Port-MIS, https://www.data.go.kr/data/15006353/openapi.do)를 활용하여 부두 게이트웨이가 자체 집계·가공하였습니다.",
  }),
});

const SAMPLE_LABELS = Object.freeze({
  wave: "부산 인근 파고·풍속 시연 샘플",
  tide: "부산항 조석예보 시연 샘플",
  congestion: "부산항 혼잡 현황 시연 샘플",
});

/** 원천 목록([{ kind, source }])에서 공식 기관 출처·공공누리 고지 배열을 생성한다. 샘플은 기관 실데이터로 표기하지 않는다. */
export function buildAttributions(entries) {
  const out = [];
  const seen = new Set();
  for (const { kind, source } of entries ?? []) {
    const src = String(source ?? "").trim().toLowerCase();
    if (src in OFFICIAL_ATTRIBUTIONS) {
      if (seen.has(src)) continue;
      seen.add(src);
      out.push({ ...OFFICIAL_ATTRIBUTIONS[src] });
    } else {
      const sampleId = `sample:${kind || "data"}`;
      if (seen.has(sampleId)) continue;
      seen.add(sampleId);
      out.push({
        id: sampleId,
        agency: "Budu Port (시연 샘플)",
        dataset: SAMPLE_LABELS[kind] ?? "부산항 시연 샘플 데이터",
        license: "시연용 샘플 데이터",
        notice: "공공 API 인증키가 설정되지 않아 반환된 시연용 샘플이며, 실제 공공기관 관측값이 아닙니다.",
      });
    }
  }
  return out;
}

/** 응답 객체에 최상위 `attribution` 배열을 부착하되 비열거 `sourceAudit`·만료 시각 심볼을 그대로 보존한다. */
export function attachAttribution(data, kind) {
  if (!data || typeof data !== "object" || Array.isArray(data)) return data;
  const audit = readSourceAudit(data);
  const exp = readUpstreamExpiresAt(data);
  const out = {
    ...data,
    attribution: buildAttributions([{ kind, source: data.source }]),
  };
  if (audit) attachSourceAudit(out, audit);
  if (exp != null) attachUpstreamExpiresAt(out, exp);
  return out;
}

const LEVEL_LABELS = Object.freeze({
  low: "낮음",
  moderate: "주의",
  high: "높음",
  unknown: "확인 불가",
});

function assessWeather(wave) {
  const stations = Array.isArray(wave?.stations) ? wave.stations : [];
  let maxWave = null;
  let maxWind = null;
  for (const st of stations) {
    if (typeof st?.wave_height_m === "number" && Number.isFinite(st.wave_height_m)) {
      maxWave = maxWave == null ? st.wave_height_m : Math.max(maxWave, st.wave_height_m);
    }
    if (typeof st?.wind_speed_ms === "number" && Number.isFinite(st.wind_speed_ms)) {
      maxWind = maxWind == null ? st.wind_speed_ms : Math.max(maxWind, st.wind_speed_ms);
    }
  }
  if (maxWave == null && maxWind == null) {
    return {
      level: "unknown",
      label: LEVEL_LABELS.unknown,
      max_wave_height_m: null,
      max_wind_speed_ms: null,
      summary: "유효한 파고·풍속 관측값이 없어 해상 기상 위험등급을 판정할 수 없습니다.",
    };
  }
  let level;
  if ((maxWave != null && maxWave >= 2.5) || (maxWind != null && maxWind >= 14.0)) {
    level = "high";
  } else if ((maxWave != null && maxWave >= 1.5) || (maxWind != null && maxWind >= 9.0)) {
    level = "moderate";
  } else if (maxWave == null || maxWind == null) {
    level = "unknown";
  } else {
    level = "low";
  }
  const parts = [];
  if (maxWave != null) parts.push(`최대 파고 ${maxWave.toFixed(1)}m`);
  if (maxWind != null) parts.push(`최대 풍속 ${maxWind.toFixed(1)}m/s`);
  const missing = maxWave == null ? "파고" : maxWind == null ? "풍속" : "";
  const guidance =
    level === "high"
      ? "도선·접안 지연 가능성 높음"
      : level === "moderate"
        ? "외항 정박·접안 시 기상 추이 주시 필요"
        : level === "unknown"
          ? `${missing} 관측값이 누락되어 양호 여부를 단정할 수 없음`
          : "입항·접안 기상 여건 양호";
  return {
    level,
    label: LEVEL_LABELS[level],
    max_wave_height_m: maxWave,
    max_wind_speed_ms: maxWind,
    summary: `${parts.join(", ")} — 기상 위험 ${LEVEL_LABELS[level]} (${guidance}).`,
  };
}

function collectUpcomingTides(tideObj, nowMs, out) {
  const dateStr = typeof tideObj?.date === "string" && ISO_DATE_RE.test(tideObj.date.trim()) ? tideObj.date.trim() : null;
  const events = Array.isArray(tideObj?.events) ? tideObj.events : [];
  if (!dateStr || events.length === 0) return false;
  for (const ev of events) {
    if (ev?.type !== "high" && ev?.type !== "low") continue;
    const tStr = typeof ev.time === "string" ? ev.time.trim() : "";
    if (!HHMM_RE.test(tStr)) continue;
    const timeIso = `${dateStr}T${tStr}:00+09:00`;
    const evMs = parseKstMs(timeIso);
    if (evMs == null || evMs <= nowMs) continue;
    const mins = Math.max(1, Math.ceil((evMs - nowMs) / 60_000));
    out.push({
      type: ev.type,
      label: ev.type === "high" ? "만조" : "간조",
      date_kst: dateStr,
      time_kst: tStr,
      time_iso: timeIso,
      height_cm: typeof ev.height_cm === "number" && Number.isFinite(ev.height_cm) ? ev.height_cm : null,
      minutes_until: mins,
      _ms: evMs,
    });
  }
  return true;
}

function assessNextTide(tide, nowMs, nextDayTide = null) {
  const upcoming = [];
  const hasToday = collectUpcomingTides(tide, nowMs, upcoming);
  const hasNextDay = nextDayTide ? collectUpcomingTides(nextDayTide, nowMs, upcoming) : false;
  if (!hasToday && !hasNextDay) {
    return {
      next_event: null,
      next_high: null,
      next_low: null,
      summary: "조석 예보 시각 정보가 없어 다음 만조·간조까지 남은 시간을 계산할 수 없습니다.",
    };
  }
  upcoming.sort((a, b) => a._ms - b._ms);
  const strip = (item) => {
    if (!item) return null;
    const { _ms, ...rest } = item;
    return rest;
  };
  const nextEvent = strip(upcoming[0] ?? null);
  const nextHigh = strip(upcoming.find((x) => x.type === "high") ?? null);
  const nextLow = strip(upcoming.find((x) => x.type === "low") ?? null);

  if (!nextEvent) {
    const baseDate = typeof tide?.date === "string" ? tide.date.trim() : "";
    return {
      next_event: null,
      next_high: null,
      next_low: null,
      summary: `${baseDate || "당일"} 기준 남은 만조·간조 예보가 종료되었습니다(익일 예보 참고).`,
    };
  }
  const hrs = Math.floor(nextEvent.minutes_until / 60);
  const remMins = nextEvent.minutes_until % 60;
  const remainText = hrs > 0 ? (remMins > 0 ? `${hrs}시간 ${remMins}분` : `${hrs}시간`) : `${remMins}분`;
  const hText = nextEvent.height_cm != null ? ` (조위 ${nextEvent.height_cm}cm)` : "";
  const dayPrefix = tide?.date && nextEvent.date_kst !== tide.date.trim() ? `${nextEvent.date_kst} ` : "";
  return {
    next_event: nextEvent,
    next_high: nextHigh,
    next_low: nextLow,
    summary: `다음 ${nextEvent.label}까지 약 ${remainText} 남음 (${dayPrefix}${nextEvent.time_kst} KST${hText}).`,
  };
}

function assessCongestion(congestion) {
  const isSample = congestion?.source === "sample";
  if (isSample) {
    const terms = Array.isArray(congestion?.terminals) ? congestion.terminals : [];
    const totalWaiting = terms.reduce((s, x) => s + (Number.isFinite(x?.waiting_vessels) ? x.waiting_vessels : 0), 0);
    const maxWait = terms.reduce((m, x) => Math.max(m, Number.isFinite(x?.est_wait_hours) ? x.est_wait_hours : 0), 0);
    const busiest = [...terms].sort((a, b) => (b?.waiting_vessels ?? 0) - (a?.waiting_vessels ?? 0))[0]?.name ?? null;
    const level = totalWaiting >= 10 || maxWait >= 8 ? "high" : totalWaiting >= 4 || maxWait >= 4 ? "moderate" : "low";
    return {
      level,
      label: LEVEL_LABELS[level],
      anchorage_vessels: totalWaiting,
      in_port_vessels: null,
      scheduled_arrivals: null,
      busiest_terminal: busiest,
      truncated: false,
      is_sample: true,
      summary: `시연 샘플 기준 대기 선박 ${totalWaiting}척(최대 예상 대기 ${maxWait}시간) — 혼잡 ${LEVEL_LABELS[level]} (실데이터 아님).`,
    };
  }
  const s = congestion?.summary;
  const truncated = Boolean(s?.truncated ?? congestion?.truncated);
  const anchorage = typeof s?.anchorage_vessels === "number" && Number.isFinite(s.anchorage_vessels) ? s.anchorage_vessels : null;
  const inPort = typeof s?.in_port_vessels === "number" && Number.isFinite(s.in_port_vessels) ? s.in_port_vessels : null;
  const scheduled = typeof s?.scheduled_arrivals === "number" && Number.isFinite(s.scheduled_arrivals) ? s.scheduled_arrivals : null;
  const unclassified = typeof s?.unclassified_vessels === "number" && Number.isFinite(s.unclassified_vessels) ? s.unclassified_vessels : 0;
  const terms = Array.isArray(congestion?.terminals) ? congestion.terminals : [];
  const busiest = terms[0]?.name ?? null;
  if (anchorage == null && inPort == null) {
    return {
      level: "unknown",
      label: LEVEL_LABELS.unknown,
      anchorage_vessels: null,
      in_port_vessels: null,
      scheduled_arrivals: scheduled,
      busiest_terminal: busiest,
      truncated,
      is_sample: false,
      summary: "항만 정박지·재항 선박 집계 수치가 누락되어 혼잡도를 판정할 수 없습니다.",
    };
  }
  const unclassifiedUncertain =
    unclassified > 0 && ((anchorage != null && anchorage + unclassified >= 4) || (inPort != null && inPort + unclassified >= 25));
  const unclassifiedHigh =
    unclassified > 0 && ((anchorage != null && anchorage + unclassified >= 10) || (inPort != null && inPort + unclassified >= 60));
  let level;
  if ((anchorage != null && anchorage >= 10) || (inPort != null && inPort >= 60)) level = "high";
  else if ((anchorage != null && anchorage >= 4) || (inPort != null && inPort >= 25)) level = "moderate";
  else if (anchorage == null || inPort == null || truncated || unclassifiedUncertain) level = "unknown";
  else level = "low";
  const countParts = [];
  if (anchorage != null) countParts.push(`정박지 ${anchorage}척`);
  if (inPort != null) countParts.push(`재항 ${inPort}척`);
  if (scheduled != null) countParts.push(`입항 예정 ${scheduled}척`);
  if (unclassified > 0 && (unclassifiedHigh || (level === "unknown" && unclassifiedUncertain))) countParts.push(`미분류 ${unclassified}척`);
  const topNote = busiest ? ` · 최다 재항 ${busiest}` : "";
  const mayBeHigher = level === "moderate" && unclassifiedHigh;
  const extraNote = truncated && level === "unknown"
    ? " (Port-MIS 조회가 일부 절단되어 혼잡 낮음을 단정할 수 없음)"
    : truncated ? " (Port-MIS 일부 절단 — 실제 혼잡이 더 높을 수 있음)"
      : mayBeHigher ? ` (미분류 ${unclassified}척 포함 시 혼잡 높음 가능)`
        : anchorage == null || inPort == null ? " (일부 집계 항목 누락)" : "";
  return {
    level, label: LEVEL_LABELS[level], anchorage_vessels: anchorage, in_port_vessels: inPort,
    scheduled_arrivals: scheduled, busiest_terminal: busiest, truncated, may_be_higher: mayBeHigher,
    is_sample: false,
    summary: `${countParts.join(" · ")}${topNote} — 혼잡 ${LEVEL_LABELS[level]}${extraNote}.`,
  };
}

function assessDemurrage(weather, tide, congestion, hasSample) {
  const factors = [];
  if (weather.level === "high") factors.push("고파고·강풍으로 도선 및 접안 지연 위험 높음");
  else if (weather.level === "moderate") factors.push("파고·풍속 주의 구간으로 접안 속도 저하 가능");
  else if (weather.level === "unknown") factors.push("파고·풍속 관측값이 없어 해상 기상 위험을 확인하지 못함");

  if (congestion.level === "high") factors.push("정박지·터미널 재항 선박 밀집으로 선석 대기 위험 높음");
  else if (congestion.level === "moderate") factors.push("정박지·터미널 혼잡 주의 구간");
  else if (congestion.level === "unknown") {
    factors.push(congestion.truncated ? "Port-MIS 결과가 일부 절단되어 혼잡도 낮음을 단정할 수 없음" : "항만 선박운항 집계 데이터가 불완전함");
  }
  if (congestion.truncated && congestion.level !== "unknown") {
    factors.push("Port-MIS 페이지 상한으로 일부 선박이 누락되었을 수 있음");
  }
  if (congestion.may_be_higher) {
    factors.push("미분류 선박 포함 시 항만 혼잡이 높음 단계에 도달할 수 있음");
  }

  const nearLowTide = tide.next_event?.type === "low" && tide.next_event.minutes_until <= 90;
  if (nearLowTide) {
    factors.push(`90분 이내 간조(${tide.next_event.time_kst} KST) 예정 — 흘수 제약 선박 접안 창 확인 필요`);
  }
  if (hasSample) {
    factors.push("공공 API 인증키 미설정 원천의 시연 샘플이 포함되어 실제 운항 판단에 사용할 수 없음");
  }

  let level;
  if (
    weather.level === "high" ||
    congestion.level === "high" ||
    (weather.level === "moderate" && congestion.level === "moderate")
  ) {
    level = "high";
  } else if (weather.level === "moderate" || congestion.level === "moderate") {
    level = "moderate";
  } else if (weather.level === "unknown" || congestion.level === "unknown") {
    level = "unknown";
  } else {
    level = "low";
  }

  const tierLabels = {
    high: "높음 (체선 주의)",
    moderate: "보통 (지연 가능)",
    low: "낮음 (원활)",
    unknown: "확인 불가",
  };
  const liveRecommendations = {
    high: "체선(Demurrage) 발생 위험이 높습니다. 터미널 선석 배정·도선 일정을 재확인하고 ETA 조정 또는 용선자 사전 통지를 검토하세요.",
    moderate: "일부 대기·지연 가능성이 있습니다. 접안 3시간 전 기상·정박지 변화를 한 번 더 확인하세요.",
    low: "기상과 항만 혼잡이 모두 안정적입니다. 예정된 입항·접안 일정대로 진행해도 무방합니다.",
    unknown: "기상 또는 항만 집계 관측이 불완전해 원활 여부를 단정할 수 없습니다. 관측 보완 및 현장(도선·터미널) 직접 확인이 필요합니다.",
  };
  const recommendation = hasSample
    ? "시연 샘플 데이터가 포함되어 있어 실제 운항·접안 권고를 제공하지 않습니다(예시 등급 표시 전용). 공공 API 키를 설정한 실데이터로 다시 확인하세요."
    : liveRecommendations[level];
  const label = hasSample ? `${tierLabels[level]} · 시연 예시` : tierLabels[level];
  return {
    level,
    label,
    is_sample: hasSample,
    factors,
    recommendation,
    summary: hasSample
      ? `[시연 샘플 포함] 예시 체선 리스크 ${tierLabels[level]} — ${recommendation}`
      : `입항 지연·체선(Demurrage) 리스크 ${tierLabels[level]} — ${recommendation}`,
  };
}

/** 다음 조석 이벤트 시각까지 남은 초를 반환한다(이벤트가 없으면 null). 캐시가 지난 조석을 '다음'으로 표기하지 않도록 상한에 쓴다. */
export function secondsUntilNextTide(advisory, nowMs = Date.now()) {
  const iso = advisory?.next_tide?.next_event?.time_iso;
  if (!iso) return null;
  const evMs = parseKstMs(iso);
  if (evMs == null) return null;
  return Math.max(0, Math.floor((evMs - nowMs) / 1000));
}

/** 파고·조석·혼잡 3종 원천을 융합해 부산항 입항 판단 브리핑(`advisory`)을 계산한다. */
export function computeArrivalAdvisory({ wave, tide, nextDayTide = null, congestion, nowMs = Date.now() }) {
  const weather_risk = assessWeather(wave);
  const next_tide = assessNextTide(tide, nowMs, nextDayTide);
  const congestion_assessment = assessCongestion(congestion);
  const has_sample =
    wave?.source === "sample" ||
    tide?.source === "sample" ||
    nextDayTide?.source === "sample" ||
    congestion?.source === "sample";
  const demurrage_risk = assessDemurrage(weather_risk, next_tide, congestion_assessment, has_sample);
  const prefix = has_sample ? "[시연 샘플 포함 · 실운항 사용 불가] " : "";

  return {
    generated_at: new Date(nowMs).toISOString(),
    has_sample,
    weather_risk,
    next_tide,
    congestion_assessment,
    demurrage_risk,
    overall_summary: `${prefix}${[
      `체선 리스크: ${demurrage_risk.label}`,
      weather_risk.summary,
      next_tide.summary,
      congestion_assessment.summary,
    ].join(" | ")}`,
  };
}
