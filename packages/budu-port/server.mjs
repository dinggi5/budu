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
//    상대 날짜(오늘 물때·입항 묶음)는 다음 KST 자정까지만 캐시한다.
// 묶음: /busan-arrival-brief 는 파고·조석·혼잡을 한 번 결제로 판다(따로 사면 세 번 결제).
// 무료: / (카탈로그) · /stats (엔드포인트별 판매 건수) · /health (생존 확인) · /ready (결제 준비 확인).
//
// 실행(데브넷): `npm run setup-seller`(한 번) → `KMA_AUTH_KEY=… DATA_GO_KR_KEY=… npm start`
// 실행(메인넷): `NETWORK=mainnet PAY_TO=<솔라나주소> KMA_AUTH_KEY=… DATA_GO_KR_KEY=… npm start`

import crypto from "node:crypto";
import fs from "node:fs";
import { AsyncLocalStorage } from "node:async_hooks";
import express from "express";
import { isAddress, isSignature } from "@solana/kit";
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

const UPSTREAM_TIMEOUT_MS = 8000;
const BRIEF_DEADLINE_MS = 12000;
const MAX_UPSTREAM_BYTES = 2 * 1024 * 1024;
const SHUTDOWN_GRACE_MS = 15000;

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

/** base58 디코드 시 정확히 64바이트인 솔라나 거래 서명인지 확인(@solana/kit). */
export function isValidSolanaSignature(sig) {
  if (typeof sig !== "string") return false;
  try {
    return isSignature(sig.trim());
  } catch {
    return false;
  }
}

function isLoopbackHost(hostname) {
  return hostname === "127.0.0.1" || hostname === "localhost" || hostname === "::1" || hostname === "[::1]";
}

export function isPayAiHost(hostname) {
  const h = String(hostname ?? "").toLowerCase();
  return h === "payai.network" || h.endsWith(".payai.network");
}

/** 페이실리테이터 URL을 검증·정규화한다. 공백·사용자정보·쿼리·프래그먼트·비HTTPS(데브넷 로컬 제외)를 거부한다. */
export function validateFacilitatorUrl(raw, net = NETWORKS.devnet) {
  const hasExplicit = raw !== undefined;
  const trimmed = String(raw ?? "").trim();
  if (hasExplicit && raw !== "" && !trimmed) {
    throw new Error("FACILITATOR_URL 이 공백뿐입니다 — 유효한 HTTPS URL 을 지정하거나 비워 두세요.");
  }
  const target = trimmed || net.defaultFacilitator;
  let parsed;
  try {
    parsed = new URL(target);
  } catch {
    throw new Error("FACILITATOR_URL 형식이 올바르지 않습니다.");
  }
  if (parsed.username || parsed.password || parsed.search || parsed.hash) {
    throw new Error("FACILITATOR_URL 에 사용자 정보·쿼리·프래그먼트를 넣을 수 없습니다.");
  }
  const allowHttp = net.key === "devnet" && isLoopbackHost(parsed.hostname);
  if (parsed.protocol !== "https:" && !(allowHttp && parsed.protocol === "http:")) {
    throw new Error("FACILITATOR_URL 은 HTTPS 여야 합니다(데브넷 로컬 테스트만 HTTP 허용).");
  }
  const path = parsed.pathname.replace(/\/+$/, "");
  return `${parsed.origin}${path}`;
}

/** 선택적 공개 오리진(PUBLIC_URL) 검증 — 프록시 뒤에서 결제 요청서 resource URL 을 고정할 때 사용. */
export function validatePublicUrl(raw, net = NETWORKS.devnet) {
  const trimmed = String(raw ?? "").trim();
  if (!trimmed) return "";
  let parsed;
  try {
    parsed = new URL(trimmed);
  } catch {
    throw new Error("PUBLIC_URL 형식이 올바르지 않습니다.");
  }
  if (parsed.username || parsed.password || parsed.search || parsed.hash) {
    throw new Error("PUBLIC_URL 에 사용자 정보·쿼리·프래그먼트를 넣을 수 없습니다.");
  }
  const allowHttp = net.key === "devnet" && isLoopbackHost(parsed.hostname);
  if (parsed.protocol !== "https:" && !(allowHttp && parsed.protocol === "http:")) {
    throw new Error("PUBLIC_URL 은 HTTPS 여야 합니다(데브넷 로컬 테스트만 HTTP 허용).");
  }
  return `${parsed.origin}${parsed.pathname.replace(/\/+$/, "")}`;
}

/** 포트·호스트 검증. 공백 포트(0으로 오변환)·범위 밖 숫자를 거부한다. */
export function parseListenConfig(rawPort, rawHost) {
  const host = String(rawHost ?? "0.0.0.0").trim();
  if (!host || /\s/.test(host)) {
    throw new Error("HOST 가 비어 있거나 공백을 포함합니다.");
  }
  let port = 4021;
  if (rawPort !== undefined && rawPort !== "") {
    const s = String(rawPort).trim();
    if (!/^\d+$/.test(s)) {
      throw new Error(`PORT 가 올바른 정수가 아닙니다: "${rawPort}"`);
    }
    port = Number(s);
    if (!Number.isSafeInteger(port) || port < 0 || port > 65535) {
      throw new Error(`PORT 범위가 올바르지 않습니다(0~65535): "${rawPort}"`);
    }
  }
  return { host, port };
}

