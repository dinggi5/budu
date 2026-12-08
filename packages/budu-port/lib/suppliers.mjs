// 부두 게이트웨이 공급사 레지스트리 및 수수료(10% · 인증 프로모션 0%) 순수 계산기.
//
// 원칙:
//   - 공급사 등록은 무료(0원). 성사된 x402 결제(Pay-on-Success 완료)에 대해서만 수수료를 산정한다.
//   - 공공 원본 무료 원칙: `billing_mode === "public_raw_free"` 라우트는 수수료 0% 면제.
//   - 부두 자체 가공 브리핑(`gateway_owned: true`): 100% 부두 직접 매출(외부 공급사 정산 대상 제외).
//   - 민간 API 중개(`partner_api`): 기본 10%(1000 bps) 부두 수수료 / 90% 공급사 정산 몫.
//   - 초기 입점 프로모션: 공급사 도메인(`/.well-known/budu.json`) 인증 완료 시 첫 100 USDC(최대 90일/3개월) 수수료 0%,
//     한도 또는 기간 도달 시 자동 10%(또는 핵심 파트너 개별 예외율)로 전환.

import fs from "node:fs";
import { isValidSolanaAddress } from "./config.mjs";
import {
  formatUsdcUnits,
  normalizeDomain,
  parseMicroUnits,
  parseUsdcUnits,
  USDC_DECIMALS,
  USDC_UNIT,
  verifySupplierDomain,
} from "./money.mjs";

export { formatUsdcUnits, normalizeDomain, parseMicroUnits, parseUsdcUnits, USDC_DECIMALS, USDC_UNIT, verifySupplierDomain };

export const DEFAULT_FEE_BPS = 1000;
export const MAX_FEE_BPS = 5000;
export const PROMO_CAP_UNITS = 100_000_000n; // 100 USDC
export const PROMO_DURATION_DAYS = 90; // 최대 3개월
export const DEFAULT_MIN_PAYOUT_UNITS = 10_000_000n; // 10 USDC
export const BILLING_MODES = Object.freeze(["public_raw_free", "processed_brief", "partner_api"]);
export const SUPPLIER_ID_RE = /^[a-z0-9][a-z0-9._-]{0,63}$/;

const DAY_MS = 86_400_000;
const MAX_SUPPLIERS_FILE_BYTES = 1024 * 1024;

export const FEE_POLICY_SUMMARY = Object.freeze({
  buyer_extra_fee_bps: 0,
  buyer_notice: "구매자 추가 수수료 0원(표시 단가 그대로 결제)",
  supplier_registration_fee: "0",
  default_fee_bps: DEFAULT_FEE_BPS,
  default_supplier_share_bps: 10_000 - DEFAULT_FEE_BPS,
  promo_domain_verified: {
    fee_bps: 0,
    cap_usdc: "100",
    max_days: PROMO_DURATION_DAYS,
    summary: "회사 도메인(/.well-known/budu.json) 인증 완료 시 첫 100 USDC(최대 3개월) 수수료 0%",
  },
  public_raw_fee_bps: 0,
  public_raw_notice: "공공 원본 데이터는 무료(0%) 원칙 유지, 민간 API 중개(10%) 및 부두 가공 브리핑(자체 매출)에 수익 모델 적용",
});

function normalizeRoute(raw) {
  const s = String(raw ?? "").trim().toLowerCase().replace(/\/+$/, "");
  if (!s.startsWith("/") || s.length < 2 || /\s/.test(s) || s.includes("//")) {
    throw new Error(`유효하지 않은 공급사 라우트 경로입니다: "${raw}"`);
  }
  return s;
}

function parseTimestampMs(raw, fieldName) {
  if (raw == null || raw === "") return null;
  const ms = typeof raw === "number" ? raw : Date.parse(String(raw));
  if (!Number.isFinite(ms) || ms <= 0) {
    throw new Error(`${fieldName} 시각 형식이 올바르지 않습니다: "${raw}"`);
  }
  return Math.floor(ms);
}

