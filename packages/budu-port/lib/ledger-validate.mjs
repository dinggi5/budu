// 부두 게이트웨이 영속 원장 스키마·불변식 검증 및 안전한 파일 로더.
// 손상되거나 네트워크·게이트웨이 지갑이 다르거나 정산 총액이 순수익을 초과한 원장은 fail-closed 로 거절한다.

import fs from "node:fs";
import { isValidSolanaAddress, isValidSolanaSignature } from "./config.mjs";
import { formatUsdcUnits, parseMicroUnits } from "./money.mjs";
import { BILLING_MODES, FEE_POLICY_SUMMARY, MAX_FEE_BPS, SUPPLIER_ID_RE } from "./suppliers.mjs";

export const LEDGER_VERSION = 1;
export const MAX_LEDGER_BYTES = 16 * 1024 * 1024;
export const BATCH_ID_RE = /^[A-Za-z0-9._:-]{3,96}$/;
const DAY_MS = 86_400_000;

export function validateLoadedSale(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) throw new Error("원장 sales 항목 형식이 손상되었습니다.");
  if (!isValidSolanaSignature(raw.tx)) throw new Error("원장 sales 항목에 유효하지 않은 솔라나 TX 서명이 있습니다.");
  const supplierId = String(raw.supplier_id ?? "").trim();
  if (!SUPPLIER_ID_RE.test(supplierId)) {
    throw new Error(`원장 거래(${raw.tx}) supplier_id 가 올바르지 않습니다.`);
  }
  const paidPath = String(raw.path ?? "").trim();
  if (!paidPath.startsWith("/")) {
    throw new Error(`원장 거래(${raw.tx}) path 가 올바르지 않습니다.`);
  }
  const billingMode = String(raw.billing_mode ?? "partner_api").trim();
  if (!BILLING_MODES.includes(billingMode)) {
    throw new Error(`원장 거래(${raw.tx}) billing_mode 가 올바르지 않습니다.`);
  }

  const gross = parseMicroUnits(raw.gross_units, "gross_units");
  if (gross <= 0n) throw new Error(`원장 거래(${raw.tx}) gross_units 는 0보다 커야 합니다.`);
  const fee = parseMicroUnits(raw.fee_units, "fee_units");
  const gatewayDirect = parseMicroUnits(raw.gateway_direct_units ?? "0", "gateway_direct_units");
  const net = parseMicroUnits(raw.supplier_net_units, "supplier_net_units");
  const publicRaw = parseMicroUnits(raw.public_raw_units ?? "0", "public_raw_units");
  const promo = parseMicroUnits(raw.promo_applied_units ?? "0", "promo_applied_units");

  if (promo > gross) {
    throw new Error(`원장 거래(${raw.tx}) promo_applied_units 가 gross_units 를 초과합니다.`);
  }
  if (fee + gatewayDirect + net + publicRaw !== gross) {
    throw new Error(`원장 거래(${raw.tx}) 금액 불일치: fee + gateway_direct + net + public_raw != gross`);
  }
  const expectedTaxable = billingMode === "public_raw_free" || gatewayDirect > 0n ? 0n : gross - promo;
  const taxable = raw.taxable_units !== undefined ? parseMicroUnits(raw.taxable_units, "taxable_units") : expectedTaxable;
  if (taxable !== expectedTaxable) {
    throw new Error(`원장 거래(${raw.tx}) taxable_units(${taxable})가 기대 과세액(${expectedTaxable})과 다릅니다.`);
  }
  const rawBps = raw.taxable_fee_bps !== undefined ? raw.taxable_fee_bps : raw.fee_bps !== undefined ? raw.fee_bps : 0;
  if (!Number.isInteger(rawBps) || rawBps < 0 || rawBps > MAX_FEE_BPS) {
    throw new Error(`원장 거래(${raw.tx}) taxable_fee_bps 가 허용 범위(0~${MAX_FEE_BPS}) 밖입니다.`);
  }
  if ((billingMode === "public_raw_free" || gatewayDirect > 0n) && (rawBps !== 0 || fee !== 0n)) {
    throw new Error(`원장 거래(${raw.tx}) 비과세 거래에 중개 수수료가 기록되어 있습니다.`);
  }
  const expectedFee = (taxable * BigInt(rawBps)) / 10_000n;
  if (fee !== expectedFee) {
    throw new Error(`원장 거래(${raw.tx}) fee_units(${fee})가 과세액·수수료율 계산(${expectedFee})과 일치하지 않습니다.`);
  }

  return {
    tx: raw.tx.trim(),
    ts: String(raw.ts ?? ""),
    path: paidPath,
    supplier_id: supplierId,
    billing_mode: billingMode,
    payer: String(raw.payer ?? "").trim(),
    gross_units: gross.toString(),
    fee_units: fee.toString(),
    gateway_direct_units: gatewayDirect.toString(),
    supplier_net_units: net.toString(),
    public_raw_units: publicRaw.toString(),
    promo_applied_units: promo.toString(),
    taxable_units: taxable.toString(),
    taxable_fee_bps: rawBps,
    fee_reason: String(raw.fee_reason ?? ""),
  };
}

