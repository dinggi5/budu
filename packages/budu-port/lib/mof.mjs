// 해양수산부 선박운항정보(Port-MIS) XML 파서·집계·조회 및 입항 판단 묶음 조립.

import { buildAttributions, computeArrivalAdvisory } from "./brief.mjs";
import { BRIEF_DEADLINE_MS, MAX_UPSTREAM_BYTES, UPSTREAM_TIMEOUT_MS } from "./config.mjs";
import { attachSourceAudit, buildSourceAudit, combineSourceAudits, readSourceAudit } from "./meta-receipt.mjs";
import { combineSignals, formatYmd, kstDate, now, parseKstMs, readBufferWithLimit } from "./time.mjs";
import { attachUpstreamExpiresAt, readUpstreamExpiresAt } from "./upstream-cache.mjs";

const BUSAN_PORT_CODE = "020";
const VSSL_PAGE_SIZE = 50;
const MAX_VSSL_PAGES = 4;
const ANCHORAGE_RE = /박지|묘박|정박/;
const REQ_PRIORITY = { 최종: 3, 변경: 2, 최초: 1 };

const XML_ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };

function decodeXmlEntities(s) {
  return s.replace(/&(amp|lt|gt|quot|apos|#(\d+)|#x([0-9a-fA-F]+));/g, (full, name, dec, hex) => {
    if (name in XML_ENTITIES) return XML_ENTITIES[name];
    const cp = dec ? Number.parseInt(dec, 10) : hex ? Number.parseInt(hex, 16) : NaN;
    if (!Number.isInteger(cp) || cp < 0 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) return full;
    return String.fromCodePoint(cp);
  });
}

function unwrapXmlText(raw) {
  const trimmed = String(raw).trim();
  const cdata = trimmed.match(/^<!\[CDATA\[([\s\S]*?)\]\]>$/);
  if (cdata) return cdata[1].trim();
  return decodeXmlEntities(trimmed);
}

export function xmlTag(xml, name) {
  const m = String(xml).match(new RegExp(`<${name}(?:\\s[^>]*)?>([\\s\\S]*?)</${name}>`));
  return m ? unwrapXmlText(m[1]) : "";
}

function xmlSection(xml, name) {
  const m = String(xml).match(new RegExp(`<${name}(?:\\s[^>]*)?>([\\s\\S]*?)</${name}>`));
  return m ? m[1] : null;
}

/**
 * 해양수산부 선박운항정보(VsslEtrynd5/Info5, 15006353) XML 한 페이지를 파싱한다.
 * header/body 경로와 `totalCount` 정수 형식을 엄격히 검사한다.
 */
