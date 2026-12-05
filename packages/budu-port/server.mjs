// budu-port — 부산항 데이터를 AI 에이전트에게 x402(솔라나 데브넷·메인넷 USDC)로 건당 파는 판매자.
//
// 표준만 쓴다: 공식 미들웨어 `@x402/express` + 솔라나 `exact` 스킴 + 공개 페이실리테이터(데브넷 x402.org · 메인넷 PayAI 기본).
// 어떤 x402 솔라나 지갑으로도 살 수 있다 — 부두는 그중 «사람이 통제하는» 지갑일 뿐이다.
//
// 🔴 진짜/샘플 구분: 응답마다 `source` 가 있다 — "kma"(기상청) | "khoa"(국립해양조사원) | "mof"(해양수산부 Port-MIS) | "sample".
//    /wave 는 KMA_AUTH_KEY, /tide·/congestion 은 DATA_GO_KR_KEY(공공데이터포털 인증키)가 있으면 실데이터를 부른다.
//    키가 없으면 샘플을 내되 `live_error` 에 이유를 적고, 키가 있는데 실호출이 실패하면 샘플로 바꿔치지 않고 502(정산 취소).
//    부산항만공사·포트아이와 연동했다고 말하지 않는다.
//
// 신선도: 응답마다 `Cache-Control: max-age` 를 단다 — 데이터가 바뀌는 주기(파고 30분 · 물때 12시간 · 혼잡 15분).
//    구매자 지갑은 그 시간 안의 같은 요청을 다시 사지 않아도 된다(부두는 그 사이 0원으로 캐시에서 답한다).
// 묶음: /busan-arrival-brief 는 파고·조석·혼잡을 한 번 결제로 판다(따로 사면 세 번 결제).
// 무료: / (카탈로그) · /stats (엔드포인트별 판매 건수) · /health (상태 확인).
//
// 실행(데브넷): `npm run setup-seller`(한 번) → `KMA_AUTH_KEY=… DATA_GO_KR_KEY=… npm start`
// 실행(메인넷): `NETWORK=mainnet PAY_TO=<솔라나주소> KMA_AUTH_KEY=… DATA_GO_KR_KEY=… npm start`

import fs from "node:fs";
import express from "express";
import { isAddress } from "@solana/kit";
import { paymentMiddleware, x402ResourceServer } from "@x402/express";
import { ExactSvmScheme } from "@x402/svm/exact/server";
import { HTTPFacilitatorClient } from "@x402/core/server";

const NETWORKS = {
  devnet: {
    key: "devnet",
    id: "solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1",
    label: "데브넷",
    defaultFacilitator: "https://x402.org/facilitator",
  },
  mainnet: {
    key: "mainnet",
    id: "solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp",
    label: "메인넷",
    defaultFacilitator: "https://facilitator.payai.network",
  },
};

/** 환경변수 `NETWORK` 값을 데브넷/메인넷 설정으로 해석. 오타가 데브넷으로 조용히 떨어지지 않게 알 수 없는 값은 던진다. */
export function resolveNetwork(raw = "devnet") {
  const s = String(raw ?? "").trim().toLowerCase();
  if (!s || s === "devnet" || s === "solana-devnet" || s === NETWORKS.devnet.id.toLowerCase()) {
    return NETWORKS.devnet;
  }
  if (s === "mainnet" || s === "mainnet-beta" || s === "solana" || s === NETWORKS.mainnet.id.toLowerCase()) {
    return NETWORKS.mainnet;
  }
  throw new Error(`알 수 없는 NETWORK 값: "${raw}" (devnet 또는 mainnet 만 지원)`);
}

/** base58 디코드 시 정확히 32바이트인 솔라나 주소인지 확인(@solana/kit). */
export function isValidSolanaAddress(addr) {
  return typeof addr === "string" && isAddress(addr.trim());
}

const NET = resolveNetwork(process.env.NETWORK);
const HOST = (process.env.HOST || "0.0.0.0").trim();
const PORT = Number(process.env.PORT || 4021);
const FACILITATOR = (process.env.FACILITATOR_URL || NET.defaultFacilitator).trim();
const FACILITATOR_API_KEY = (process.env.FACILITATOR_API_KEY || "").trim();
const FACILITATOR_AUTH_HEADER = (process.env.FACILITATOR_AUTH_HEADER || "").trim();

