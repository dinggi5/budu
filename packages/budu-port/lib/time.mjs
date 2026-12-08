// KST 날짜·시각 파서 및 업스트림 HTTP 읽기 도우미.

import { MAX_UPSTREAM_BYTES } from "./config.mjs";

export const now = () => new Date().toISOString();

/** KST yyyymmddhhmi — sea_obs 는 이 시각에 가장 가까운 생산 시각(HH:00·HH:30)의 자료를 준다. */
export function kstStamp(d = new Date()) {
  const k = new Date(d.getTime() + 9 * 3600 * 1000);
  return k.toISOString().slice(0, 16).replace(/[-T:]/g, "");
}

/** KST 날짜 yyyymmdd (offsetDays 로 어제·내일 등 이동). */
export function kstDate(d = new Date(), offsetDays = 0) {
  const k = new Date(d.getTime() + (9 + offsetDays * 24) * 3600 * 1000);
  return k.toISOString().slice(0, 10).replace(/-/g, "");
}

/** `YYYYMMDD` KST 날짜의 다음 날 `YYYYMMDD` 를 반환한다. */
export function kstNextDate(dateYmd) {
  const y = Number(dateYmd.slice(0, 4));
  const mo = Number(dateYmd.slice(4, 6));
  const d = Number(dateYmd.slice(6, 8));
  const dt = new Date(Date.UTC(y, mo - 1, d + 1));
  return dt.toISOString().slice(0, 10).replace(/-/g, "");
}

/** 다음 KST 자정(00:00:00+09:00)까지 남은 초(최소 1초). */
export function secondsUntilKstMidnight(d = new Date()) {
  const kstMs = d.getTime() + 9 * 3600 * 1000;
  const dayMs = 24 * 3600 * 1000;
  const elapsed = ((kstMs % dayMs) + dayMs) % dayMs;
  const remainSecs = Math.floor((dayMs - elapsed) / 1000);
  return Math.max(1, remainSecs);
}

/** 특정 KST 날짜(`YYYYMMDD`)가 끝나는 시각(다음 날 00:00:00+09:00)까지 남은 초. 이미 지났으면 0. */
export function secondsUntilEndOfKstDay(dateYmd, nowMs = Date.now()) {
  const y = Number(dateYmd.slice(0, 4));
  const mo = Number(dateYmd.slice(4, 6));
  const d = Number(dateYmd.slice(6, 8));
  const endUtcMs = Date.UTC(y, mo - 1, d + 1, -9, 0, 0);
  return Math.max(0, Math.floor((endUtcMs - nowMs) / 1000));
}

export function formatYmd(ymd) {
  return `${ymd.slice(0, 4)}-${ymd.slice(4, 6)}-${ymd.slice(6, 8)}`;
}

export function isValidCalendarDate(y, mo, d) {
  const dt = new Date(Date.UTC(y, mo - 1, d));
  return dt.getUTCFullYear() === y && dt.getUTCMonth() + 1 === mo && dt.getUTCDate() === d;
}

/** 기상청 관측 시각 `YYYYMMDDHHMM`(KST) → epoch ms. 형식·달력 오류면 null. */
export function parseKmaTmMs(tm) {
  const m = String(tm ?? "").trim().match(/^(\d{4})(\d{2})(\d{2})(\d{2})(\d{2})$/);
  if (!m) return null;
  const [, ys, mos, ds, hs, mins] = m;
  const y = Number(ys);
  const mo = Number(mos);
  const d = Number(ds);
  const hh = Number(hs);
  const mm = Number(mins);
  if (!isValidCalendarDate(y, mo, d) || hh > 23 || mm > 59) return null;
  return Date.UTC(y, mo - 1, d, hh - 9, mm, 0);
}

/** ISO-8601(`2026-12-06T00:01:00+09:00`) 또는 오프셋 없는 KST(`2026-12-06 13:00:00`·`2026-12-06T13:00:00`) → epoch ms.
 *  시각 없는 날짜 문자열과 존재하지 않는 달력 날짜(`2026-02-30`)를 거부한다. */