export function parseVsslXml(xml) {
  const text = String(xml);
  const headerXml = xmlSection(text, "header") ?? xmlSection(text, "cmmMsgHeader") ?? text;
  const code = xmlTag(headerXml, "resultCode");
  if (code !== "00") {
    const errCode = code || xmlTag(headerXml, "returnReasonCode") || "unknown";
    const errMsg =
      xmlTag(headerXml, "resultMsg") ||
      xmlTag(headerXml, "returnAuthMsg") ||
      xmlTag(headerXml, "errMsg") ||
      "알 수 없는 오류";
    throw new Error(`해양수산부 선박운항 API 오류(${errCode}): ${errMsg}`);
  }
  const bodyXml = xmlSection(text, "body");
  if (bodyXml == null) {
    throw new Error("해양수산부 선박운항 응답에 body 요소가 없음");
  }
  const rawTotal = xmlTag(bodyXml, "totalCount");
  if (!/^\d+$/.test(rawTotal)) {
    throw new Error("해양수산부 선박운항 응답의 totalCount 가 올바른 정수가 아님");
  }
  const totalCount = Number(rawTotal);
  if (!Number.isSafeInteger(totalCount) || totalCount < 0) {
    throw new Error("해양수산부 선박운항 응답의 totalCount 범위 오류");
  }
  const rawPageNo = xmlTag(bodyXml, "pageNo");
  const pageNo = /^\d+$/.test(rawPageNo) ? Number(rawPageNo) : null;

  const itemsXml = xmlSection(bodyXml, "items") ?? "";
  const vessels = [];
  for (const m of itemsXml.matchAll(/<item(?:\s[^>]*)?>([\s\S]*?)<\/item>/g)) {
    const itemBody = m[1];
    const itemHeader = itemBody.replace(/<details(?:\s[^>]*)?>[\s\S]*?<\/details>/g, "");
    const details = [...itemBody.matchAll(/<detail(?:\s[^>]*)?>([\s\S]*?)<\/detail>/g)].map((dm) => ({
      reqstSeNm: xmlTag(dm[1], "reqstSeNm"),
      etryndNm: xmlTag(dm[1], "etryndNm"),
      etryptMs: parseKstMs(xmlTag(dm[1], "etryptDt")),
      tkoffMs: parseKstMs(xmlTag(dm[1], "tkoffDt")),
      facility: xmlTag(dm[1], "laidupFcltyNm"),
    }));
    const pick = (dir) =>
      details
        .filter((d) => d.etryndNm === dir)
        .sort((a, b) => {
          const pr = (REQ_PRIORITY[b.reqstSeNm] ?? 0) - (REQ_PRIORITY[a.reqstSeNm] ?? 0);
          if (pr !== 0) return pr;
          const bt = dir === "출항" ? (b.tkoffMs ?? -1) : (b.etryptMs ?? -1);
          const at = dir === "출항" ? (a.tkoffMs ?? -1) : (a.etryptMs ?? -1);
          return bt - at;
        })[0] ?? null;
    const arr = pick("입항");
    const dep = pick("출항");
    vessels.push({
      clsgn: xmlTag(itemHeader, "clsgn"),
      name: xmlTag(itemHeader, "vsslNm"),
      kind: xmlTag(itemHeader, "vsslKndNm"),
      etryptYear: xmlTag(itemHeader, "etryptYear"),
      etryptCo: xmlTag(itemHeader, "etryptCo"),
      facility: arr?.facility || dep?.facility || "",
      etryptMs: arr?.etryptMs ?? null,
      tkoffMs: dep?.tkoffMs ?? null,
      arrStatus: arr?.reqstSeNm ?? "",
      depStatus: dep?.reqstSeNm ?? "",
    });
  }
  if (totalCount > 0 && vessels.length === 0) {
    throw new Error("해양수산부 선박운항 응답에서 선박 목록을 파싱하지 못함");
  }
  return { totalCount, pageNo, vessels };
}

/** 세부 선석 번호(`신항 3부두 4선석`)를 터미널 단위(`신항 3부두`)로 묶는다. 박지(정박지)는 그대로 둔다. */
export function facilityGroup(name) {
  const s = String(name ?? "").trim();
  if (!s) return "기타";
  if (ANCHORAGE_RE.test(s)) return s;
  const stripped = s.replace(/\s*\d+(?:\s*[-~]\s*\d+)?\s*선석.*$/, "").trim();
  return stripped || s;
}

function mergeVesselRecord(a, b) {
  const aArrPr = REQ_PRIORITY[a.arrStatus] ?? 0;
  const bArrPr = REQ_PRIORITY[b.arrStatus] ?? 0;
  const takeBArr =
    bArrPr > aArrPr || (bArrPr === aArrPr && (b.etryptMs ?? -1) > (a.etryptMs ?? -1));
  const aDepPr = REQ_PRIORITY[a.depStatus] ?? 0;
  const bDepPr = REQ_PRIORITY[b.depStatus] ?? 0;
  const takeBDep =
    bDepPr > aDepPr || (bDepPr === aDepPr && (b.tkoffMs ?? -1) > (a.tkoffMs ?? -1));
  return {
    ...a,
    facility: takeBArr ? b.facility || a.facility : a.facility || b.facility,
    etryptMs: takeBArr ? (b.etryptMs ?? a.etryptMs) : (a.etryptMs ?? b.etryptMs),
    arrStatus: takeBArr ? b.arrStatus || a.arrStatus : a.arrStatus || b.arrStatus,
    tkoffMs: takeBDep ? (b.tkoffMs ?? a.tkoffMs) : (a.tkoffMs ?? b.tkoffMs),
    depStatus: takeBDep ? b.depStatus || a.depStatus : a.depStatus || b.depStatus,
  };
}

