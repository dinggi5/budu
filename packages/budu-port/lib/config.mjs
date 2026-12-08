// budu-port 설정·네트워크·PayAI JWT 인증·오류 마스킹·경로 정규화.

import crypto from "node:crypto";
import fs from "node:fs";
import { isAddress, isSignature } from "@solana/kit";

export const NETWORKS = {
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

export const UPSTREAM_TIMEOUT_MS = 8000;
export const ROUTE_DEADLINE_MS = 9500;
export const BRIEF_DEADLINE_MS = 9500;
export const MAX_UPSTREAM_BYTES = 2 * 1024 * 1024;
/** Cloud Run SIGTERM → SIGKILL 10초 유예 안에서 원장 flush 및 종료를 마치기 위해 8.5초 기본값 사용. */
export const SHUTDOWN_GRACE_MS = 8500;

export function parseShutdownGraceMs(raw) {
  const s = String(raw ?? "").trim();
  if (!s) return SHUTDOWN_GRACE_MS;
  if (!/^\d+$/.test(s)) throw new Error(`SHUTDOWN_GRACE_MS 값이 올바르지 않습니다: "${s}"`);
  const n = Number(s);
  if (n < 1000 || n > 60000) throw new Error(`SHUTDOWN_GRACE_MS 는 1000~60000(ms) 범위여야 합니다: ${n}`);
  return n;
}

/** 엔드포인트별 신선도(초) — 원본 데이터의 갱신 주기. 묶음은 가장 짧은 것(혼잡)을 따른다. */
export const FRESH_SECS = {
  "/wave": 30 * 60,
  "/tide": 12 * 3600,
  "/congestion": 15 * 60,
  "/busan-arrival-brief": 15 * 60,
};

export const PUBLIC_RAW_PATHS = Object.freeze(["/wave", "/tide", "/congestion"]);
export const BRIEF_PATH = "/busan-arrival-brief";
export const ALL_DATA_PATHS = Object.freeze([...PUBLIC_RAW_PATHS, BRIEF_PATH]);

/** 기본 과금 정책: 공공 원본 3종(`/wave`·`/tide`·`/congestion`) 무료, 가공 통합 브리핑(`/busan-arrival-brief`) 유료. */
export const PRICES = Object.freeze({
  "/wave": "$0",
  "/tide": "$0",
  "/congestion": "$0",
  "/busan-arrival-brief": "$0.06",
});

/** 하위 호환 데브넷·단독 유료 테스트용(`CHARGE_PUBLIC_RAW=1`). */
export const LEGACY_PAID_PRICES = Object.freeze({
  "/wave": "$0.01",
  "/tide": "$0.01",
  "/congestion": "$0.05",
  "/busan-arrival-brief": "$0.06",
});

export const PAID_PATHS = Object.freeze([BRIEF_PATH]);

/** 과금 모드(`CHARGE_PUBLIC_RAW`)에 따른 유료·무료 경로와 단가 표를 결정한다. */
export function resolvePricingPolicy(chargePublicRaw = false) {
  const paidRaw = Boolean(chargePublicRaw);
  return Object.freeze({
    chargePublicRaw: paidRaw,
    paidPaths: paidRaw ? ALL_DATA_PATHS : PAID_PATHS,
    freeDataPaths: paidRaw ? Object.freeze([]) : PUBLIC_RAW_PATHS,
    prices: paidRaw ? LEGACY_PAID_PRICES : PRICES,
  });
}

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
export function buildFacilitatorAuthHeaders(apiKey = "", authHeader = "", opts = {}) {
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

/** 유료 경로를 표준 경로(`/busan-arrival-brief` 등)로 정규화. 중복 슬래시·인코딩 변형은 거부(null)해 402→404 불일치를 막는다. */
export function canonicalPaidPath(rawPath, originalUrl = rawPath, allowedPaths = PAID_PATHS) {
  const pathname = String(originalUrl ?? rawPath).split("?")[0];
  if (/\/\//.test(pathname) || /%2f/i.test(pathname)) return null;
  const normalized = String(rawPath ?? "").toLowerCase().replace(/\/+$/, "");
  return allowedPaths.includes(normalized) ? normalized : null;
}

/** 네트워크·환경변수·데브넷 판매자 파일에서 수취 솔라나 주소를 결정한다. */
export function resolvePayTo(net, envPayTo, sellerFile) {
  if (net.key === "mainnet") {
    if (!envPayTo) throw new Error("메인넷 실행에는 PAY_TO 환경변수(실제 수취 솔라나 주소)가 필수입니다.");
    if (!isValidSolanaAddress(envPayTo)) throw new Error("PAY_TO 가 올바른 솔라나 주소 형식이 아닙니다.");
    return envPayTo;
  }
  if (envPayTo) {
    if (!isValidSolanaAddress(envPayTo)) throw new Error("PAY_TO 가 올바른 솔라나 주소 형식이 아닙니다.");
    return envPayTo;
  }
  if (fs.existsSync(sellerFile)) {
    return readDevnetSellerAddress(sellerFile);
  }
  throw new Error("판매자 주소가 없다 — 먼저 `npm run setup-seller` 를 실행하세요.");
}