function parseStrictBoolean(raw, defaultValue, fieldName, supplierId) {
  if (raw === undefined) return defaultValue;
  if (typeof raw !== "boolean") {
    throw new Error(`공급사(${supplierId}) ${fieldName} 는 boolean(true/false) 이어야 합니다.`);
  }
  return raw;
}

/** 공급사 설정 객체 하나를 검증·정규화한다. */
export function normalizeSupplier(raw, fallbackPayTo = "") {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    throw new Error("공급사 항목은 JSON 객체여야 합니다.");
  }
  const id = String(raw.id ?? "").trim();
  if (!SUPPLIER_ID_RE.test(id)) {
    throw new Error(`공급사 ID 형식이 올바르지 않습니다: "${raw.id}"`);
  }
  const name = String(raw.name ?? id).trim().slice(0, 80);
  if (!name) throw new Error(`공급사(${id}) 이름이 비어 있습니다.`);

  const billingMode = String(raw.billing_mode ?? "partner_api").trim();
  if (!BILLING_MODES.includes(billingMode)) {
    throw new Error(`공급사(${id}) billing_mode 가 올바르지 않습니다: "${billingMode}"`);
  }
  const gatewayOwned = parseStrictBoolean(raw.gateway_owned, billingMode === "public_raw_free", "gateway_owned", id);

  // 외부 민간 공급사는 게이트웨이 지갑으로 조용히 폴백하지 않고 명시적 수취 지갑을 요구한다.
  const isExternal = billingMode !== "public_raw_free" && !gatewayOwned;
  const rawWallet = typeof raw.payout_wallet === "string" ? raw.payout_wallet.trim() : "";
  if (isExternal && !rawWallet) {
    throw new Error(`외부 공급사(${id})는 payout_wallet 을 명시해야 합니다.`);
  }
  const payoutWallet = rawWallet || String(fallbackPayTo ?? "").trim();
  if (!isValidSolanaAddress(payoutWallet)) {
    throw new Error(`공급사(${id}) payout_wallet 이 유효한 솔라나 주소가 아닙니다.`);
  }

  const feeBpsRaw =
    raw.fee_bps === undefined
      ? billingMode === "public_raw_free" || gatewayOwned
        ? 0
        : DEFAULT_FEE_BPS
      : Number(raw.fee_bps);
  if (!Number.isInteger(feeBpsRaw) || feeBpsRaw < 0 || feeBpsRaw > MAX_FEE_BPS) {
    throw new Error(`공급사(${id}) fee_bps 는 0~${MAX_FEE_BPS} 정수여야 합니다.`);
  }
  if (billingMode === "public_raw_free" && feeBpsRaw !== 0) {
    throw new Error(`공급사(${id}) 공공 원본(public_raw_free) 라우트는 수수료가 0 bps 여야 합니다.`);
  }
  if (gatewayOwned && feeBpsRaw !== 0) {
    throw new Error(`공급사(${id}) 자체 운영(gateway_owned) 라우트는 중개 수수료 대신 100% 자체 매출로 집계됩니다(fee_bps=0).`);
  }

  let domain = "";
  if (raw.domain !== undefined && String(raw.domain).trim() !== "") {
    const norm = normalizeDomain(raw.domain);
    if (!norm) throw new Error(`공급사(${id}) 도메인 형식이 올바르지 않습니다: "${raw.domain}"`);
    domain = norm;
  }

  const domainVerified = parseStrictBoolean(raw.domain_verified, false, "domain_verified", id);
  if (domainVerified && !domain) {
    throw new Error(`공급사(${id}) domain_verified=true 인 경우 유효한 domain 이 필요합니다.`);
  }
  const promoStartedMs = domainVerified ? parseTimestampMs(raw.promo_started_at, "promo_started_at") : null;
  const promoCapUnits =
    raw.promo_cap_units !== undefined
      ? parseMicroUnits(raw.promo_cap_units, "promo_cap_units")
      : raw.promo_cap_usdc !== undefined
        ? parseUsdcUnits(raw.promo_cap_usdc)
        : PROMO_CAP_UNITS;

  const promoDays = raw.promo_days === undefined ? PROMO_DURATION_DAYS : Number(raw.promo_days);
  if (!Number.isInteger(promoDays) || promoDays < 0 || promoDays > 3650) {
    throw new Error(`공급사(${id}) promo_days 는 0~3650 정수여야 합니다.`);
  }

  const minPayoutUnits =
    raw.min_payout_units !== undefined
      ? parseMicroUnits(raw.min_payout_units, "min_payout_units")
      : raw.min_payout_usdc !== undefined
        ? parseUsdcUnits(raw.min_payout_usdc)
        : DEFAULT_MIN_PAYOUT_UNITS;

  const routes = Array.isArray(raw.routes) ? [...new Set(raw.routes.map(normalizeRoute))] : [];

  return Object.freeze({
    id,
    name,
    billing_mode: billingMode,
    gateway_owned: gatewayOwned,
    payout_wallet: payoutWallet,
    domain,
    domain_verified: domainVerified,
    promo_started_at: promoStartedMs ? new Date(promoStartedMs).toISOString() : null,
    promo_started_ms: promoStartedMs,
    promo_cap_units: promoCapUnits,
    promo_days: promoDays,
    fee_bps: feeBpsRaw,
    min_payout_units: minPayoutUnits,
    routes: Object.freeze(routes),
  });
}