/** PayAI PKCS#8 DER(base64, 선택적 `payai_sk_` 접두) Ed25519 비밀키를 로드한다. */
export function loadPayAiPrivateKey(rawSecret) {
  const s = String(rawSecret ?? "").trim();
  const b64 = s.startsWith("payai_sk_") ? s.slice("payai_sk_".length) : s;
  if (!b64) throw new Error("PAYAI_API_KEY_SECRET 이 비어 있습니다.");
  let keyObj;
  try {
    keyObj = crypto.createPrivateKey({ key: Buffer.from(b64, "base64"), format: "der", type: "pkcs8" });
  } catch {
    throw new Error("PAYAI_API_KEY_SECRET 은 base64 PKCS#8 DER 형식의 Ed25519 비밀키여야 합니다.");
  }
  if (keyObj.asymmetricKeyType !== "ed25519") {
    throw new Error("PAYAI_API_KEY_SECRET 이 Ed25519 키가 아닙니다.");
  }
  return keyObj;
}

/** PayAI 프로토콜 규격의 단기 Ed25519(EdDSA) JWT를 발급한다(기본 유효기간 120초). */
export function createPayAiJwt(keyId, privateKey, nowSec = Math.floor(Date.now() / 1000), ttlSec = 120) {
  const header = Buffer.from(JSON.stringify({ alg: "EdDSA", typ: "JWT", kid: keyId })).toString("base64url");
  const payload = Buffer.from(
    JSON.stringify({
      sub: keyId,
      iss: "payai-merchant",
      iat: nowSec,
      exp: nowSec + ttlSec,
      jti: crypto.randomUUID(),
    }),
  ).toString("base64url");
  const input = `${header}.${payload}`;
  const sig = crypto.sign(null, Buffer.from(input, "utf8"), privateKey).toString("base64url");
  return `${input}.${sig}`;
}

/**
 * 페이실리테이터 인증 헤더 생성기(`verify` · `settle` · `supported`).
 * - PayAI(`PAYAI_API_KEY_ID` + `PAYAI_API_KEY_SECRET`): 단기 Ed25519 JWT(120초, 만료 30초 전 자동 갱신).
 * - 일반 페이실리테이터(`FACILITATOR_AUTH_HEADER` 또는 `FACILITATOR_API_KEY`): 고정 헤더(PayAI 호스트에는 사용 금지).
 */
export function buildFacilitatorAuthHeaders(
  apiKey = "",
  authHeader = "",
  opts = {},
) {
  const payAiId = String(opts.payAiKeyId ?? "").trim();
  const payAiSecret = String(opts.payAiKeySecret ?? "").trim();
  const facilitatorUrl = String(opts.facilitatorUrl ?? "").trim();
  const targetIsPayAi = facilitatorUrl ? isPayAiHost(new URL(facilitatorUrl).hostname) : false;

  // PayAI 호스트일 때만 PayAI JWT 키를 사용한다 — 일반 페이실리테이터로 전환 시 PayAI JWT 를 보내지 않는다.
  if (targetIsPayAi) {
    if ((payAiId && !payAiSecret) || (!payAiId && payAiSecret)) {
      throw new Error("PayAI 인증에는 PAYAI_API_KEY_ID 와 PAYAI_API_KEY_SECRET 둘 다 필요합니다.");
    }
    if (payAiId && payAiSecret) {
      const privateKey = loadPayAiPrivateKey(payAiSecret);
      const ttlSec = 120;
      const refreshMarginSec = 30;
      let cachedToken = "";
      let cachedExp = 0;
      const getToken = () => {
        const nowSec = Math.floor(Date.now() / 1000);
        if (!cachedToken || nowSec >= cachedExp - refreshMarginSec) {
          cachedToken = createPayAiJwt(payAiId, privateKey, nowSec, ttlSec);
          cachedExp = nowSec + ttlSec;
        }
        return cachedToken;
      };
      return async () => {
        const h = { Authorization: `Bearer ${getToken()}` };
        return { verify: h, settle: h, supported: h };
      };
    }
    if (String(apiKey ?? "").trim() || String(authHeader ?? "").trim()) {
      throw new Error(
        "PayAI 페이실리테이터는 고정 API 키/헤더 대신 단기 Ed25519 JWT 를 요구합니다 — PAYAI_API_KEY_ID 와 PAYAI_API_KEY_SECRET 을 설정하세요.",
      );
    }
    return undefined;
  }

  const staticKey = String(apiKey ?? "").trim();
  const staticHeader = String(authHeader ?? "").trim();
  const value = staticHeader || (staticKey ? `Bearer ${staticKey}` : "");
  if (!value) return undefined;
  const h = { Authorization: value };
  return async () => ({ verify: h, settle: h, supported: h });
}

/** 데브넷 `.seller-devnet.json` 을 안전하게 읽어 스키마·파일 종류·주소를 검증한다. */
export function readDevnetSellerAddress(fileUrl) {
  const stat = fs.lstatSync(fileUrl);
  if (!stat.isFile()) {
    throw new Error("데브넷 판매자 파일이 일반 파일이 아닙니다(심볼릭 링크 등 금지).");
  }
  let parsed;
  try {
    parsed = JSON.parse(fs.readFileSync(fileUrl, "utf8"));
  } catch {
    throw new Error("데브넷 판매자 파일(.seller-devnet.json)의 JSON 형식이 손상되었습니다.");
  }
  if (!parsed || typeof parsed !== "object" || parsed.cluster !== "devnet") {
    throw new Error("데브넷 판매자 파일의 cluster 값이 devnet 이 아닙니다.");
  }
  if (!isValidSolanaAddress(parsed.address)) {
    throw new Error("데브넷 판매자 파일의 address 가 올바른 솔라나 주소가 아닙니다.");
  }
  return parsed.address.trim();
}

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

const PAID_PATHS = Object.keys(PRICES);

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

function formatYmd(ymd) {
  return `${ymd.slice(0, 4)}-${ymd.slice(4, 6)}-${ymd.slice(6, 8)}`;
}

