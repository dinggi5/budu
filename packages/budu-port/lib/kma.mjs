// 기상청 해양관측(sea_obs) 파서 및 실데이터·샘플 조회.

import { MAX_UPSTREAM_BYTES, UPSTREAM_TIMEOUT_MS } from "./config.mjs";
import { attachSourceAudit, buildSourceAudit } from "./meta-receipt.mjs";
import { combineSignals, kstStamp, now, parseKmaTmMs, readBufferWithLimit } from "./time.mjs";

// 부산 인근 두 지점: 거제도 부이(파고 있음) · 부산 조위관측소(파고 없음, 바람·수온·기압).
const WAVE_STATIONS = [
  { id: "22104", name: "거제도 부이", expectsWave: true },
  { id: "158650", name: "부산", expectsWave: false },
];

// 기상청 해양관측 명세(02-marine-obs/01-marine-integrated-obs.yml)의 출력 칸 순서.
const SEA_OBS_COLS = ["TP", "TM", "STN_ID", "STN_KO", "LON", "LAT", "WH", "WD", "WS", "WS_GST", "TW", "TA", "PA", "HM"];

/** 결측(-99 류)·빈 칸·숫자 아님 → null. 명세에 결측 표기가 없어 «-90 이하» 를 결측으로 본다.
 *  `Number("")` 는 0 이라 빈 칸을 먼저 거른다 — 안 그러면 비어 있는 파고가 «0 m» 로 팔린다. */
export function num(v, min = -90, max = Infinity) {
  if (v == null || String(v).trim() === "") return null;
  const n = Number(v);
  if (!Number.isFinite(n) || n <= -90) return null;
  return n >= min && n <= max ? n : null;
}

/**
 * sea_obs.php 텍스트 한 덩이를 지점별 행으로. 명세는 «고정길이/CSV» 라고만 해서 둘 다 받는다:
 * `#` 로 시작하는 줄은 머리말(칸 이름 줄이 있으면 그 순서를 쓴다), 나머지는 쉼표 또는 공백으로 가른다.
 * STN_KO 에 공백이 들어간 고정길이 줄은 칸 수가 어긋나므로 버린다(틀린 값을 내느니 결측).
 */