export function validateLoadedPayout(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) throw new Error("원장 payouts 항목 형식이 손상되었습니다.");
  const batchId = String(raw.batch_id ?? "").trim();
  if (!BATCH_ID_RE.test(batchId)) throw new Error(`원장 payouts batch_id 형식이 올바르지 않습니다: "${raw.batch_id}"`);
  const supplierId = String(raw.supplier_id ?? "").trim();
  if (!SUPPLIER_ID_RE.test(supplierId)) throw new Error(`원장 payout(${batchId}) supplier_id 가 올바르지 않습니다.`);
  if (!isValidSolanaAddress(raw.payout_wallet)) throw new Error(`원장 payout(${batchId}) 지갑 주소가 올바르지 않습니다.`);
  if (!isValidSolanaSignature(raw.tx)) throw new Error(`원장 payout(${batchId}) 온체인 TX 서명이 올바르지 않습니다.`);
  const amount = parseMicroUnits(raw.amount_units, "amount_units");
  if (amount <= 0n) throw new Error(`원장 payout(${batchId}) 금액은 0보다 커야 합니다.`);
  return {
    batch_id: batchId,
    ts: String(raw.ts ?? ""),
    supplier_id: supplierId,
    payout_wallet: raw.payout_wallet.trim(),
    amount_units: amount.toString(),
    tx: raw.tx.trim(),
    mode: raw.mode === "onchain_transfer" ? "onchain_transfer" : "manual_recorded",
  };
}

export function validateLoadedPendingPayout(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    throw new Error("원장 pending_payouts 항목 형식이 손상되었습니다.");
  }
  const batchId = String(raw.batch_id ?? "").trim();
  if (!BATCH_ID_RE.test(batchId)) throw new Error(`원장 pending_payout batch_id 가 올바르지 않습니다: "${raw.batch_id}"`);
  const supplierId = String(raw.supplier_id ?? "").trim();
  if (!SUPPLIER_ID_RE.test(supplierId)) throw new Error(`원장 pending_payout(${batchId}) supplier_id 가 올바르지 않습니다.`);
  if (!isValidSolanaAddress(raw.payout_wallet)) throw new Error(`원장 pending_payout(${batchId}) 지갑 주소가 올바르지 않습니다.`);
  const amount = parseMicroUnits(raw.amount_units, "amount_units");
  if (amount <= 0n) throw new Error(`원장 pending_payout(${batchId}) 금액은 0보다 커야 합니다.`);
  const tx = raw.tx ? String(raw.tx).trim() : "";
  if (tx && !isValidSolanaSignature(tx)) throw new Error(`원장 pending_payout(${batchId}) TX 서명이 올바르지 않습니다.`);
  const wire = raw.signed_wire_base64 ? String(raw.signed_wire_base64) : "";
  const lastValid =
    raw.last_valid_block_height !== undefined && raw.last_valid_block_height !== null
      ? Number(raw.last_valid_block_height)
      : null;
  if (lastValid !== null && (!Number.isSafeInteger(lastValid) || lastValid <= 0)) {
    throw new Error(`원장 pending_payout(${batchId}) last_valid_block_height 가 올바르지 않습니다.`);
  }
  const signSlot = raw.sign_slot !== undefined && raw.sign_slot !== null ? Number(raw.sign_slot) : null;
  if (signSlot !== null && (!Number.isSafeInteger(signSlot) || signSlot <= 0)) {
    throw new Error(`원장 pending_payout(${batchId}) sign_slot 이 올바르지 않습니다.`);
  }
  return {
    batch_id: batchId,
    ts: String(raw.ts ?? ""),
    supplier_id: supplierId,
    payout_wallet: raw.payout_wallet.trim(),
    amount_units: amount.toString(),
    mode: raw.mode === "onchain_transfer" ? "onchain_transfer" : "manual_recorded",
    tx,
    signed_wire_base64: wire,
    last_valid_block_height: lastValid,
    sign_slot: signSlot,
  };
}