function isValidCalendarDate(y, mo, d) {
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
    while (cells.length > cols.length && (cells.at(-1) === "" || cells.at(-1) === "=")) cells.pop();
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

/** 업스트림 응답 본문을 바이트 상한 안에서 읽는다. 비정상 상태 응답은 본문을 취소해 소켓을 해제한다. */
async function readTextWithLimit(res, maxBytes = MAX_UPSTREAM_BYTES, label = "업스트림") {
  if (!res.body) return "";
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
  return Buffer.concat(chunks).toString("utf8");
}

function combineSignals(parentSignal, timeoutMs) {
  const timeoutSignal = AbortSignal.timeout(timeoutMs);
  return parentSignal ? AbortSignal.any([parentSignal, timeoutSignal]) : timeoutSignal;
}

const TIDE_STATION = { code: "DT_0005", name: "부산" };

/**
 * 국립해양조사원 조석예보(고·저조, 15156018) JSON 응답을 표준 events 배열로 변환.
 * `{ header, body }` 와 `{ response: { header, body } }` 두 껍질을 다 받는다.
 * expectedDateYmd(`YYYYMMDD`)를 넘기면 해당 날짜의 유효한 시각(00:00~23:59)만 채택한다.
 */
export function parseTideFcst(payload, expectedDateYmd = null) {
  const root = payload?.response ?? payload;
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

function xmlTag(xml, name) {
  const m = String(xml).match(new RegExp(`<${name}(?:\\s[^>]*)?>([\\s\\S]*?)</${name}>`));
  return m ? unwrapXmlText(m[1]) : "";
}

function xmlSection(xml, name) {
  const m = String(xml).match(new RegExp(`<${name}(?:\\s[^>]*)?>([\\s\\S]*?)</${name}>`));
  return m ? m[1] : null;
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

/**
 * 해양수산부 선박운항정보(VsslEtrynd5/Info5, 15006353) XML 한 페이지를 파싱한다.
 * DTD/외부 엔티티를 거부하고, header/body 경로와 `totalCount` 정수 형식을 엄격히 검사한다.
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

/** 502 detail·로그에 인증키·토큰·쿼리 파라미터 값이 절대 섞이지 않게 마스킹한다. */
export function safeErrorDetail(err, secrets = []) {
  let msg = String(err?.message ?? err);
  const expanded = new Set();
  for (const s of secrets) {
    if (!s || typeof s !== "string") continue;
    const trimmed = s.trim();
    if (!trimmed) continue;
    expanded.add(trimmed);
    const enc = encodeURIComponent(trimmed);
    if (enc !== trimmed) expanded.add(enc);
    const dec = decodeServiceKey(trimmed);
    if (dec !== trimmed) {
      expanded.add(dec);
      const decEnc = encodeURIComponent(dec);
      if (decEnc !== dec) expanded.add(decEnc);
    }
    if (/^Bearer\s+/i.test(trimmed)) {
      const bare = trimmed.replace(/^Bearer\s+/i, "").trim();
      if (bare) expanded.add(bare);
    }
  }
  for (const s of expanded) {
    msg = msg.split(s).join("[REDACTED]");
  }
  msg = msg.replace(/([?&](?:serviceKey|authKey|apiKey|api_key|token|key)=)[^&\s]+/gi, "$1[REDACTED]");
  msg = msg.replace(/(Bearer\s+)[A-Za-z0-9._~+/=-]+/gi, "$1[REDACTED]");
  return msg.slice(0, 240);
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

const now = () => new Date().toISOString();

const WAVE_FAILED = "기상청 관측을 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";
const TIDE_FAILED = "국립해양조사원 조석 예보를 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";
const CONGESTION_FAILED = "해양수산부 선박운항 정보를 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";
const BRIEF_FAILED = "부산항 실데이터를 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";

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

function sampleTide(liveError, dateYmd = kstDate()) {
  return {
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
}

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

/** 입항 판단 묶음 — 세 데이터를 병렬로 조회하며, 하나라도 실패하면 형제 요청을 즉시 취소하고 실패한다. */
export async function arrivalBrief(wave, tide, congestion, parentSignal = null) {
  const ac = new AbortController();
  const onParentAbort = () => ac.abort(parentSignal.reason);
  if (parentSignal) {
    if (parentSignal.aborted) ac.abort(parentSignal.reason);
    else parentSignal.addEventListener("abort", onParentAbort, { once: true });
  }
  const timer = setTimeout(() => ac.abort(new Error("입항 묶음 조회 시간 초과")), BRIEF_DEADLINE_MS);
  try {
    const [w, t, c] = await Promise.all([wave(ac.signal), tide(ac.signal), congestion(ac.signal)]);
    return { port: "부산항", fetched_at: now(), wave: w, tide: t, congestion: c };
  } catch (e) {
    ac.abort(e);
    throw e;
  } finally {
    clearTimeout(timer);
    parentSignal?.removeEventListener("abort", onParentAbort);
  }
}

/** 페이실리테이터 클라이언트를 감싸 정산 응답(네트워크·솔라나 서명)을 검증하고 오류 원문 노출을 막는다.
 *  `SettleError`(예: `settlement_pending`)와 `VerifyError` 는 SDK 재시도·프로토콜 처리가 유지되도록
 *  타입·사유·검증된 거래 서명은 보존하고 진단 문구만 정리한다. */
export function wrapFacilitatorClient(client, net, secrets = [], hooks = {}) {
  const safeReason = (raw, fallback) => {
    const s = String(raw ?? "").trim();
    return /^[a-z0-9_.:-]{1,64}$/i.test(s) ? s : fallback;
  };
  return {
    async getSupported() {
      try {
        return await client.getSupported();
      } catch (e) {
        console.error("facilitator supported error:", safeErrorDetail(e, secrets));
        throw new Error("페이실리테이터 지원 정보를 확인하지 못했습니다.");
      }
    },
    async verify(paymentPayload, paymentRequirements) {
      let res;
      try {
        res = await client.verify(paymentPayload, paymentRequirements);
      } catch (e) {
        console.error("facilitator verify error:", safeErrorDetail(e, secrets));
        if (e instanceof Error && e.name === "VerifyError") {
          const reason = safeReason(e.invalidReason, "invalid_payment");
          e.invalidReason = reason;
          e.invalidMessage = undefined;
          e.message = reason;
          throw e;
        }
        throw new Error("결제 검증 중 페이실리테이터 오류가 발생했습니다.");
      }
      if (res && !res.isValid) {
        return {
          isValid: false,
          invalidReason: safeReason(res.invalidReason, "invalid_payment"),
          ...(res.payer ? { payer: res.payer } : {}),
        };
      }
      return res;
    },
    async settle(paymentPayload, paymentRequirements) {
      hooks.onSettleStart?.();
      let res;
      try {
        res = await client.settle(paymentPayload, paymentRequirements);
      } catch (e) {
        console.error("facilitator settle error:", safeErrorDetail(e, secrets));
        if (e instanceof Error && e.name === "SettleError") {
          const reason = safeReason(e.errorReason, "settlement_failed");
          e.errorReason = reason;
          e.errorMessage = undefined;
          e.message = reason;
          e.network = net.id;
          e.transaction = isValidSolanaSignature(e.transaction) ? e.transaction.trim() : "";
          throw e;
        }
        throw new Error("결제 정산 중 페이실리테이터 오류가 발생했습니다.");
      } finally {
        hooks.onSettleEnd?.();
      }
      if (res?.success) {
        if (res.network !== net.id) {
          console.error("facilitator settle network mismatch:", { expected: net.id, got: res.network });
          return {
            success: false,
            errorReason: "settlement_network_mismatch",
            transaction: "",
            network: net.id,
          };
        }
        if (!isValidSolanaSignature(res.transaction)) {
          console.error("facilitator settle invalid signature");
          return {
            success: false,
            errorReason: "settlement_invalid_signature",
            transaction: "",
            network: net.id,
          };
        }
        return res;
      }
      // 실패 응답(HTTP 200 success:false)에서도 내부 진단 문구를 구매자에게 그대로 노출하지 않는다.
      return {
        success: false,
        errorReason: safeReason(res?.errorReason, "settlement_failed"),
        transaction: isValidSolanaSignature(res?.transaction) ? res.transaction.trim() : "",
        network: net.id,
        ...(res?.payer ? { payer: res.payer } : {}),
      };
    },
  };
}

/** 유료 경로를 표준 경로(`/wave` 등)로 정규화. 중복 슬래시·인코딩 변형은 거부(null)해 402→404 불일치를 막는다. */
export function canonicalPaidPath(rawPath, originalUrl = rawPath) {
  const pathname = String(originalUrl ?? rawPath).split("?")[0];
  if (/\/\//.test(pathname) || /%2f/i.test(pathname)) return null;
  const normalized = String(rawPath ?? "").toLowerCase().replace(/\/+$/, "");
  return PAID_PATHS.includes(normalized) ? normalized : null;
}

/** Express 앱과 제어 핸들을 생성한다. import 시 네트워크 호출을 하지 않도록 분리했다. */
export function createApp(options = {}) {
  const env = options.env ?? process.env;
  const net = options.net ?? resolveNetwork(env.NETWORK);
  const facilitatorUrl = options.facilitatorUrl ?? validateFacilitatorUrl(env.FACILITATOR_URL, net);
  const publicUrl = options.publicUrl ?? validatePublicUrl(env.PUBLIC_URL, net);
  const kmaKey = (options.kmaKey ?? env.KMA_AUTH_KEY ?? "").trim();
  const rawDataGoKrKey = (options.dataGoKrKey ?? env.DATA_GO_KR_KEY ?? "").trim();
  const dataGoKrKey = decodeServiceKey(rawDataGoKrKey);
  const payAiKeyId = (options.payAiKeyId ?? env.PAYAI_API_KEY_ID ?? "").trim();
  const payAiKeySecret = (options.payAiKeySecret ?? env.PAYAI_API_KEY_SECRET ?? "").trim();
  const facApiKey = (options.facilitatorApiKey ?? env.FACILITATOR_API_KEY ?? "").trim();
  const facAuthHeader = (options.facilitatorAuthHeader ?? env.FACILITATOR_AUTH_HEADER ?? "").trim();
  const secrets = [kmaKey, rawDataGoKrKey, dataGoKrKey, payAiKeySecret, facApiKey, facAuthHeader];

  const sellerFile = options.sellerFile ?? new URL("./.seller-devnet.json", import.meta.url);
  const envPayTo = (options.payTo ?? env.PAY_TO ?? "").trim();
  let payTo = envPayTo;
  if (net.key === "mainnet") {
    if (!payTo) throw new Error("메인넷 실행에는 PAY_TO 환경변수(실제 수취 솔라나 주소)가 필수입니다.");
    if (!isValidSolanaAddress(payTo)) throw new Error("PAY_TO 가 올바른 솔라나 주소 형식이 아닙니다.");
  } else if (payTo) {
    if (!isValidSolanaAddress(payTo)) throw new Error("PAY_TO 가 올바른 솔라나 주소 형식이 아닙니다.");
  } else if (fs.existsSync(sellerFile)) {
    payTo = readDevnetSellerAddress(sellerFile);
  } else {
    throw new Error("판매자 주소가 없다 — 먼저 `npm run setup-seller` 를 실행하세요.");
  }

  const facilitatorAuth =
    options.facilitatorClient
      ? undefined
      : buildFacilitatorAuthHeaders(facApiKey, facAuthHeader, {
          payAiKeyId,
          payAiKeySecret,
          facilitatorUrl,
        });

  const baseClient =
    options.facilitatorClient ??
    new HTTPFacilitatorClient({
      url: facilitatorUrl,
      ...(facilitatorAuth ? { createAuthHeaders: facilitatorAuth } : {}),
    });
  const reqStore = new AsyncLocalStorage();
  let shuttingDown = false;
  let inFlightPaid = 0;
  let inFlightSettles = 0;
  let drainResolvers = [];
  const notifyDrained = () => {
    if (inFlightPaid === 0 && inFlightSettles === 0 && drainResolvers.length > 0) {
      const list = drainResolvers;
      drainResolvers = [];
      for (const fn of list) fn();
    }
  };

  const safeClient = wrapFacilitatorClient(baseClient, net, secrets, {
    onSettleStart: () => {
      inFlightSettles += 1;
    },
    onSettleEnd: () => {
      inFlightSettles = Math.max(0, inFlightSettles - 1);
      notifyDrained();
    },
  });
  const resourceServer = new x402ResourceServer(safeClient).register(net.id, new ExactSvmScheme());

  // 정산 직전: 클라이언트 연결 종료·비정상 상태코드·빈 본문이면 정산을 중단한다.
  resourceServer.onBeforeSettle(async (context) => {
    const ctx = reqStore.getStore();
    if (ctx && (ctx.aborted || ctx.res.destroyed || ctx.res.socket?.destroyed)) {
      return { abort: true, reason: "client_disconnected", message: "클라이언트 연결이 종료되어 정산을 취소했습니다." };
    }
    if (ctx && ctx.res.statusCode !== 200) {
      return { abort: true, reason: "non_200_response", message: "200 응답이 아니어서 정산을 취소했습니다." };
    }
    const body = context?.transportContext?.responseBody;
    if (!body || body.length === 0) {
      return { abort: true, reason: "empty_response_body", message: "응답 본문이 비어 있어 정산을 취소했습니다." };
    }
    return undefined;
  });

  const liveSources = {
    wave: kmaKey ? "kma" : "sample",
    tide: dataGoKrKey ? "khoa" : "sample",
    congestion: dataGoKrKey ? "mof" : "sample",
  };
  const briefDesc = `부산항 입항 판단 묶음 — 파고(${kmaKey ? "기상청" : "샘플"})·조석(${dataGoKrKey ? "국립해양조사원" : "샘플"})·혼잡(${dataGoKrKey ? "해양수산부" : "샘플"})`;

  const offer = (_path, price, description) => ({
    accepts: [{ scheme: "exact", price, network: net.id, payTo, maxTimeoutSeconds: 120 }],
    description,
    mimeType: "application/json",
  });

  async function liveWave(signal) {
    if (!kmaKey) throw new Error("KMA_AUTH_KEY 가 설정되지 않음");
    const reqDate = new Date();
    const stamp = kstStamp(reqDate);
    const out = [];
    for (const st of WAVE_STATIONS) {
      const url = new URL("https://apihub.kma.go.kr/api/typ01/url/sea_obs.php");
      url.search = new URLSearchParams({ tm: stamp, stn: st.id, help: "0", authKey: kmaKey }).toString();
      const res = await fetch(url, { signal: combineSignals(signal, UPSTREAM_TIMEOUT_MS) });
      if (!res.ok) {
        await res.body?.cancel().catch(() => {});
        throw new Error(`기상청 API HTTP ${res.status}`);
      }
      const text = await readTextWithLimit(res, MAX_UPSTREAM_BYTES, "기상청");
      out.push(selectWaveStationObservation(parseSeaObs(text), st, reqDate.getTime()));
    }
    return out;
  }

  async function liveTide(dateYmd = kstDate(), signal = null) {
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
    const text = await readTextWithLimit(res, MAX_UPSTREAM_BYTES, "국립해양조사원");
    let json;
    try {
      json = JSON.parse(text);
    } catch {
      const errCode = xmlTag(text, "returnReasonCode") || xmlTag(text, "resultCode");
      const errMsg = xmlTag(text, "errMsg") || xmlTag(text, "returnAuthMsg") || xmlTag(text, "resultMsg");
      throw new Error(`국립해양조사원 응답 형식 오류${errCode ? `(${errCode})` : ""}${errMsg ? `: ${errMsg}` : ""}`);
    }
    const parsed = parseTideFcst(json, dateYmd);
    return {
      source: "khoa",
      provider: "국립해양조사원 조석예보(고·저조)",
      station: TIDE_STATION,
      port: "부산항",
      date: parsed.date ?? formatYmd(dateYmd),
      timezone: "Asia/Seoul",
      fetched_at: now(),
      events: parsed.events,
      ...(parsed.skipped_rows ? { skipped_rows: parsed.skipped_rows } : {}),
    };
  }

  async function fetchVsslPage(sde, ede, pageNo, signal = null) {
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
    const text = await readTextWithLimit(res, MAX_UPSTREAM_BYTES, "해양수산부");
    const parsed = parseVsslXml(text);
    if (parsed.pageNo != null && parsed.pageNo !== pageNo) {
      throw new Error(`해양수산부 페이지 번호 불일치(요청 ${pageNo}, 응답 ${parsed.pageNo})`);
    }
    return parsed;
  }

  async function liveCongestion(signal = null) {
    if (!dataGoKrKey) throw new Error("DATA_GO_KR_KEY 가 설정되지 않음");
    const nowDate = new Date();
    const sde = kstDate(nowDate, -1);
    const ede = kstDate(nowDate, 0);
    const first = await fetchVsslPage(sde, ede, 1, signal);
    const totalPages = Math.max(1, Math.ceil(first.totalCount / VSSL_PAGE_SIZE));
    const pages = Math.min(MAX_VSSL_PAGES, totalPages);
    const rest =
      pages > 1
        ? await Promise.all(Array.from({ length: pages - 1 }, (_, i) => fetchVsslPage(sde, ede, i + 2, signal)))
        : [];
    const allPages = [first, ...rest];
    const maxReported = Math.max(...allPages.map((p) => p.totalCount));
    const allVessels = allPages.flatMap((p) => p.vessels);
    return summarizeCongestion(allVessels, nowDate.getTime(), {
      window_kst: { from: formatYmd(sde), to: formatYmd(ede) },
      total_reported: maxReported,
      truncated: totalPages > MAX_VSSL_PAGES || allPages.some((p) => p.totalCount !== first.totalCount),
      fetched_at: now(),
    });
  }

  const waveData =
    options.waveData ??
    (async (signal) => {
      if (!kmaKey) return sampleWave("KMA_AUTH_KEY 가 설정되지 않음");
      return { source: "kma", provider: "기상청 API허브 해양관측(sea_obs)", fetched_at: now(), stations: await liveWave(signal) };
    });

  const tideData =
    options.tideData ??
    (async (dateYmd = kstDate(), signal = null) => {
      if (!dataGoKrKey) return sampleTide("DATA_GO_KR_KEY 가 설정되지 않음", dateYmd);
      return liveTide(dateYmd, signal);
    });

  const congestionData =
    options.congestionData ??
    (async (signal = null) => {
      if (!dataGoKrKey) return sampleCongestion("DATA_GO_KR_KEY 가 설정되지 않음");
      return liveCongestion(signal);
    });

  const app = express();
  app.disable("x-powered-by");
  app.set("etag", false);
  const trustProxy = String(env.TRUST_PROXY ?? "").trim();
  if (trustProxy) {
    app.set("trust proxy", trustProxy === "true" ? true : /^\d+$/.test(trustProxy) ? Number(trustProxy) : trustProxy);
  }

  // PUBLIC_URL 이 설정된 경우 x402 `resource.url` 에 공개 스킴·호스트를 적용하되 `?date=` 등 쿼리는 그대로 보존한다.
  const parsedPublic = publicUrl ? new URL(publicUrl) : null;
  if (parsedPublic) {
    const pubProto = parsedPublic.protocol.slice(0, -1);
    const pubHost = parsedPublic.host;
    const pubPrefix = parsedPublic.pathname.replace(/\/+$/, "");
    app.use((req, _res, next) => {
      Object.defineProperty(req, "protocol", { value: pubProto, configurable: true });
      req.headers.host = pubHost;
      if (pubPrefix && !req.originalUrl.startsWith(pubPrefix + "/") && req.originalUrl !== pubPrefix) {
        req.originalUrl = `${pubPrefix}${req.originalUrl}`;
      }
      next();
    });
  }

  app.get("/", (_req, res) => {
    res.json({
      name: "budu-port",
      about: `부산항 업무용 데이터 — x402(솔라나 ${net.label} USDC)로 건당 결제`,
      network: net.id,
      mode: net.key,
      payTo,
      endpoints: [
        { path: "/wave", price: "0.01 USDC", data: "부산 인근 파고·풍속·수온 최신 관측", source: kmaKey ? "kma (기상청 API허브 해양관측)" : "sample (기상청 키 미설정)" },
        { path: "/tide", price: "0.01 USDC", data: "부산항 만조·간조 예보", source: dataGoKrKey ? "khoa (국립해양조사원 조석예보)" : "sample (공공데이터포털 키 미설정)" },
        { path: "/congestion", price: "0.05 USDC", data: "부산항 최근 2일 입항 신고 기준 정박지·터미널별 선박 현황", source: dataGoKrKey ? "mof (해양수산부 선박운항정보 Port-MIS)" : "sample (공공데이터포털 키 미설정)" },
        { path: "/busan-arrival-brief", price: "0.06 USDC", data: "입항 판단 묶음 — 파고·조석·혼잡을 한 번에(따로 사면 0.07 USDC, 결제 세 번)", source: liveSources },
      ],
      fresh_secs: FRESH_SECS,
      stats: "/stats (무료)",
      health: "/health (무료)",
      ready: "/ready (무료)",
    });
  });

  app.get("/health", (_req, res) => {
    res.set("Cache-Control", "no-store");
    res.json({ ok: !shuttingDown, network: net.id, mode: net.key, uptime_secs: Math.floor(process.uptime()) });
  });

  app.get("/ready", async (_req, res) => {
    res.set("Cache-Control", "no-store");
    if (shuttingDown) {
      res.status(503).json({ ok: false, reason: "shutting_down" });
      return;
    }
    try {
      const supported = await safeClient.getSupported();
      const kind = (supported?.kinds ?? []).find((k) => k.network === net.id && k.scheme === "exact");
      const feePayer = kind?.extra?.feePayer;
      if (!kind || !isValidSolanaAddress(feePayer)) {
        res.status(503).json({ ok: false, reason: "facilitator_unsupported_or_missing_fee_payer", network: net.id });
        return;
      }
      res.json({ ok: true, network: net.id, mode: net.key, feePayer });
    } catch {
      res.status(503).json({ ok: false, reason: "facilitator_unreachable", network: net.id });
    }
  });

  const started = new Date().toISOString();
  const sold = Object.fromEntries(PAID_PATHS.map((p) => [p, 0]));
  app.get("/stats", (_req, res) => {
    res.set("Cache-Control", "no-store");
    res.json({ since: started, sold, prices: PRICES });
  });

  // 결제 미들웨어 앞:
  // 1) 종료 중이면 503으로 새 유료 요청 차단
  // 2) 유료 경로의 HEAD 는 본문 없이 과금되지 않게 405(Allow: GET) 반환
  // 3) 중복 슬래시·인코딩 슬래시 경로는 402 발급 전에 404로 차단
  // 4) 조건부 요청 헤더(If-None-Match / If-Modified-Since)를 제거해 304 빈 본문 정산 차단
  // 5) 요청별 AbortController·연결 종료 추적 + 통계·실패 응답 no-store 래핑
  app.use((req, res, next) => {
    const rawPathname = String(req.originalUrl ?? req.path).split("?")[0];
    let decodedPathname = rawPathname;
    try {
      decodedPathname = decodeURIComponent(rawPathname);
    } catch {
      /* invalid percent-encoding */
    }
    const collapsedPath = decodedPathname.toLowerCase().replace(/\/+/g, "/").replace(/\/+$/, "");
    const isPaidCandidate = PAID_PATHS.includes(collapsedPath);

    if (isPaidCandidate && (/\/\//.test(rawPathname) || /%[0-9a-f]{2}/i.test(rawPathname))) {
      res.set("Cache-Control", "no-store");
      res.status(404).json({ error: "요청 경로 형식이 올바르지 않습니다." });
      return;
    }

    const paidPath = canonicalPaidPath(req.path, req.originalUrl);
    if (!paidPath) {
      next();
      return;
    }

    if (shuttingDown) {
      res.set("Cache-Control", "no-store");
      res.set("Connection", "close");
      res.status(503).json({ error: "서버가 종료 중입니다 — 결제는 정산되지 않습니다." });
      return;
    }

    if (req.method === "HEAD") {
      res.set("Allow", "GET");
      res.set("Cache-Control", "no-store");
      res.status(405).end();
      return;
    }

    if (req.method !== "GET") {
      res.set("Allow", "GET");
      res.set("Cache-Control", "no-store");
      res.status(405).json({ error: "GET 요청만 지원합니다." });
      return;
    }

    // `fresh` 가 `If-None-Match: *` 에 304 빈 본문을 내고 정산되는 것을 원천 차단.
    delete req.headers["if-none-match"];
    delete req.headers["if-modified-since"];

    const ac = new AbortController();
    const ctx = { res, aborted: false, signal: ac.signal, relativeDateYmd: null, relativeMaxSecs: null };
    inFlightPaid += 1;
    let released = false;
    const release = () => {
      if (released) return;
      released = true;
      inFlightPaid = Math.max(0, inFlightPaid - 1);
      notifyDrained();
    };

    req.on("aborted", () => {
      ctx.aborted = true;
      ac.abort(new Error("client_aborted"));
    });
    res.on("close", () => {
      if (!res.writableEnded) {
        ctx.aborted = true;
        ac.abort(new Error("client_closed"));
      }
      release();
    });
    res.on("finish", () => {
      if (res.statusCode === 200 && res.writableFinished) sold[paidPath] += 1;
      release();
    });

    const writeHead = res.writeHead;
    res.writeHead = function (code, ...rest) {
      const status = typeof code === "number" ? code : res.statusCode;
      if (status !== 200) {
        res.setHeader("Cache-Control", "no-store");
      } else if (ctx.relativeDateYmd && ctx.relativeMaxSecs != null) {
        // 정산이 KST 자정을 넘겨 끝난 경우 어제 날짜 자료가 캐시되지 않게 응답 직전에 TTL 을 다시 계산한다.
        const rem = Math.min(ctx.relativeMaxSecs, secondsUntilEndOfKstDay(ctx.relativeDateYmd));
        res.setHeader("Cache-Control", rem <= 0 ? "no-store" : `max-age=${rem}, private`);
      }
      return writeHead.call(this, code, ...rest);
    };

    reqStore.run(ctx, next);
  });

  const x402Middleware = paymentMiddleware(
    {
      "GET /wave": offer("/wave", PRICES["/wave"], kmaKey ? "부산 인근 파고·풍속 최신 관측 (기상청)" : "부산 인근 파고·풍속 최신 관측 (샘플)"),
      "GET /tide": offer("/tide", PRICES["/tide"], dataGoKrKey ? "부산항 만조·간조 예보 (국립해양조사원)" : "부산항 만조·간조 예보 (샘플)"),
      "GET /congestion": offer(
        "/congestion",
        PRICES["/congestion"],
        dataGoKrKey ? "부산항 정박지·터미널별 재항 선박 현황 (해양수산부)" : "부산항 터미널별 대기 선박·예상 대기 시간 (샘플)",
      ),
      "GET /busan-arrival-brief": offer("/busan-arrival-brief", PRICES["/busan-arrival-brief"], briefDesc),
    },
    resourceServer,
    undefined,
    undefined,
    options.syncFacilitatorOnStart ?? true,
  );
  // 종료 유예(beginShutdown)가 `settlement_pending` 재시도까지 포함해 미들웨어 완료를 끝까지 기다리게 감싼다.
  app.use((req, res, next) => {
    inFlightSettles += 1;
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      inFlightSettles = Math.max(0, inFlightSettles - 1);
      notifyDrained();
    };
    Promise.resolve(x402Middleware(req, res, next)).then(finish, (err) => {
      finish();
      next(err);
    });
  });

  function fresh(res, path, maxAgeSecs = FRESH_SECS[path]) {
    const secs = Math.floor(maxAgeSecs);
    res.set("Cache-Control", secs <= 0 ? "no-store" : `max-age=${secs}`);
  }

  function sendUpstreamError(res, userMessage, err) {
    console.error("upstream error:", safeErrorDetail(err, secrets));
    res.set("Cache-Control", "no-store");
    res.status(502).json({ error: userMessage, code: "UPSTREAM_UNAVAILABLE" });
  }

  app.get("/wave", async (_req, res) => {
    const ctx = reqStore.getStore();
    try {
      const data = await waveData(ctx?.signal ?? null);
      if (ctx?.aborted) {
        res.status(499).end();
        return;
      }
      fresh(res, "/wave");
      res.json(data);
    } catch (e) {
      sendUpstreamError(res, WAVE_FAILED, e);
    }
  });

  app.get("/tide", async (req, res) => {
    const ctx = reqStore.getStore();
    const { explicit, dateYmd } = extractTideDateQuery(req.query);
    if (!dateYmd) {
      res.set("Cache-Control", "no-store");
      res.status(400).json({ error: "date 형식이 올바르지 않아요 (YYYY-MM-DD 또는 YYYYMMDD) — 결제는 정산되지 않습니다." });
      return;
    }
    try {
      const data = await tideData(dateYmd, ctx?.signal ?? null);
      if (ctx?.aborted) {
        res.status(499).end();
        return;
      }
      if (!explicit && ctx) {
        ctx.relativeDateYmd = dateYmd;
        ctx.relativeMaxSecs = FRESH_SECS["/tide"];
      }
      const ttl = explicit ? FRESH_SECS["/tide"] : Math.min(FRESH_SECS["/tide"], secondsUntilEndOfKstDay(dateYmd));
      fresh(res, "/tide", ttl);
      res.json(data);
    } catch (e) {
      sendUpstreamError(res, TIDE_FAILED, e);
    }
  });

  app.get("/congestion", async (_req, res) => {
    const ctx = reqStore.getStore();
    try {
      const data = await congestionData(ctx?.signal ?? null);
      if (ctx?.aborted) {
        res.status(499).end();
        return;
      }
      fresh(res, "/congestion");
      res.json(data);
    } catch (e) {
      sendUpstreamError(res, CONGESTION_FAILED, e);
    }
  });

  app.get("/busan-arrival-brief", async (_req, res) => {
    const ctx = reqStore.getStore();
    const briefDateYmd = kstDate();
    try {
      const brief = await arrivalBrief(
        (sig) => waveData(sig),
        (sig) => tideData(briefDateYmd, sig),
        (sig) => congestionData(sig),
        ctx?.signal ?? null,
      );
      if (ctx?.aborted) {
        res.status(499).end();
        return;
      }
      if (ctx) {
        ctx.relativeDateYmd = briefDateYmd;
        ctx.relativeMaxSecs = FRESH_SECS["/busan-arrival-brief"];
      }
      const ttl = Math.min(FRESH_SECS["/busan-arrival-brief"], secondsUntilEndOfKstDay(briefDateYmd));
      fresh(res, "/busan-arrival-brief", ttl);
      res.json(brief);
    } catch (e) {
      sendUpstreamError(res, BRIEF_FAILED, e);
    }
  });

  // 최종 오류 핸들러 — NODE_ENV 와 무관하게 스택 트레이스를 외부에 노출하지 않는다.
  app.use((err, _req, res, _next) => {
    console.error("unhandled server error:", safeErrorDetail(err, secrets));
    if (res.headersSent) return;
    res.set("Cache-Control", "no-store");
    res.status(500).json({ error: "서버 내부 오류가 발생했습니다 — 결제는 정산되지 않습니다." });
  });

  async function beginShutdown(graceMs = SHUTDOWN_GRACE_MS) {
    shuttingDown = true;
    if (inFlightPaid === 0 && inFlightSettles === 0) return;
    await Promise.race([
      new Promise((resolve) => drainResolvers.push(resolve)),
      new Promise((resolve) => setTimeout(resolve, graceMs)),
    ]);
  }

  return {
    app,
    net,
    payTo,
    facilitatorUrl,
    liveSources,
    sold,
    beginShutdown,
  };
}

const NO_LISTEN = process.env.BUDU_PORT_NO_LISTEN === "1";
if (!NO_LISTEN) {
  let listenCfg;
  let instance;
  try {
    listenCfg = parseListenConfig(process.env.PORT, process.env.HOST);
    instance = createApp({ syncFacilitatorOnStart: true });
  } catch (e) {
    console.error(e instanceof Error ? e.message : String(e));
    process.exit(1);
  }

  const server = instance.app.listen(listenCfg.port, listenCfg.host, (err) => {
    if (err) {
      console.error(`서버 시작 실패: ${err.message}`);
      process.exit(1);
    }
    const addr = server.address();
    const actualPort = typeof addr === "object" && addr ? addr.port : listenCfg.port;
    console.log(
      `budu-port: http://${listenCfg.host}:${actualPort}  network=${instance.net.key} (${instance.net.id})  payTo=${instance.payTo}  facilitator=${instance.facilitatorUrl}  wave=${instance.liveSources.wave}  tide=${instance.liveSources.tide}  congestion=${instance.liveSources.congestion}`,
    );
  });

  server.on("error", (err) => {
    console.error(`서버 소켓 오류: ${err.message}`);
    process.exit(1);
  });

  let stopping = false;
  const shutdown = async (signalName) => {
    if (stopping) return;
    stopping = true;
    console.log(`${signalName} 수신 — 새 유료 요청을 차단하고 진행 중인 정산을 마무리합니다.`);
    server.close();
    await instance.beginShutdown(SHUTDOWN_GRACE_MS);
    process.exit(0);
  };
  process.on("SIGTERM", () => void shutdown("SIGTERM"));
  process.on("SIGINT", () => void shutdown("SIGINT"));
}