/** 선박 목록을 기준 시각(`nowMs`)의 재항·정박지·입항예정 집계로 정리한다.
 *  - 동일 선박·항차의 중복 행은 입력 순서와 무관하게 높은 신고 우선순위(최종>변경>최초)·최신 시각으로 병합한다.
 *  - 출항은 `depStatus === "최종"` 이고 출항 시각이 지난 경우만 확정 출항으로 제외한다. */
export function summarizeCongestion(vessels, nowMs = Date.now(), meta = {}) {
  const merged = new Map();
  for (const v of vessels) {
    const vesselId = (v.clsgn || v.name || "").trim();
    const voyageId = v.etryptYear && v.etryptCo ? `${v.etryptYear}:${v.etryptCo}` : `${v.etryptMs ?? ""}`;
    const key = `${vesselId}|${voyageId}`;
    const prev = merged.get(key);
    merged.set(key, prev ? mergeVesselRecord(prev, v) : v);
  }

  const anchorMap = new Map();
  const termMap = new Map();
  let inPort = 0;
  let confirmedInPort = 0;
  let anchorageInPort = 0;
  let scheduled = 0;
  let unconfirmedDepartures = 0;
  let unclassified = 0;
  let classified = 0;
  const counted = merged.size;

  for (const v of merged.values()) {
    const depConfirmed = v.depStatus === "최종";
    if (v.tkoffMs != null && v.tkoffMs <= nowMs) {
      classified += 1;
      if (depConfirmed) continue; // 최종 확정 출항
      unconfirmedDepartures += 1;
      continue;
    }
    const isScheduled = v.etryptMs != null && v.etryptMs > nowMs;
    const isInPort = v.etryptMs != null && v.etryptMs <= nowMs;
    if (!isScheduled && !isInPort) {
      unclassified += 1;
      continue;
    }
    classified += 1;

    const group = facilityGroup(v.facility);
    const isAnchorage = ANCHORAGE_RE.test(group);
    const target = isAnchorage ? anchorMap : termMap;
    const entry = target.get(group) ?? { name: group, in_port: 0, scheduled: 0 };
    if (isInPort) {
      entry.in_port += 1;
      inPort += 1;
      if (v.arrStatus === "최종") confirmedInPort += 1;
      if (isAnchorage) anchorageInPort += 1;
    } else {
      entry.scheduled += 1;
      scheduled += 1;
    }
    target.set(group, entry);
  }

  if (counted > 0 && classified === 0) {
    throw new Error("해양수산부 선박운항 응답에서 입출항 상세 시각을 분류하지 못함");
  }

  const byCount = (a, b) => b.in_port - a.in_port || b.scheduled - a.scheduled || a.name.localeCompare(b.name, "ko");
  const rawFetched = meta.raw_fetched ?? vessels.length;
  const totalReported = meta.total_reported ?? rawFetched;
  return {
    source: "mof",
    provider: "해양수산부 선박운항정보(Port-MIS)",
    port: "부산항",
    window_kst: meta.window_kst ?? null,
    fetched_at: meta.fetched_at ?? now(),
    summary: {
      total_reported: totalReported,
      fetched_vessels: counted,
      truncated: Boolean(meta.truncated) || totalReported > rawFetched,
      in_port_vessels: inPort,
      confirmed_in_port_vessels: confirmedInPort,
      anchorage_vessels: anchorageInPort,
      scheduled_arrivals: scheduled,
      unconfirmed_departures: unconfirmedDepartures,
      unclassified_vessels: unclassified,
    },
    anchorages: [...anchorMap.values()].sort(byCount),
    terminals: [...termMap.values()].sort(byCount),
    note: "조회 기간(window_kst) 내 입항 신고 선박 기준 집계입니다(이전 입항 재항 선박 및 터미널별 예상 대기 시간은 포함하지 않으며, 최종 확정 재항 수는 confirmed_in_port_vessels 를 참고하세요).",
  };
}