/** 영속 원장 파일을 읽고 버전·네트워크·게이트웨이 지갑·중복·회계 불변식을 모두 검증한다. */
export function loadLedgerFile(filePath, expectedNetwork, expectedGatewayPayTo) {
  if (!fs.existsSync(filePath)) return null;
  const st = fs.lstatSync(filePath);
  if (!st.isFile()) throw new Error("LEDGER_FILE 은 일반 파일이어야 합니다(심볼릭 링크 금지).");
  if (st.size > MAX_LEDGER_BYTES) throw new Error("LEDGER_FILE 크기가 상한(16 MiB)을 초과했습니다.");
  let parsed;
  try {
    parsed = JSON.parse(fs.readFileSync(filePath, "utf8"));
  } catch {
    throw new Error("LEDGER_FILE 의 JSON 형식이 손상되었습니다.");
  }
  if (!parsed || typeof parsed !== "object" || parsed.v !== LEDGER_VERSION) {
    throw new Error("LEDGER_FILE 버전 또는 구조가 올바르지 않습니다.");
  }
  if (!expectedNetwork || typeof parsed.network !== "string" || parsed.network !== expectedNetwork) {
    throw new Error(`LEDGER_FILE 네트워크 불일치: 파일=${parsed.network ?? "(없음)"}, 서버=${expectedNetwork || "(없음)"}`);
  }
  if (
    !expectedGatewayPayTo ||
    typeof parsed.gateway_pay_to !== "string" ||
    !isValidSolanaAddress(parsed.gateway_pay_to) ||
    parsed.gateway_pay_to !== expectedGatewayPayTo
  ) {
    throw new Error("LEDGER_FILE 게이트웨이 수취 지갑(gateway_pay_to)이 현재 서버 설정과 일치하지 않습니다.");
  }
  if (!Array.isArray(parsed.sales) || !Array.isArray(parsed.payouts)) {
    throw new Error("LEDGER_FILE 에 sales/payouts 배열이 없습니다.");
  }
  if (parsed.pending_payouts !== undefined && !Array.isArray(parsed.pending_payouts)) {
    throw new Error("LEDGER_FILE pending_payouts 형식이 올바르지 않습니다.");
  }

  const sales = parsed.sales.map(validateLoadedSale);
  const payouts = parsed.payouts.map(validateLoadedPayout);
  const pendingPayouts = (parsed.pending_payouts ?? []).map(validateLoadedPendingPayout);

  const saleTxSet = new Set();
  const netBySupplier = new Map();
  for (const s of sales) {
    if (saleTxSet.has(s.tx)) throw new Error(`LEDGER_FILE 에 중복된 거래 TX 가 있습니다: ${s.tx}`);
    saleTxSet.add(s.tx);
    netBySupplier.set(s.supplier_id, (netBySupplier.get(s.supplier_id) ?? 0n) + BigInt(s.supplier_net_units));
  }

  const batchSet = new Set();
  const payoutTxSet = new Set();
  const committedBySupplier = new Map();
  for (const p of payouts) {
    if (batchSet.has(p.batch_id)) throw new Error(`LEDGER_FILE 에 중복된 정산 batch_id 가 있습니다: ${p.batch_id}`);
    if (payoutTxSet.has(p.tx) || saleTxSet.has(p.tx)) {
      throw new Error(`LEDGER_FILE 에 중복 사용된 정산 TX 가 있습니다: ${p.tx}`);
    }
    batchSet.add(p.batch_id);
    payoutTxSet.add(p.tx);
    committedBySupplier.set(p.supplier_id, (committedBySupplier.get(p.supplier_id) ?? 0n) + BigInt(p.amount_units));
  }
  for (const r of pendingPayouts) {
    if (batchSet.has(r.batch_id)) throw new Error(`LEDGER_FILE 에 중복된 예약 batch_id 가 있습니다: ${r.batch_id}`);
    if (r.tx && (payoutTxSet.has(r.tx) || saleTxSet.has(r.tx))) {
      throw new Error(`LEDGER_FILE 에 중복 사용된 예약 TX 가 있습니다: ${r.tx}`);
    }
    batchSet.add(r.batch_id);
    if (r.tx) payoutTxSet.add(r.tx);
    committedBySupplier.set(r.supplier_id, (committedBySupplier.get(r.supplier_id) ?? 0n) + BigInt(r.amount_units));
  }

  for (const [supId, committed] of committedBySupplier.entries()) {
    const net = netBySupplier.get(supId) ?? 0n;
    if (committed > net) {
      throw new Error(`LEDGER_FILE 회계 불변식 위반: 공급사(${supId}) 정산·예약 합계가 순수익을 초과했습니다.`);
    }
  }

  return { sales, payouts, pendingPayouts, byteSize: st.size };
}