/** 페이실리테이터 유료 운영용 인증 헤더(`verify` · `settle` · `supported`). 미설정이면 익명 호출. */
export function buildFacilitatorAuthHeaders(apiKey = FACILITATOR_API_KEY, authHeader = FACILITATOR_AUTH_HEADER) {
  const value = authHeader || (apiKey ? `Bearer ${apiKey}` : "");
  if (!value) return undefined;
  const h = { Authorization: value };
  return async () => ({ verify: h, settle: h, supported: h });
}

const sellerFile = new URL("./.seller-devnet.json", import.meta.url);
// PAY_TO 를 주면 파일은 없어도 된다. 메인넷은 데브넷 테스트 키(.seller-devnet.json)를 절대 쓰지 않는다.
// 단위 테스트(BUDU_PORT_NO_LISTEN)는 주소가 필요 없다.
const NO_LISTEN = process.env.BUDU_PORT_NO_LISTEN === "1";
const ENV_PAY_TO = (process.env.PAY_TO || "").trim();
if (!NO_LISTEN) {
  if (NET.key === "mainnet") {
    if (!ENV_PAY_TO) {
      console.error("메인넷 실행에는 PAY_TO 환경변수(실제 수취 솔라나 주소)가 필수입니다.");
      process.exit(1);
    }
    if (!isValidSolanaAddress(ENV_PAY_TO)) {
      console.error("PAY_TO 가 올바른 솔라나 주소 형식이 아닙니다.");
      process.exit(1);
    }
  } else if (ENV_PAY_TO && !isValidSolanaAddress(ENV_PAY_TO)) {
    console.error("PAY_TO 가 올바른 솔라나 주소 형식이 아닙니다.");
    process.exit(1);
  } else if (!ENV_PAY_TO && !fs.existsSync(sellerFile)) {
    console.error("판매자 주소가 없다 — 먼저 `npm run setup-seller` 를 실행하세요.");
    process.exit(1);
  }
}
const PAY_TO =
  ENV_PAY_TO ||
  (NET.key === "devnet" && fs.existsSync(sellerFile)
    ? JSON.parse(fs.readFileSync(sellerFile, "utf8")).address
    : "11111111111111111111111111111111");

const facilitatorAuth = buildFacilitatorAuthHeaders();
const resourceServer = new x402ResourceServer(
  new HTTPFacilitatorClient({ url: FACILITATOR, ...(facilitatorAuth ? { createAuthHeaders: facilitatorAuth } : {}) }),
).register(NET.id, new ExactSvmScheme());

const offer = (price, description) => ({
  accepts: [{ scheme: "exact", price, network: NET.id, payTo: PAY_TO, maxTimeoutSeconds: 120 }],
  description,
  mimeType: "application/json",
});

const KMA_KEY = (process.env.KMA_AUTH_KEY || "").trim();
const DATA_GO_KR_KEY = decodeServiceKey((process.env.DATA_GO_KR_KEY || "").trim());

/** 공공데이터포털 Encoding 키(%XX 포함)를 URLSearchParams 가 이중 인코딩하지 않도록 한 번만 푼다. */
export function decodeServiceKey(raw) {
  if (!raw || !/%[0-9A-Fa-f]{2}/.test(raw)) return raw;
  try {
    return decodeURIComponent(raw);
  } catch {
    return raw;
  }
}

/** 엔드포인트별 신선도(초) — 원본 데이터의 갱신 주기. 묶음은 가장 짧은 것(혼잡)을 따른다. */
export const FRESH_SECS = {
  "/wave": 30 * 60,
  "/tide": 12 * 3600,
  "/congestion": 15 * 60,
  "/busan-arrival-brief": 15 * 60,
};

/** 따로 살 때 값의 합보다 싸게 — 결제 세 번이 한 번이 된다. */
export const PRICES = {
  "/wave": "$0.01",
  "/tide": "$0.01",
  "/congestion": "$0.05",
  "/busan-arrival-brief": "$0.06",
};
// 부산 인근 두 지점: 거제도 부이(파고 있음) · 부산 조위관측소(파고 없음, 바람·수온·기압).
const WAVE_STATIONS = [
  { id: "22104", name: "거제도 부이" },
  { id: "158650", name: "부산" },
];
// 기상청 해양관측 명세(02-marine-obs/01-marine-integrated-obs.yml)의 출력 칸 순서.
const SEA_OBS_COLS = ["TP", "TM", "STN_ID", "STN_KO", "LON", "LAT", "WH", "WD", "WS", "WS_GST", "TW", "TA", "PA", "HM"];