/** 기본 내장 공급사 목록(공공 원본 무료 원칙 + 부두 자체 가공 브리핑). */
export function buildDefaultSuppliers(payTo) {
  return [
    normalizeSupplier(
      {
        id: "public-raw-korea",
        name: "공공 해양·기상 원본 (기상청·국립해양조사원·해양수산부)",
        billing_mode: "public_raw_free",
        gateway_owned: true,
        payout_wallet: payTo,
        fee_bps: 0,
        routes: ["/wave", "/tide", "/congestion"],
      },
      payTo,
    ),
    normalizeSupplier(
      {
        id: "budu-busan-brief",
        name: "부두 부산항 입항 가공 브리핑",
        billing_mode: "processed_brief",
        gateway_owned: true,
        payout_wallet: payTo,
        fee_bps: 0,
        routes: ["/busan-arrival-brief"],
      },
      payTo,
    ),
  ];
}

/** `SUPPLIERS_FILE` 을 심볼릭 링크 차단·크기 상한으로 안전하게 읽는다. */
export function loadSuppliersFile(filePath) {
  const st = fs.lstatSync(filePath);
  if (!st.isFile()) {
    throw new Error("SUPPLIERS_FILE 은 일반 파일이어야 합니다(심볼릭 링크 금지).");
  }
  if (st.size > MAX_SUPPLIERS_FILE_BYTES) {
    throw new Error("SUPPLIERS_FILE 크기가 상한(1 MiB)을 초과했습니다.");
  }
  let parsed;
  try {
    parsed = JSON.parse(fs.readFileSync(filePath, "utf8"));
  } catch {
    throw new Error("SUPPLIERS_FILE 의 JSON 형식이 손상되었습니다.");
  }
  const list = Array.isArray(parsed) ? parsed : Array.isArray(parsed?.suppliers) ? parsed.suppliers : null;
  if (!list) {
    throw new Error("SUPPLIERS_FILE 은 배열 또는 { suppliers: [...] } 형식이어야 합니다.");
  }
  return list;
}