export function parseSeaObs(text) {
  let cols = SEA_OBS_COLS;
  const rows = [];
  for (const raw of String(text).split(/\r?\n/)) {
    const line = raw.trim();
    if (!line) continue;
    if (line.startsWith("#")) {
      const names = line.replace(/^#+/, "").trim().split(/[\s,]+/).filter((n) => n && n !== "=");
      if (names.includes("STN_ID") && names.includes("TM")) cols = names;
      continue;
    }
    const isCsv = line.includes(",");
    const cells = isCsv ? line.split(",").map((c) => c.trim()) : line.split(/\s+/);
    // 기상청 typ01 응답은 줄 끝에 빈 칸·`=` 꼬리 및(CSV 행에서) 15번째 숫자 QC 플래그 칸(`000000000` 등)이 붙는다.
    while (cells.length > cols.length && (cells.at(-1) === "" || cells.at(-1) === "=")) cells.pop();
    if (isCsv && cells.length === cols.length + 1 && /^[0-9]{6,12}$/.test(cells.at(-1) ?? "")) {
      const tmIdx = cols.indexOf("TM");
      const stnIdx = cols.indexOf("STN_ID");
      const lonIdx = cols.indexOf("LON");
      const latIdx = cols.indexOf("LAT");
      const lonVal = lonIdx >= 0 ? num(cells[lonIdx], -180, 180) : null;
      const latVal = latIdx >= 0 ? num(cells[latIdx], -90, 90) : null;
      if (
        tmIdx >= 0 &&
        stnIdx >= 0 &&
        /^\d{12}$/.test(cells[tmIdx] ?? "") &&
        /^\d+$/.test(cells[stnIdx] ?? "") &&
        lonVal != null &&
        latVal != null
      ) {
        cells.pop();
      }
    }
    if (cells.length !== cols.length) continue;
    const row = Object.fromEntries(cols.map((c, i) => [c, cells[i]]));
    rows.push(row);
  }
  return rows;
}

/** 지점 행 목록에서 유효하고 가장 최신인 관측 1건을 고르고 물리 범위·결측 여부를 검사한다. */
export function selectWaveStationObservation(rows, station, nowMs = Date.now()) {
  const maxAgeMs = 24 * 3600 * 1000;
  const maxFutureMs = 3600 * 1000;
  const candidates = [];
  for (const r of rows) {
    if (r.STN_ID !== station.id) continue;
    const obsMs = parseKmaTmMs(r.TM);
    if (obsMs == null) continue;
    if (obsMs < nowMs - maxAgeMs || obsMs > nowMs + maxFutureMs) continue;
    const obs = {
      id: station.id,
      name: station.name,
      observed_at_kst: r.TM,
      wave_height_m: num(r.WH, 0, 35),
      wind_dir_deg: num(r.WD, 0, 360),
      wind_speed_ms: num(r.WS, 0, 120),
      water_temp_c: num(r.TW, -5, 45),
      pressure_hpa: num(r.PA, 850, 1100),
    };
    const hasAnyValue =
      obs.wave_height_m != null ||
      obs.wind_dir_deg != null ||
      obs.wind_speed_ms != null ||
      obs.water_temp_c != null ||
      obs.pressure_hpa != null;
    if (!hasAnyValue) continue;
    candidates.push({ obsMs, obs });
  }
  if (candidates.length === 0) {
    throw new Error(`기상청 응답에 유효한 지점 ${station.id} 관측값이 없음`);
  }
  candidates.sort((a, b) => b.obsMs - a.obsMs);
  return candidates[0].obs;
}

export function sampleWave(liveError) {
  const collectedAt = now();
  const payload = {
    source: "sample",
    live_error: liveError,
    observed_at: collectedAt,
    stations: [
      { id: "22104", name: "거제도 부이", wave_height_m: 1.2, wind_speed_ms: 6.4 },
      { id: "158650", name: "부산", wave_height_m: null, wind_speed_ms: 5.1, note: "파고 관측 없는 지점" },
    ],
  };
  return attachSourceAudit(
    payload,
    buildSourceAudit({
      source: "sample",
      provider: "budu-port 시연 샘플 (KMA 키 미설정)",
      collectedAt,
      parts: [{ id: "sample:wave", raw: JSON.stringify(payload), rawCaptured: false }],
      rawCaptured: false,
      hasSample: true,
    }),
  );
}

export async function fetchLiveWave(kmaKey, signal = null) {
  if (!kmaKey) throw new Error("KMA_AUTH_KEY 가 설정되지 않음");
  const reqDate = new Date();
  const stamp = kstStamp(reqDate);
  const ac = new AbortController();
  const onParentAbort = () => ac.abort(signal.reason);
  if (signal) {
    if (signal.aborted) ac.abort(signal.reason);
    else signal.addEventListener("abort", onParentAbort, { once: true });
  }
  try {
    const settled = await Promise.allSettled(
      WAVE_STATIONS.map(async (st) => {
        const url = new URL("https://apihub.kma.go.kr/api/typ01/url/sea_obs.php");
        url.search = new URLSearchParams({ tm: stamp, stn: st.id, help: "0", authKey: kmaKey }).toString();
        const res = await fetch(url, { signal: combineSignals(ac.signal, UPSTREAM_TIMEOUT_MS) });
        if (!res.ok) {
          await res.body?.cancel().catch(() => {});
          throw new Error(`기상청 API HTTP ${res.status}`);
        }
        const rawBuf = await readBufferWithLimit(res, MAX_UPSTREAM_BYTES, "기상청");
        const text = rawBuf.toString("utf8");
        return {
          expectsWave: st.expectsWave,
          station: selectWaveStationObservation(parseSeaObs(text), st, reqDate.getTime()),
          part: { id: `kma:${st.id}`, raw: rawBuf, collectedAt: now() },
        };
      }),
    );
    if (ac.signal.aborted) {
      throw ac.signal.reason instanceof Error ? ac.signal.reason : new Error("기상청 조회가 취소되었습니다.");
    }
    const entries = settled.filter((r) => r.status === "fulfilled").map((r) => r.value);
    const hasPrimaryWave = entries.some((e) => e.expectsWave && Number.isFinite(e.station.wave_height_m));
    if (!hasPrimaryWave) {
      const primaryIdx = WAVE_STATIONS.findIndex((s) => s.expectsWave);
      const primaryErr = primaryIdx >= 0 && settled[primaryIdx]?.status === "rejected" ? settled[primaryIdx].reason : null;
      const firstErr = primaryErr ?? settled.find((r) => r.status === "rejected")?.reason;
      throw firstErr instanceof Error ? firstErr : new Error("기상청 주 파고 관측 지점에 유효한 파고 값이 없습니다.");
    }
    const stations = entries.map((e) => e.station);
    return attachSourceAudit(
      stations,
      buildSourceAudit({
        source: "kma",
        provider: "기상청 API허브 해양관측(sea_obs)",
        collectedAt: now(),
        parts: entries.map((e) => e.part),
      }),
    );
  } catch (err) {
    ac.abort(err);
    throw err;
  } finally {
    signal?.removeEventListener("abort", onParentAbort);
  }
}