/** 결측(-99 류)·빈 칸·숫자 아님 → null. 명세에 결측 표기가 없어 «-90 이하» 를 결측으로 본다.
 *  `Number("")` 는 0 이라 빈 칸을 먼저 거른다 — 안 그러면 비어 있는 파고가 «0 m» 로 팔린다. */
export function num(v) {
  if (v == null || String(v).trim() === "") return null;
  const n = Number(v);
  return Number.isFinite(n) && n > -90 ? n : null;
}

/** KST yyyymmddhhmi — sea_obs 는 이 시각에 가장 가까운 생산 시각(HH:00·HH:30)의 자료를 준다. */
function kstStamp(d = new Date()) {
  const k = new Date(d.getTime() + 9 * 3600 * 1000);
  return k.toISOString().slice(0, 16).replace(/[-T:]/g, "");
}

/** KST 날짜 yyyymmdd (offsetDays 로 어제·내일 등 이동). */
function kstDate(d = new Date(), offsetDays = 0) {
  const k = new Date(d.getTime() + (9 + offsetDays * 24) * 3600 * 1000);
  return k.toISOString().slice(0, 10).replace(/-/g, "");
}

function formatYmd(ymd) {
  return `${ymd.slice(0, 4)}-${ymd.slice(4, 6)}-${ymd.slice(6, 8)}`;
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
    const cells = line.includes(",") ? line.split(",").map((c) => c.trim()) : line.split(/\s+/);
    // 기상청 typ01 응답은 줄 끝에 빈 칸·`=` 꼬리가 붙기도 한다 — 칸이 **넘칠 때만** 떼어 낸다.
    // 칸 수가 맞는데 마지막이 비었으면 그건 꼬리가 아니라 비어 있는 마지막 칸(결측)이다 — 떼면 줄 전체를 버리게 된다.
    while (cells.length > cols.length && (cells.at(-1) === "" || cells.at(-1) === "=")) cells.pop();
    // 칸 수가 정확히 맞는 줄만 — 지점명에 공백이 든 고정길이 줄은 칸이 **넘쳐** 값이 한 칸씩 밀린다.
    if (cells.length !== cols.length) continue;
    const row = Object.fromEntries(cols.map((c, i) => [c, cells[i]]));
    rows.push(row);
  }
  return rows;
}

async function liveWave() {
  if (!KMA_KEY) throw new Error("KMA_AUTH_KEY 가 설정되지 않음");
  const out = [];
  for (const st of WAVE_STATIONS) {
    const url = new URL("https://apihub.kma.go.kr/api/typ01/url/sea_obs.php");
    url.search = new URLSearchParams({ tm: kstStamp(), stn: st.id, help: "0", authKey: KMA_KEY }).toString();
    const res = await fetch(url, { signal: AbortSignal.timeout(8000) });
    // 오류는 JSON {code, message} — 키 값이 섞이지 않게 상태 코드만 말한다.
    if (!res.ok) throw new Error(`기상청 API HTTP ${res.status}`);
    const row = parseSeaObs(await res.text()).find((r) => r.STN_ID === st.id);
    if (!row) throw new Error(`기상청 응답에 지점 ${st.id} 가 없음`);
    out.push({
      id: st.id,
      name: st.name,
      observed_at_kst: row.TM ?? null,
      wave_height_m: num(row.WH),
      wind_dir_deg: num(row.WD),
      wind_speed_ms: num(row.WS),
      water_temp_c: num(row.TW),
      pressure_hpa: num(row.PA),
    });
  }
  return out;
}

const TIDE_STATION = { code: "DT_0005", name: "부산" };

/**
 * 국립해양조사원 조석예보(고·저조, 15156018) JSON 응답을 표준 events 배열로 변환.
 * `{ header, body }` 와 `{ response: { header, body } }` 두 껍질을 다 받는다.
 */
