// 국립해양조사원 조석예보(고·저조) 파서 및 실데이터·샘플 조회.

import { MAX_UPSTREAM_BYTES, UPSTREAM_TIMEOUT_MS } from "./config.mjs";
import { attachSourceAudit, buildSourceAudit } from "./meta-receipt.mjs";
import { xmlTag } from "./mof.mjs";
import { hasExplicitErrorField } from "./pay-on-success.mjs";
import { combineSignals, formatYmd, isValidCalendarDate, kstDate, now, readBufferWithLimit } from "./time.mjs";

const TIDE_STATION = { code: "DT_0005", name: "부산" };

/**
 * 국립해양조사원 조석예보(고·저조, 15156018) JSON 응답을 표준 events 배열로 변환.
 * `{ header, body }` 와 `{ response: { header, body } }` 두 껍질을 다 받는다.
 * expectedDateYmd(`YYYYMMDD`)를 넘기면 해당 날짜의 유효한 시각(00:00~23:59)만 채택한다.
 */
export function parseTideFcst(payload, expectedDateYmd = null) {
  if (!payload || typeof payload !== "object" || hasExplicitErrorField(payload)) {
    throw new Error("국립해양조사원 응답에 명시적 오류 필드가 포함됨");
  }
  const root = payload?.response ?? payload;
  if (root !== payload && (!root || typeof root !== "object" || hasExplicitErrorField(root))) {
    throw new Error("국립해양조사원 응답 내부에 명시적 오류 필드가 포함됨");
  }
  const code = String(root?.header?.resultCode ?? "");
  if (code !== "00") {
    const msg = String(root?.header?.resultMsg ?? "알 수 없는 오류").trim();
    throw new Error(`국립해양조사원 API 오류(${code || "unknown"}): ${msg}`);
  }
  const expectedIso = expectedDateYmd ? formatYmd(expectedDateYmd) : null;
  const rawItem = root?.body?.items?.item;
  const items = Array.isArray(rawItem) ? rawItem : rawItem ? [rawItem] : [];
  const events = [];
  let date = expectedIso;
  let skipped = 0;

  for (const it of items) {
    const extr = String(it?.extrSe ?? "").trim();
    const type =
      extr === "1" || extr === "3" || extr.includes("고조")
        ? "high"
        : extr === "2" || extr === "4" || extr.includes("저조")
          ? "low"
          : null;
    const m = String(it?.predcDt ?? "")
      .trim()
      .match(/^(\d{4})-(\d{2})-(\d{2})[T\s]+(\d{2}):(\d{2})(?::\d{2})?$/);
    const rawH = it?.predcTdlvVl;
    const height = rawH != null && String(rawH).trim() !== "" ? Number(rawH) : NaN;
    if (!type || !m || !Number.isFinite(height)) {
      skipped += 1;
      continue;
    }
    const [, ys, mos, ds, hs, mins] = m;
    if (!isValidCalendarDate(Number(ys), Number(mos), Number(ds)) || Number(hs) > 23 || Number(mins) > 59) {
      skipped += 1;
      continue;
    }
    const rowDate = `${ys}-${mos}-${ds}`;
    if (expectedIso && rowDate !== expectedIso) {
      skipped += 1;
      continue;
    }
    if (!date) date = rowDate;
    else if (rowDate !== date) {
      skipped += 1;
      continue;
    }
    events.push({ type, time: `${hs}:${mins}`, height_cm: Math.round(height) });
  }
  events.sort((a, b) => a.time.localeCompare(b.time));
  if (events.length === 0) throw new Error("국립해양조사원 응답에 유효한 조석 예보가 없음");
  return { date, events, ...(skipped > 0 ? { skipped_rows: skipped } : {}) };
}

export function sampleTide(liveError, dateYmd = kstDate()) {
  const collectedAt = now();
  const payload = {
    source: "sample",
    live_error: liveError,
    port: "부산항",
    date: formatYmd(dateYmd),
    timezone: "Asia/Seoul",
    events: [
      { type: "high", time: "04:12", height_cm: 118 },
      { type: "low", time: "10:31", height_cm: 12 },
      { type: "high", time: "16:47", height_cm: 109 },
      { type: "low", time: "22:58", height_cm: 25 },
    ],
  };
  return attachSourceAudit(
    payload,
    buildSourceAudit({
      source: "sample",
      provider: "budu-port 시연 샘플 (공공데이터포털 키 미설정)",
      collectedAt,
      parts: [{ id: "sample:tide", raw: JSON.stringify(payload), rawCaptured: false }],
      rawCaptured: false,
      hasSample: true,
    }),
  );
}

export async function fetchLiveTide(dataGoKrKey, dateYmd = kstDate(), signal = null) {
  if (!dataGoKrKey) throw new Error("DATA_GO_KR_KEY 가 설정되지 않음");
  const url = new URL("https://apis.data.go.kr/1192136/tideFcstHghLw/GetTideFcstHghLwApiService");
  url.search = new URLSearchParams({
    serviceKey: dataGoKrKey,
    obsCode: TIDE_STATION.code,
    reqDate: dateYmd,
    type: "json",
    pageNo: "1",
    numOfRows: "10",
  }).toString();
  const res = await fetch(url, { signal: combineSignals(signal, UPSTREAM_TIMEOUT_MS) });
  if (!res.ok) {
    await res.body?.cancel().catch(() => {});
    throw new Error(`국립해양조사원 API HTTP ${res.status}`);
  }
  const rawBuf = await readBufferWithLimit(res, MAX_UPSTREAM_BYTES, "국립해양조사원");
  const text = rawBuf.toString("utf8");
  let json;
  try {
    json = JSON.parse(text);
  } catch {
    const errCode = xmlTag(text, "returnReasonCode") || xmlTag(text, "resultCode");
    const errMsg = xmlTag(text, "errMsg") || xmlTag(text, "returnAuthMsg") || xmlTag(text, "resultMsg");
    throw new Error(`국립해양조사원 응답 형식 오류${errCode ? `(${errCode})` : ""}${errMsg ? `: ${errMsg}` : ""}`);
  }
  const parsed = parseTideFcst(json, dateYmd);
  const collectedAt = now();
  const out = {
    source: "khoa",
    provider: "국립해양조사원 조석예보(고·저조)",
    station: TIDE_STATION,
    port: "부산항",
    date: parsed.date ?? formatYmd(dateYmd),
    timezone: "Asia/Seoul",
    fetched_at: collectedAt,
    events: parsed.events,
    ...(parsed.skipped_rows ? { skipped_rows: parsed.skipped_rows } : {}),
  };
  return attachSourceAudit(
    out,
    buildSourceAudit({
      source: "khoa",
      provider: out.provider,
      collectedAt,
      parts: [{ id: `khoa:${TIDE_STATION.code}:${dateYmd}`, raw: rawBuf, collectedAt }],
    }),
  );
}