export function sampleCongestion(liveError) {
  const collectedAt = now();
  const payload = {
    source: "sample",
    live_error: liveError,
    notice: "공공데이터포털 인증키(DATA_GO_KR_KEY)가 설정되지 않아 시연용 샘플을 반환합니다.",
    terminals: [
      { name: "신항 1부두", waiting_vessels: 3, est_wait_hours: 6 },
      { name: "신항 3부두", waiting_vessels: 1, est_wait_hours: 2 },
      { name: "북항 신선대", waiting_vessels: 4, est_wait_hours: 9 },
    ],
  };
  return attachSourceAudit(
    payload,
    buildSourceAudit({
      source: "sample",
      provider: "budu-port 시연 샘플 (공공데이터포털 키 미설정)",
      collectedAt,
      parts: [{ id: "sample:congestion", raw: JSON.stringify(payload), rawCaptured: false }],
      rawCaptured: false,
      hasSample: true,
    }),
  );
}

async function fetchVsslPage(dataGoKrKey, sde, ede, pageNo, signal = null) {
  const url = new URL("https://apis.data.go.kr/1192000/VsslEtrynd5/Info5");
  url.search = new URLSearchParams({
    serviceKey: dataGoKrKey,
    prtAgCd: BUSAN_PORT_CODE,
    sde,
    ede,
    deGb: "I",
    numOfRows: String(VSSL_PAGE_SIZE),
    pageNo: String(pageNo),
  }).toString();
  const res = await fetch(url, { signal: combineSignals(signal, UPSTREAM_TIMEOUT_MS) });
  if (!res.ok) {
    await res.body?.cancel().catch(() => {});
    throw new Error(`해양수산부 선박운항 API HTTP ${res.status}`);
  }
  const rawBuf = await readBufferWithLimit(res, MAX_UPSTREAM_BYTES, "해양수산부");
  const text = rawBuf.toString("utf8");
  const parsed = parseVsslXml(text);
  if (parsed.pageNo != null && parsed.pageNo !== pageNo) {
    throw new Error(`해양수산부 페이지 번호 불일치(요청 ${pageNo}, 응답 ${parsed.pageNo})`);
  }
  return { ...parsed, rawBuf, collectedAt: now(), pageIndex: pageNo };
}

export async function fetchLiveCongestion(dataGoKrKey, signal = null) {
  if (!dataGoKrKey) throw new Error("DATA_GO_KR_KEY 가 설정되지 않음");
  const nowDate = new Date();
  const sde = kstDate(nowDate, -1);
  const ede = kstDate(nowDate, 0);
  const first = await fetchVsslPage(dataGoKrKey, sde, ede, 1, signal);
  const totalPages = Math.max(1, Math.ceil(first.totalCount / VSSL_PAGE_SIZE));
  const pages = Math.min(MAX_VSSL_PAGES, totalPages);
  const rest =
    pages > 1
      ? await Promise.all(Array.from({ length: pages - 1 }, (_, i) => fetchVsslPage(dataGoKrKey, sde, ede, i + 2, signal)))
      : [];
  const allPages = [first, ...rest];
  const maxReported = Math.max(...allPages.map((p) => p.totalCount));
  const allVessels = allPages.flatMap((p) => p.vessels);
  const collectedAt = now();
  const out = summarizeCongestion(allVessels, nowDate.getTime(), {
    window_kst: { from: formatYmd(sde), to: formatYmd(ede) },
    total_reported: maxReported,
    truncated: totalPages > MAX_VSSL_PAGES || allPages.some((p) => p.totalCount !== first.totalCount),
    fetched_at: collectedAt,
  });
  return attachSourceAudit(
    out,
    buildSourceAudit({
      source: "mof",
      provider: out.provider,
      collectedAt,
      parts: allPages.map((p) => ({
        id: `mof:page-${p.pageIndex}`,
        raw: p.rawBuf,
        collectedAt: p.collectedAt,
      })),
    }),
  );
}