export function parseTideFcst(payload) {
  const root = payload?.response ?? payload;
  const code = String(root?.header?.resultCode ?? "");
  if (code !== "00") {
    const msg = String(root?.header?.resultMsg ?? "알 수 없는 오류").trim();
    throw new Error(`국립해양조사원 API 오류(${code || "unknown"}): ${msg}`);
  }
  const rawItem = root?.body?.items?.item;
  const items = Array.isArray(rawItem) ? rawItem : rawItem ? [rawItem] : [];
  const events = [];
  let date = null;
  for (const it of items) {
    const extr = String(it?.extrSe ?? "").trim();
    const type =
      extr === "1" || extr === "3" || extr.includes("고조")
        ? "high"
        : extr === "2" || extr === "4" || extr.includes("저조")
          ? "low"
          : null;
    const m = String(it?.predcDt ?? "").match(/(\d{4}-\d{2}-\d{2})[T\s]+(\d{2}:\d{2})/);
    const rawH = it?.predcTdlvVl;
    const height = rawH != null && String(rawH).trim() !== "" ? Number(rawH) : NaN;
    if (!type || !m || !Number.isFinite(height)) continue;
    if (!date) date = m[1];
    events.push({ type, time: m[2], height_cm: Math.round(height) });
  }
  events.sort((a, b) => a.time.localeCompare(b.time));
  if (events.length === 0) throw new Error("국립해양조사원 응답에 조석 예보가 없음");
  return { date, events };
}

async function liveTide(dateYmd = kstDate()) {
  if (!DATA_GO_KR_KEY) throw new Error("DATA_GO_KR_KEY 가 설정되지 않음");
  const url = new URL("https://apis.data.go.kr/1192136/tideFcstHghLw/GetTideFcstHghLwApiService");
  url.search = new URLSearchParams({
    serviceKey: DATA_GO_KR_KEY,
    obsCode: TIDE_STATION.code,
    reqDate: dateYmd,
    type: "json",
    pageNo: "1",
    numOfRows: "10",
  }).toString();
  const res = await fetch(url, { signal: AbortSignal.timeout(8000) });
  if (!res.ok) throw new Error(`국립해양조사원 API HTTP ${res.status}`);
  const text = await res.text();
  let json;
  try {
    json = JSON.parse(text);
  } catch {
    const errCode = xmlTag(text, "returnReasonCode") || xmlTag(text, "resultCode");
    const errMsg = xmlTag(text, "errMsg") || xmlTag(text, "returnAuthMsg") || xmlTag(text, "resultMsg");
    throw new Error(`국립해양조사원 응답 형식 오류${errCode ? `(${errCode})` : ""}${errMsg ? `: ${errMsg}` : ""}`);
  }
  const parsed = parseTideFcst(json);
  return {
    source: "khoa",
    provider: "국립해양조사원 조석예보(고·저조)",
    station: TIDE_STATION,
    port: "부산항",
    date: parsed.date ?? formatYmd(dateYmd),
    timezone: "Asia/Seoul",
    fetched_at: now(),
    events: parsed.events,
  };
}

const BUSAN_PORT_CODE = "020";
const VSSL_PAGE_SIZE = 50;
const MAX_VSSL_PAGES = 4;
const ANCHORAGE_RE = /박지|묘박|정박/;
const REQ_PRIORITY = { 최종: 3, 변경: 2, 최초: 1 };

const XML_ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };

function decodeXmlEntities(s) {
  return s.replace(/&(amp|lt|gt|quot|apos);/g, (_, k) => XML_ENTITIES[k]);
}

function xmlTag(xml, name) {
  const m = String(xml).match(new RegExp(`<${name}(?:\\s[^>]*)?>([\\s\\S]*?)</${name}>`));
  return m ? decodeXmlEntities(m[1].trim()) : "";
}

/** ISO-8601(`2026-12-06T00:01:00+09:00`) 또는 오프셋 없는 KST(`2026-12-06 13:00:00`·`2026-12-06T13:00:00`) → epoch ms. */
export function parseKstMs(raw) {
  const s = String(raw ?? "").trim();
  if (!s) return null;
  const normalized = s.replace(/^(\d{4}-\d{2}-\d{2})\s+(\d{2}:\d{2})/, "$1T$2");
  const hasTz = /(?:Z|[+-]\d{2}:?\d{2})$/i.test(normalized);
  const iso = !hasTz && /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/.test(normalized) ? `${normalized}+09:00` : normalized;
  const ms = Date.parse(iso);
  return Number.isFinite(ms) ? ms : null;
}