export function parseKstMs(raw) {
  const s = String(raw ?? "").trim();
  if (!s) return null;
  const m = s.match(
    /^(\d{4})-(\d{2})-(\d{2})[T\s](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,3}))?)?(Z|([+-])(\d{2}):?(\d{2}))?$/i,
  );
  if (!m) return null;
  const [, ys, mos, ds, hs, mins, ss, msStr, tz, tzSign, tzH, tzM] = m;
  const y = Number(ys);
  const mo = Number(mos);
  const d = Number(ds);
  const hh = Number(hs);
  const mm = Number(mins);
  const sec = ss ? Number(ss) : 0;
  const ms = msStr ? Number(msStr.padEnd(3, "0")) : 0;
  if (!isValidCalendarDate(y, mo, d) || hh > 23 || mm > 59 || sec > 59) return null;
  let offsetMins = 9 * 60;
  if (tz) {
    if (tz.toUpperCase() === "Z") {
      offsetMins = 0;
    } else {
      const oh = Number(tzH);
      const om = Number(tzM);
      if (oh > 23 || om > 59) return null;
      offsetMins = (tzSign === "-" ? -1 : 1) * (oh * 60 + om);
    }
  }
  const utcMs = Date.UTC(y, mo - 1, d, hh, mm, sec, ms) - offsetMins * 60 * 1000;
  return Number.isFinite(utcMs) ? utcMs : null;
}

/** 쿼리 `date` (`YYYY-MM-DD` 또는 `YYYYMMDD`)를 `YYYYMMDD` 로 정규화. 비었으면 오늘(KST), 잘못된 형식이면 null. */
export function parseQueryDate(raw) {
  if (raw == null) return kstDate();
  if (typeof raw !== "string") return null;
  const s = raw.trim();
  if (!s) return kstDate();
  const m = s.match(/^(\d{4})-(\d{2})-(\d{2})$/) ?? s.match(/^(\d{4})(\d{2})(\d{2})$/);
  if (!m) return null;
  const [, y, mo, d] = m;
  if (!isValidCalendarDate(Number(y), Number(mo), Number(d))) return null;
  return `${y}${mo}${d}`;
}

/** Express 쿼리 객체에서 `date` 및 `date[...]` 배열 표기까지 모두 검사한다. */
export function extractTideDateQuery(query) {
  const keys = Object.keys(query ?? {});
  const extraDateKeys = keys.filter((k) => k !== "date" && /^date(?:\[|$)/i.test(k));
  if (extraDateKeys.length > 0) return { explicit: true, dateYmd: null };
  if (!("date" in (query ?? {}))) return { explicit: false, dateYmd: kstDate() };
  const raw = query.date;
  if (typeof raw !== "string") return { explicit: true, dateYmd: null };
  const trimmed = raw.trim();
  if (!trimmed) return { explicit: false, dateYmd: kstDate() };
  return { explicit: true, dateYmd: parseQueryDate(trimmed) };
}

/** 업스트림 응답 본문을 바이트 상한 안에서 원본 Buffer 그대로 읽는다(비 UTF-8 바이트도 변형 없이 해시 가능). */
export async function readBufferWithLimit(res, maxBytes = MAX_UPSTREAM_BYTES, label = "업스트림") {
  if (!res.body) return Buffer.alloc(0);
  const reader = res.body.getReader();
  const chunks = [];
  let total = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      total += value.byteLength;
      if (total > maxBytes) {
        await reader.cancel().catch(() => {});
        throw new Error(`${label} 응답 크기 상한(${maxBytes}B) 초과`);
      }
      chunks.push(value);
    }
  } finally {
    reader.releaseLock();
  }
  return Buffer.concat(chunks);
}

/** 업스트림 응답 본문을 바이트 상한 안에서 UTF-8 문자열로 읽는다. */
export async function readTextWithLimit(res, maxBytes = MAX_UPSTREAM_BYTES, label = "업스트림") {
  return (await readBufferWithLimit(res, maxBytes, label)).toString("utf8");
}

export function combineSignals(parentSignal, timeoutMs) {
  const timeoutSignal = AbortSignal.timeout(timeoutMs);
  return parentSignal ? AbortSignal.any([parentSignal, timeoutSignal]) : timeoutSignal;
}