/** 입항 판단 묶음 — 세 데이터를 병렬로 조회하며, 하나라도 실패하면 형제 요청을 즉시 취소하고 실패한다. */
export async function arrivalBrief(wave, tide, congestion, parentSignal = null, nowMs = Date.now(), opts = {}) {
  const ac = new AbortController();
  const onParentAbort = () => ac.abort(parentSignal.reason);
  if (parentSignal) {
    if (parentSignal.aborted) ac.abort(parentSignal.reason);
    else parentSignal.addEventListener("abort", onParentAbort, { once: true });
  }
  const timer = setTimeout(() => ac.abort(new Error("입항 묶음 조회 시간 초과")), BRIEF_DEADLINE_MS);
  try {
    const [w, t, c] = await Promise.all([wave(ac.signal), tide(ac.signal), congestion(ac.signal)]);
    let nextDayTide = null;
    if (typeof opts?.nextDayTide === "function") {
      const prelim = computeArrivalAdvisory({ wave: w, tide: t, congestion: c, nowMs });
      const needNextEvent = !prelim.next_tide.next_event;
      if (needNextEvent || !prelim.next_tide.next_high || !prelim.next_tide.next_low) {
        const candidate = needNextEvent
          ? await opts.nextDayTide(ac.signal)
          : await opts.nextDayTide(ac.signal).catch(() => null);
        if (candidate && Array.isArray(candidate.events) && candidate.events.length > 0) {
          nextDayTide = candidate;
        }
      }
    }
    const collectedAt = now();
    const advisory = computeArrivalAdvisory({ wave: w, tide: t, nextDayTide, congestion: c, nowMs });
    const attribution = buildAttributions([
      { kind: "wave", source: w?.source },
      { kind: "tide", source: t?.source },
      { kind: "congestion", source: c?.source },
    ]);
    const out = { port: "부산항", fetched_at: collectedAt, advisory, attribution, wave: w, tide: t, congestion: c };
    const subExps = [w, t, nextDayTide, c].map(readUpstreamExpiresAt).filter((x) => x != null);
    if (subExps.length > 0) attachUpstreamExpiresAt(out, Math.min(...subExps));
    const subEntries = [
      ["wave", w],
      ["tide", t],
      ...(nextDayTide ? [["tide-next", nextDayTide]] : []),
      ["congestion", c],
    ];
    const subAudits = subEntries.map(([key, sub]) => {
      const existing = readSourceAudit(sub);
      if (existing) return existing;
      const src = String(sub?.source ?? key);
      return buildSourceAudit({
        source: src,
        provider: String(sub?.provider ?? "budu-port"),
        collectedAt: String(sub?.fetched_at ?? sub?.observed_at ?? collectedAt),
        parts: [{ id: `fallback:${key}`, raw: JSON.stringify(sub), rawCaptured: false }],
        rawCaptured: false,
        hasSample: src === "sample",
      });
    });
    const allSample = subAudits.every((a) => a.source === "sample");
    const providers = [...new Set(subAudits.map((a) => a.provider))].join(" · ");
    attachSourceAudit(
      out,
      combineSourceAudits({
        source: allSample ? "sample" : "busan-arrival-brief",
        provider: providers || "부산항 입항 브리핑(KMA·KHOA·MOF)",
        collectedAt,
        items: subAudits,
      }),
    );
    return out;
  } catch (e) {
    ac.abort(e);
    throw e;
  } finally {
    clearTimeout(timer);
    parentSignal?.removeEventListener("abort", onParentAbort);
  }
}