/**
 * 해양수산부 선박운항정보(VsslEtrynd5/Info5, 15006353) XML 한 페이지를 파싱한다.
 * 선박(`<item>`)마다 입항·출항 `<detail>` 이 여러 건 붙으므로 신고 구분(최종>변경>최초) 순으로 대표 행을 고른다.
 */
export function parseVsslXml(xml) {
  const text = String(xml);
  const code = xmlTag(text, "resultCode");
  if (code !== "00") {
    const errCode = code || xmlTag(text, "returnReasonCode") || "unknown";
    const errMsg = xmlTag(text, "resultMsg") || xmlTag(text, "returnAuthMsg") || xmlTag(text, "errMsg") || "알 수 없는 오류";
    throw new Error(`해양수산부 선박운항 API 오류(${errCode}): ${errMsg}`);
  }
  const totalCount = Number(xmlTag(text, "totalCount")) || 0;
  const vessels = [];
  for (const m of text.matchAll(/<item(?:\s[^>]*)?>([\s\S]*?)<\/item>/g)) {
    const body = m[1];
    const details = [...body.matchAll(/<detail(?:\s[^>]*)?>([\s\S]*?)<\/detail>/g)].map((dm) => ({
      reqstSeNm: xmlTag(dm[1], "reqstSeNm"),
      etryndNm: xmlTag(dm[1], "etryndNm"),
      etryptMs: parseKstMs(xmlTag(dm[1], "etryptDt")),
      tkoffMs: parseKstMs(xmlTag(dm[1], "tkoffDt")),
      facility: xmlTag(dm[1], "laidupFcltyNm"),
    }));
    const pick = (dir) =>
      details
        .filter((d) => d.etryndNm === dir)
        .sort((a, b) => (REQ_PRIORITY[b.reqstSeNm] ?? 0) - (REQ_PRIORITY[a.reqstSeNm] ?? 0))[0] ?? null;
    const arr = pick("입항");
    const dep = pick("출항");
    vessels.push({
      clsgn: xmlTag(body, "clsgn"),
      name: xmlTag(body, "vsslNm"),
      kind: xmlTag(body, "vsslKndNm"),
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
  return { totalCount, vessels };
}

/** 세부 선석 번호(`신항 3부두 4선석`)를 터미널 단위(`신항 3부두`)로 묶는다. 박지(정박지)는 그대로 둔다. */
export function facilityGroup(name) {
  const s = String(name ?? "").trim();
  if (!s) return "기타";
  if (ANCHORAGE_RE.test(s)) return s;
  const stripped = s.replace(/\s*\d+(?:\s*[-~]\s*\d+)?\s*선석.*$/, "").trim();
  return stripped || s;
}

/** 선박 목록을 기준 시각(`nowMs`)의 재항·정박지·입항예정 집계로 정리한다.
 *  - 출항은 `depStatus === "최종"` 이고 출항 시각이 지난 경우만 확정 출항으로 제외한다(최초·변경 예정 출항은 미확정 출항으로 별도 집계).
 *  - 입항 상세 시각을 전혀 읽을 수 없는 행이 전체를 차지하면 빈 0척 응답을 팔지 않도록 예외를 던진다. */
export function summarizeCongestion(vessels, nowMs = Date.now(), meta = {}) {
  const seen = new Set();
  const anchorMap = new Map();
  const termMap = new Map();
  let inPort = 0;
  let confirmedInPort = 0;
  let anchorageInPort = 0;
  let scheduled = 0;
  let unconfirmedDepartures = 0;
  let unclassified = 0;
  let classified = 0;
  let counted = 0;

  for (const v of vessels) {
    const key = `${v.clsgn || v.name}|${v.etryptMs ?? ""}|${v.facility}`;
    if (seen.has(key)) continue;
    seen.add(key);
    counted += 1;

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
  const totalReported = meta.total_reported ?? counted;
  return {
    source: "mof",
    provider: "해양수산부 선박운항정보(Port-MIS)",
    port: "부산항",
    window_kst: meta.window_kst ?? null,
    fetched_at: meta.fetched_at ?? now(),
    summary: {
      total_reported: totalReported,
      fetched_vessels: counted,
      truncated: totalReported > counted,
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

async function fetchVsslPage(sde, ede, pageNo) {
  const url = new URL("https://apis.data.go.kr/1192000/VsslEtrynd5/Info5");
  url.search = new URLSearchParams({
    serviceKey: DATA_GO_KR_KEY,
    prtAgCd: BUSAN_PORT_CODE,
    sde,
    ede,
    deGb: "I",
    numOfRows: String(VSSL_PAGE_SIZE),
    pageNo: String(pageNo),
  }).toString();
  const res = await fetch(url, { signal: AbortSignal.timeout(8000) });
  if (!res.ok) throw new Error(`해양수산부 선박운항 API HTTP ${res.status}`);
  return parseVsslXml(await res.text());
}

async function liveCongestion() {
  if (!DATA_GO_KR_KEY) throw new Error("DATA_GO_KR_KEY 가 설정되지 않음");
  const nowDate = new Date();
  const sde = kstDate(nowDate, -1);
  const ede = kstDate(nowDate, 0);
  const first = await fetchVsslPage(sde, ede, 1);
  const pages = Math.min(MAX_VSSL_PAGES, Math.max(1, Math.ceil(first.totalCount / VSSL_PAGE_SIZE)));
  const rest =
    pages > 1
      ? await Promise.all(Array.from({ length: pages - 1 }, (_, i) => fetchVsslPage(sde, ede, i + 2)))
      : [];
  const allVessels = [first, ...rest].flatMap((p) => p.vessels);
  return summarizeCongestion(allVessels, nowDate.getTime(), {
    window_kst: { from: formatYmd(sde), to: formatYmd(ede) },
    total_reported: first.totalCount,
    fetched_at: now(),
  });
}

const app = express();
// ETag 를 끈다 — 구매자가 If-None-Match 를 보내면 Express 가 304(빈 본문)를 내고, 304 는 400 미만이라 결제 미들웨어가
// 정산한다. 빈 본문에 돈을 받지 않게.
app.set("etag", false);

// 무료 카탈로그 — 에이전트가 무엇을 얼마에 살 수 있는지 먼저 본다.
app.get("/", (_req, res) => {
  res.json({
    name: "budu-port",
    about: `부산항 업무용 데이터 — x402(솔라나 ${NET.label} USDC)로 건당 결제`,
    network: NET.id,
    mode: NET.key,
    payTo: PAY_TO,
    endpoints: [
      { path: "/wave", price: "0.01 USDC", data: "부산 인근 파고·풍속·수온 최신 관측", source: KMA_KEY ? "kma (기상청 API허브 해양관측)" : "sample (기상청 키 미설정)" },
      { path: "/tide", price: "0.01 USDC", data: "부산항 만조·간조 예보", source: DATA_GO_KR_KEY ? "khoa (국립해양조사원 조석예보)" : "sample (공공데이터포털 키 미설정)" },
      { path: "/congestion", price: "0.05 USDC", data: "부산항 최근 2일 입항 신고 기준 정박지·터미널별 선박 현황", source: DATA_GO_KR_KEY ? "mof (해양수산부 선박운항정보 Port-MIS)" : "sample (공공데이터포털 키 미설정)" },
      { path: "/busan-arrival-brief", price: "0.06 USDC", data: "입항 판단 묶음 — 파고·조석·혼잡을 한 번에(따로 사면 0.07 USDC, 결제 세 번)", source: "위 세 엔드포인트와 같음" },
    ],
    fresh_secs: FRESH_SECS,
    stats: "/stats (무료)",
    health: "/health (무료)",
  });
});

// 무료 상태 확인 — 클라우드 배포 헬스체크용.
app.get("/health", (_req, res) => {
  res.set("Cache-Control", "no-store");
  res.json({ ok: true, network: NET.id, mode: NET.key, uptime_secs: Math.floor(process.uptime()) });
});

// 무료 판매 통계 — 서버를 켠 뒤 엔드포인트별로 결제받고 내준 건수(메모리, 재시작하면 0).
const started = new Date().toISOString();
const sold = Object.fromEntries(Object.keys(PRICES).map((p) => [p, 0]));
app.get("/stats", (_req, res) => {
  res.set("Cache-Control", "no-store");
  res.json({ since: started, sold, prices: PRICES });
});
// 결제 미들웨어보다 앞 — 정산까지 끝나 200 으로 나간 응답만 센다(402·502 는 안 센다).
// 결제 미들웨어는 경로를 대소문자·끝 `/` 없이 맞추므로 셀 때도 그렇게 맞춘다.
// 200 이 아닌 응답(정산 실패 402 등)엔 핸들러가 단 신선도를 지우고 no-store — 실패 응답을 보관하게 하지 않는다.
app.use((req, res, next) => {
  const path = req.path.toLowerCase().replace(/\/+$/, "");
  if (req.method === "GET" && path in sold) {
    res.on("finish", () => {
      if (res.statusCode === 200) sold[path] += 1;
    });
    const writeHead = res.writeHead;
    res.writeHead = function (code, ...rest) {
      if ((typeof code === "number" ? code : res.statusCode) !== 200) res.setHeader("Cache-Control", "no-store");
      return writeHead.call(this, code, ...rest);
    };
  }
  next();
});

app.use(
  paymentMiddleware(
    {
      "GET /wave": offer(PRICES["/wave"], KMA_KEY ? "부산 인근 파고·풍속 최신 관측 (기상청)" : "부산 인근 파고·풍속 최신 관측 (샘플)"),
      "GET /tide": offer(PRICES["/tide"], DATA_GO_KR_KEY ? "부산항 만조·간조 예보 (국립해양조사원)" : "부산항 만조·간조 예보 (샘플)"),
      "GET /congestion": offer(
        PRICES["/congestion"],
        DATA_GO_KR_KEY ? "부산항 정박지·터미널별 재항 선박 현황 (해양수산부)" : "부산항 터미널별 대기 선박·예상 대기 시간 (샘플)",
      ),
      "GET /busan-arrival-brief": offer(PRICES["/busan-arrival-brief"], "부산항 입항 판단 묶음 — 파고·조석·혼잡 한 번에"),
    },
    resourceServer,
  ),
);

const now = () => new Date().toISOString();

/** 응답에 신선도를 단다 — 성공(200)일 때만 부른다. 오류엔 달지 않는다(오류를 보관하게 하지 않는다). */
function fresh(res, path) {
  res.set("Cache-Control", `max-age=${FRESH_SECS[path]}`);
}

const WAVE_FAILED = "기상청 관측을 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";
const TIDE_FAILED = "국립해양조사원 조석 예보를 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";
const CONGESTION_FAILED = "해양수산부 선박운항 정보를 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";
const BRIEF_FAILED = "부산항 실데이터를 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";

/** 502 detail 에 인증키·쿼리 파라미터 값이 절대 섞이지 않게 마스킹한다. */
export function safeErrorDetail(err, secrets = [KMA_KEY, DATA_GO_KR_KEY, FACILITATOR_API_KEY, FACILITATOR_AUTH_HEADER]) {
  let msg = String(err?.message ?? err);
  for (const s of secrets) {
    if (!s) continue;
    msg = msg.split(s).join("[REDACTED]");
    const enc = encodeURIComponent(s);
    if (enc !== s) msg = msg.split(enc).join("[REDACTED]");
  }
  return msg.replace(/([?&](?:serviceKey|authKey)=)[^&\s]+/gi, "$1[REDACTED]");
}

/** 파고 데이터. 키가 없으면 처음부터 «샘플» 로 팔았다(402 설명·카탈로그) → 샘플.
 *  키가 있으면 «기상청» 으로 팔았다 — 실패하면 샘플로 바꿔치지 않고 던진다(호출자가 502). */
async function waveData() {
  if (!KMA_KEY) return sampleWave("KMA_AUTH_KEY 가 설정되지 않음");
  return { source: "kma", provider: "기상청 API허브 해양관측(sea_obs)", fetched_at: now(), stations: await liveWave() };
}

app.get("/wave", async (_req, res) => {
  // @x402/express 2.30.0 은 핸들러가 400 이상으로 답하면 정산을 취소한다(handler_failed, dist/esm/index.mjs 실측) → 구매자 돈은 안 나간다.
  try {
    const data = await waveData();
    fresh(res, "/wave");
    res.json(data);
  } catch (e) {
    res.status(502).json({ error: WAVE_FAILED, detail: safeErrorDetail(e) });
  }
});

function sampleWave(liveError) {
  return {
    source: "sample",
    live_error: liveError,
    observed_at: now(),
    stations: [
      { id: "22104", name: "거제도 부이", wave_height_m: 1.2, wind_speed_ms: 6.4 },
      { id: "158650", name: "부산", wave_height_m: null, wind_speed_ms: 5.1, note: "파고 관측 없는 지점" },
    ],
  };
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
  const dt = new Date(Date.UTC(Number(y), Number(mo) - 1, Number(d)));
  if (dt.getUTCFullYear() !== Number(y) || dt.getUTCMonth() + 1 !== Number(mo) || dt.getUTCDate() !== Number(d)) return null;
  return `${y}${mo}${d}`;
}

function sampleTide(liveError, dateYmd = kstDate()) {
  return {
    source: "sample",
    live_error: liveError,
    port: "부산항",
    // 부산항 물때는 한국 날짜로 읽는다 — UTC 로 자르면 한국 오전 9시 전엔 어제 날짜가 나왔다.
    date: formatYmd(dateYmd),
    timezone: "Asia/Seoul",
    events: [
      { type: "high", time: "04:12", height_cm: 118 },
      { type: "low", time: "10:31", height_cm: 12 },
      { type: "high", time: "16:47", height_cm: 109 },
      { type: "low", time: "22:58", height_cm: 25 },
    ],
  };
}

async function tideData(dateYmd = kstDate()) {
  if (!DATA_GO_KR_KEY) return sampleTide("DATA_GO_KR_KEY 가 설정되지 않음", dateYmd);
  return liveTide(dateYmd);
}

app.get("/tide", async (req, res) => {
  const dateYmd = parseQueryDate(req.query.date);
  if (!dateYmd) {
    res.status(400).json({ error: "date 형식이 올바르지 않아요 (YYYY-MM-DD 또는 YYYYMMDD) — 결제는 정산되지 않습니다." });
    return;
  }
  try {
    const data = await tideData(dateYmd);
    fresh(res, "/tide");
    res.json(data);
  } catch (e) {
    res.status(502).json({ error: TIDE_FAILED, detail: safeErrorDetail(e) });
  }
});

function sampleCongestion(liveError) {
  return {
    source: "sample",
    live_error: liveError,
    notice: "공공데이터포털 인증키(DATA_GO_KR_KEY)가 설정되지 않아 시연용 샘플을 반환합니다.",
    terminals: [
      { name: "신항 1부두", waiting_vessels: 3, est_wait_hours: 6 },
      { name: "신항 3부두", waiting_vessels: 1, est_wait_hours: 2 },
      { name: "북항 신선대", waiting_vessels: 4, est_wait_hours: 9 },
    ],
  };
}

async function congestionData() {
  if (!DATA_GO_KR_KEY) return sampleCongestion("DATA_GO_KR_KEY 가 설정되지 않음");
  return liveCongestion();
}

app.get("/congestion", async (_req, res) => {
  try {
    const data = await congestionData();
    fresh(res, "/congestion");
    res.json(data);
  } catch (e) {
    res.status(502).json({ error: CONGESTION_FAILED, detail: safeErrorDetail(e) });
  }
});

/** 입항 판단 묶음 — 세 데이터를 그대로 담는다(가공 판단은 구매자 AI 몫). 각 칸의 `source` 가 진짜/샘플을 그대로 말한다. */
export async function arrivalBrief(wave = waveData, tide = tideData, congestion = congestionData) {
  const [w, t, c] = await Promise.all([wave(), tide(), congestion()]);
  return { port: "부산항", fetched_at: now(), wave: w, tide: t, congestion: c };
}

app.get("/busan-arrival-brief", async (_req, res) => {
  // 하나라도 못 가져오면 묶음 전체를 팔지 않는다(502 → 정산 취소) — 빠진 묶음을 온전한 값에 팔지 않는다.
  try {
    const brief = await arrivalBrief();
    fresh(res, "/busan-arrival-brief");
    res.json(brief);
  } catch (e) {
    res.status(502).json({ error: BRIEF_FAILED, detail: safeErrorDetail(e) });
  }
});

if (!NO_LISTEN) {
  app.listen(PORT, HOST, () => {
    console.log(
      `budu-port: http://${HOST}:${PORT}  network=${NET.key} (${NET.id})  payTo=${PAY_TO}  facilitator=${FACILITATOR}  wave=${KMA_KEY ? "kma" : "sample"}  tide=${DATA_GO_KR_KEY ? "khoa" : "sample"}  congestion=${DATA_GO_KR_KEY ? "mof" : "sample"}`,
    );
  });
}