/** 단일 공급사의 거래·수수료·정산 완료·진행 중 예약·가용 미정산 잔액을 집계한다. */
export function buildSupplierRow({ registry, sales, payouts, pendingPayouts, supplierId, nowMs }) {
  const reg = registry.get(supplierId);
  let saleCount = 0;
  let gross = 0n, fee = 0n, gatewayDirect = 0n, net = 0n, publicRaw = 0n, promoUsed = 0n;
  for (const s of sales) {
    if (s.supplier_id !== supplierId) continue;
    saleCount += 1;
    gross += BigInt(s.gross_units);
    fee += BigInt(s.fee_units);
    gatewayDirect += BigInt(s.gateway_direct_units ?? "0");
    net += BigInt(s.supplier_net_units);
    publicRaw += BigInt(s.public_raw_units ?? "0");
    promoUsed += BigInt(s.promo_applied_units);
  }
  let settledPayout = 0n;
  let payoutCount = 0;
  for (const p of payouts) {
    if (p.supplier_id !== supplierId) continue;
    payoutCount += 1;
    settledPayout += BigInt(p.amount_units);
  }
  let pendingPayout = 0n;
  for (const r of pendingPayouts) {
    if (r.supplier_id === supplierId) pendingPayout += BigInt(r.amount_units);
  }
  if (settledPayout + pendingPayout > net) {
    throw new Error(`공급사(${supplierId}) 회계 불변식 오류: 정산·예약 합계가 순수익을 초과했습니다.`);
  }
  const unsettled = net - settledPayout;
  const availableUnsettled = unsettled - pendingPayout;
  const minPayout = reg ? reg.min_payout_units : 0n;
  const billingMode = reg ? reg.billing_mode : "partner_api";
  const gatewayOwned = reg ? Boolean(reg.gateway_owned) : false;

  let promo = null;
  if (reg && billingMode !== "public_raw_free" && !gatewayOwned) {
    const expiresMs =
      reg.domain_verified && reg.promo_started_ms != null && reg.promo_days > 0
        ? reg.promo_started_ms + reg.promo_days * DAY_MS
        : null;
    const withinWindow = expiresMs != null && nowMs >= reg.promo_started_ms && nowMs < expiresMs;
    const remaining = reg.promo_cap_units > promoUsed ? reg.promo_cap_units - promoUsed : 0n;
    promo = {
      domain_verified: reg.domain_verified,
      domain: reg.domain,
      active: Boolean(withinWindow && remaining > 0n),
      cap_usdc: formatUsdcUnits(reg.promo_cap_units),
      used_usdc: formatUsdcUnits(promoUsed),
      remaining_usdc: formatUsdcUnits(withinWindow ? remaining : 0n),
      expires_at: expiresMs ? new Date(expiresMs).toISOString() : null,
    };
  }

  return {
    supplier_id: supplierId,
    name: reg?.name ?? supplierId,
    billing_mode: billingMode,
    gateway_owned: gatewayOwned,
    payout_wallet: reg?.payout_wallet ?? "",
    fee_bps: reg?.fee_bps ?? 0,
    routes: reg ? [...reg.routes] : [],
    sale_count: saleCount,
    payout_count: payoutCount,
    gross_units: gross.toString(),
    gross_usdc: formatUsdcUnits(gross),
    fee_units: fee.toString(),
    fee_usdc: formatUsdcUnits(fee),
    gateway_direct_units: gatewayDirect.toString(),
    gateway_direct_usdc: formatUsdcUnits(gatewayDirect),
    public_raw_units: publicRaw.toString(),
    public_raw_usdc: formatUsdcUnits(publicRaw),
    supplier_net_units: net.toString(),
    supplier_net_usdc: formatUsdcUnits(net),
    settled_payout_units: settledPayout.toString(),
    settled_payout_usdc: formatUsdcUnits(settledPayout),
    pending_payout_units: pendingPayout.toString(),
    pending_payout_usdc: formatUsdcUnits(pendingPayout),
    unsettled_units: unsettled.toString(),
    unsettled_usdc: formatUsdcUnits(unsettled),
    available_unsettled_units: availableUnsettled.toString(),
    available_unsettled_usdc: formatUsdcUnits(availableUnsettled),
    min_payout_units: minPayout.toString(),
    min_payout_usdc: formatUsdcUnits(minPayout),
    eligible_for_payout:
      billingMode !== "public_raw_free" &&
      !gatewayOwned &&
      Boolean(reg?.payout_wallet) &&
      availableUnsettled > 0n &&
      availableUnsettled >= minPayout,
    promo,
  };
}