/** 공급사 레지스트리를 생성한다. 외부 공급사는 기본 경로를 덮어쓰거나 신규 공급사로 등록할 수 있다. */
export function createSupplierRegistry({ payTo, suppliers = null, suppliersFile = "" } = {}) {
  const byId = new Map();
  const byRoute = new Map();

  for (const def of buildDefaultSuppliers(payTo)) {
    byId.set(def.id, def);
    for (const r of def.routes) byRoute.set(r, def.id);
  }

  const extras = [];
  if (suppliersFile) extras.push(...loadSuppliersFile(suppliersFile));
  if (Array.isArray(suppliers)) extras.push(...suppliers);

  const seenExtraIds = new Set();
  const seenExtraRoutes = new Set();
  for (const raw of extras) {
    const s = normalizeSupplier(raw, payTo);
    if (seenExtraIds.has(s.id)) throw new Error(`중복된 공급사 ID 입니다: "${s.id}"`);
    seenExtraIds.add(s.id);
    for (const r of s.routes) {
      if (seenExtraRoutes.has(r)) throw new Error(`라우트 "${r}" 에 둘 이상의 공급사가 지정되었습니다.`);
      seenExtraRoutes.add(r);
    }
    byId.set(s.id, s);
    for (const r of s.routes) byRoute.set(r, s.id);
  }

  return {
    get(id) {
      return byId.get(id) ?? null;
    },
    forRoute(paidPath) {
      const id = byRoute.get(String(paidPath ?? "").toLowerCase().replace(/\/+$/, ""));
      return id ? byId.get(id) ?? null : null;
    },
    list() {
      return [...byId.values()];
    },
    hasExternalSuppliers() {
      for (const s of byId.values()) {
        if (s.billing_mode !== "public_raw_free" && !s.gateway_owned) return true;
      }
      return false;
    },
  };
}

/** 단일 성사 거래의 부두 수수료 · 자체 매출 · 공급사 정산 몫을 정수 마이크로단위로 계산한다. */
export function calculateFeeSplit({ supplier, grossUnits, cumulativePromoUnits = 0n, nowMs = Date.now() }) {
  const gross = parseMicroUnits(grossUnits, "grossUnits");
  if (gross <= 0n) throw new Error("거래 금액은 0보다 커야 합니다.");
  const usedPromo = parseMicroUnits(cumulativePromoUnits, "cumulativePromoUnits");

  if (supplier.billing_mode === "public_raw_free") {
    return {
      gross_units: gross,
      fee_units: 0n,
      gateway_direct_units: 0n,
      supplier_net_units: 0n,
      public_raw_units: gross,
      promo_applied_units: 0n,
      taxable_units: 0n,
      taxable_fee_bps: 0,
      reason: "public_raw_free",
      promo_expires_at: null,
    };
  }
  if (supplier.gateway_owned) {
    return {
      gross_units: gross,
      fee_units: 0n,
      gateway_direct_units: gross,
      supplier_net_units: 0n,
      public_raw_units: 0n,
      promo_applied_units: 0n,
      taxable_units: 0n,
      taxable_fee_bps: 0,
      reason: "gateway_direct_revenue",
      promo_expires_at: null,
    };
  }

  let promoExpiresAt = null;
  let promoApplied = 0n;
  if (
    supplier.domain_verified &&
    supplier.promo_started_ms != null &&
    supplier.promo_days > 0 &&
    supplier.promo_cap_units > 0n
  ) {
    const expiresMs = supplier.promo_started_ms + supplier.promo_days * DAY_MS;
    promoExpiresAt = new Date(expiresMs).toISOString();
    const withinWindow = nowMs >= supplier.promo_started_ms && nowMs < expiresMs;
    if (withinWindow && usedPromo < supplier.promo_cap_units) {
      const room = supplier.promo_cap_units - usedPromo;
      promoApplied = gross <= room ? gross : room;
    }
  }

  const taxable = gross - promoApplied;
  const feeUnits = (taxable * BigInt(supplier.fee_bps)) / 10_000n;
  const supplierNet = gross - feeUnits;
  const taxableFeeBps = taxable === 0n ? 0 : supplier.fee_bps;

  let reason;
  if (promoApplied === gross) reason = "promo_domain_verified";
  else if (promoApplied > 0n && taxable > 0n) reason = "promo_cap_split";
  else if (supplier.fee_bps !== DEFAULT_FEE_BPS) reason = "custom_override";
  else reason = "standard_10pct";

  return {
    gross_units: gross,
    fee_units: feeUnits,
    gateway_direct_units: 0n,
    supplier_net_units: supplierNet,
    public_raw_units: 0n,
    promo_applied_units: promoApplied,
    taxable_units: taxable,
    taxable_fee_bps: taxableFeeBps,
    reason,
    promo_expires_at: promoExpiresAt,
  };
}