/** 원장 전체 공급사 합계 요약을 생성한다. */
export function buildLedgerSummary({ registry, sales, payouts, pendingPayouts, nowMs }) {
  const ids = new Set(registry.list().map((s) => s.id));
  for (const s of sales) ids.add(s.supplier_id);
  for (const p of payouts) ids.add(p.supplier_id);
  for (const r of pendingPayouts) ids.add(r.supplier_id);
  const suppliers = [...ids].map((supplierId) =>
    buildSupplierRow({ registry, sales, payouts, pendingPayouts, supplierId, nowMs }),
  );
  let gross = 0n, fee = 0n, gatewayDirect = 0n, publicRaw = 0n, net = 0n, settled = 0n, pending = 0n, unsettled = 0n;
  for (const r of suppliers) {
    gross += BigInt(r.gross_units);
    fee += BigInt(r.fee_units);
    gatewayDirect += BigInt(r.gateway_direct_units);
    publicRaw += BigInt(r.public_raw_units);
    net += BigInt(r.supplier_net_units);
    settled += BigInt(r.settled_payout_units);
    pending += BigInt(r.pending_payout_units);
    unsettled += BigInt(r.unsettled_units);
  }
  return {
    sale_count: sales.length,
    payout_count: payouts.length,
    pending_payout_count: pendingPayouts.length,
    total_gross_usdc: formatUsdcUnits(gross),
    total_fee_usdc: formatUsdcUnits(fee),
    total_gateway_direct_usdc: formatUsdcUnits(gatewayDirect),
    total_budu_revenue_usdc: formatUsdcUnits(fee + gatewayDirect),
    total_public_raw_usdc: formatUsdcUnits(publicRaw),
    total_supplier_net_usdc: formatUsdcUnits(net),
    total_settled_payout_usdc: formatUsdcUnits(settled),
    total_pending_payout_usdc: formatUsdcUnits(pending),
    total_unsettled_usdc: formatUsdcUnits(unsettled),
    fee_policy: FEE_POLICY_SUMMARY,
    suppliers,
  };
}
