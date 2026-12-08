// 부두 게이트웨이 수수료·공급사 정산 영속 원장.
//
// 원칙:
//   - Pay-on-Success 정산이 실제로 완료(유효한 솔라나 TX 서명 확인)된 거래만 기록한다.
//   - 정산 TX 서명(`tx`) 및 배치 ID(`batch_id`) 기준으로 멱등 처리해 이중 집계·이중 지급을 차단한다.
//   - 파일 영속화 시 심볼릭 링크를 거부하고, 손상된 기존 원장은 조용히 덮어쓰지 않고 시작 시 실패(fail-closed)한다.

import fs from "node:fs";
import { isValidSolanaAddress, isValidSolanaSignature } from "./config.mjs";
import { formatUsdcUnits, parseMicroUnits, writeJsonAtomic } from "./money.mjs";
import { calculateFeeSplit, FEE_POLICY_SUMMARY } from "./suppliers.mjs";

const LEDGER_VERSION = 1;
const MAX_LEDGER_BYTES = 16 * 1024 * 1024;
const BATCH_ID_RE = /^[A-Za-z0-9._:-]{3,96}$/;
const DAY_MS = 86_400_000;

function validateLoadedSale(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) throw new Error("원장 sales 항목 형식이 손상되었습니다.");
  if (!isValidSolanaSignature(raw.tx)) throw new Error("원장 sales 항목에 유효하지 않은 솔라나 TX 서명이 있습니다.");
  const gross = parseMicroUnits(raw.gross_units, "gross_units");
  const fee = parseMicroUnits(raw.fee_units, "fee_units");
  const gatewayDirect = parseMicroUnits(raw.gateway_direct_units ?? "0", "gateway_direct_units");
  const net = parseMicroUnits(raw.supplier_net_units, "supplier_net_units");
  const publicRaw = parseMicroUnits(raw.public_raw_units ?? "0", "public_raw_units");
  const promo = parseMicroUnits(raw.promo_applied_units ?? "0", "promo_applied_units");
  if (fee + gatewayDirect + net + publicRaw !== gross) {
    throw new Error(`원장 거래(${raw.tx}) 금액 불일치: fee + gateway_direct + net + public_raw != gross`);
  }
  return {
    tx: raw.tx.trim(),
    ts: String(raw.ts ?? ""),
    path: String(raw.path ?? ""),
    supplier_id: String(raw.supplier_id ?? ""),
    billing_mode: String(raw.billing_mode ?? "partner_api"),
    payer: String(raw.payer ?? ""),
    gross_units: gross.toString(),
    fee_units: fee.toString(),
    gateway_direct_units: gatewayDirect.toString(),
    supplier_net_units: net.toString(),
    public_raw_units: publicRaw.toString(),
    promo_applied_units: promo.toString(),
    fee_bps: Number.isInteger(raw.fee_bps) ? raw.fee_bps : 0,
    fee_reason: String(raw.fee_reason ?? ""),
  };
}

function validateLoadedPayout(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) throw new Error("원장 payouts 항목 형식이 손상되었습니다.");
  const batchId = String(raw.batch_id ?? "").trim();
  if (!BATCH_ID_RE.test(batchId)) throw new Error(`원장 payouts batch_id 형식이 올바르지 않습니다: "${raw.batch_id}"`);
  if (!isValidSolanaAddress(raw.payout_wallet)) throw new Error(`원장 payout(${batchId}) 지갑 주소가 올바르지 않습니다.`);
  if (!isValidSolanaSignature(raw.tx)) throw new Error(`원장 payout(${batchId}) 온체인 TX 서명이 올바르지 않습니다.`);
  const amount = parseMicroUnits(raw.amount_units, "amount_units");
  if (amount <= 0n) throw new Error(`원장 payout(${batchId}) 금액은 0보다 커야 합니다.`);
  return {
    batch_id: batchId,
    ts: String(raw.ts ?? ""),
    supplier_id: String(raw.supplier_id ?? ""),
    payout_wallet: raw.payout_wallet.trim(),
    amount_units: amount.toString(),
    tx: raw.tx.trim(),
    mode: raw.mode === "onchain_transfer" ? "onchain_transfer" : "manual_recorded",
  };
}

function loadLedgerFile(filePath, expectedNetwork) {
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
  if (expectedNetwork && parsed.network && parsed.network !== expectedNetwork) {
    throw new Error(`LEDGER_FILE 네트워크 불일치: 파일=${parsed.network}, 서버=${expectedNetwork}`);
  }
  if (!Array.isArray(parsed.sales) || !Array.isArray(parsed.payouts)) {
    throw new Error("LEDGER_FILE 에 sales/payouts 배열이 없습니다.");
  }
  return { sales: parsed.sales.map(validateLoadedSale), payouts: parsed.payouts.map(validateLoadedPayout) };
}

/** 부두 게이트웨이 수수료·공급사 정산 원장 인스턴스를 생성한다. */
export function createRevenueLedger({
  filePath = "",
  registry,
  networkId = "",
  gatewayPayTo = "",
  nowFn = () => Date.now(),
} = {}) {
  const sales = [];
  const payouts = [];
  const salesByTx = new Map();
  const payoutsByBatch = new Map();
  let writeQueue = Promise.resolve();

  if (filePath) {
    const loaded = loadLedgerFile(filePath, networkId);
    if (loaded) {
      for (const s of loaded.sales) {
        if (salesByTx.has(s.tx)) throw new Error(`LEDGER_FILE 에 중복된 거래 TX 가 있습니다: ${s.tx}`);
        salesByTx.set(s.tx, s);
        sales.push(s);
      }
      for (const p of loaded.payouts) {
        if (payoutsByBatch.has(p.batch_id)) throw new Error(`LEDGER_FILE 에 중복된 정산 batch_id 가 있습니다: ${p.batch_id}`);
        payoutsByBatch.set(p.batch_id, p);
        payouts.push(p);
      }
    }
  }

  function enqueueFlush() {
    if (!filePath) return Promise.resolve();
    const copy = structuredClone({ v: LEDGER_VERSION, network: networkId, gateway_pay_to: gatewayPayTo, sales, payouts });
    writeQueue = writeQueue.then(() => {
      writeJsonAtomic(filePath, copy);
    });
    return writeQueue;
  }

  function promoUsedBySupplier(supplierId) {
    let total = 0n;
    for (const s of sales) {
      if (s.supplier_id === supplierId) total += BigInt(s.promo_applied_units);
    }
    return total;
  }

  function buildSupplierRow(supplierId, nowMs) {
    const reg = registry.get(supplierId);
    let saleCount = 0;
    let gross = 0n;
    let fee = 0n;
    let gatewayDirect = 0n;
    let net = 0n;
    let publicRaw = 0n;
    let promoUsed = 0n;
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
    const unsettled = net > settledPayout ? net - settledPayout : 0n;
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
      unsettled_units: unsettled.toString(),
      unsettled_usdc: formatUsdcUnits(unsettled),
      min_payout_usdc: formatUsdcUnits(minPayout),
      eligible_for_payout:
        billingMode !== "public_raw_free" &&
        !gatewayOwned &&
        Boolean(reg?.payout_wallet) &&
        unsettled > 0n &&
        unsettled >= minPayout,
      promo,
    };
  }

  function recordSale({ tx, path: paidPath, grossUnits, payer = "", supplierId = "", nowMs = nowFn() }) {
    const cleanTx = String(tx ?? "").trim();
    if (!isValidSolanaSignature(cleanTx)) throw new Error("유효한 솔라나 정산 TX 서명이 아닙니다.");
    const existing = salesByTx.get(cleanTx);
    if (existing) return { recorded: false, duplicate: true, entry: existing, flush: Promise.resolve() };

    const supplier = supplierId ? registry.get(supplierId) : registry.forRoute(paidPath);
    if (!supplier) throw new Error(`라우트(${paidPath})에 등록된 공급사를 찾을 수 없습니다.`);

    const split = calculateFeeSplit({
      supplier,
      grossUnits,
      cumulativePromoUnits: promoUsedBySupplier(supplier.id),
      nowMs,
    });
    const entry = {
      tx: cleanTx,
      ts: new Date(nowMs).toISOString(),
      path: String(paidPath ?? ""),
      supplier_id: supplier.id,
      billing_mode: supplier.billing_mode,
      payer: String(payer ?? "").trim(),
      gross_units: split.gross_units.toString(),
      fee_units: split.fee_units.toString(),
      gateway_direct_units: split.gateway_direct_units.toString(),
      supplier_net_units: split.supplier_net_units.toString(),
      public_raw_units: split.public_raw_units.toString(),
      promo_applied_units: split.promo_applied_units.toString(),
      fee_bps: split.effective_fee_bps,
      fee_reason: split.reason,
    };
    salesByTx.set(cleanTx, entry);
    sales.push(entry);
    return { recorded: true, duplicate: false, entry, split, flush: enqueueFlush() };
  }

  function recordPayout({
    batchId,
    supplierId,
    payoutWallet,
    amountUnits,
    tx,
    mode = "onchain_transfer",
    nowMs = nowFn(),
  }) {
    const cleanBatch = String(batchId ?? "").trim();
    if (!BATCH_ID_RE.test(cleanBatch)) throw new Error(`유효하지 않은 batch_id 입니다: "${batchId}"`);
    const cleanWallet = String(payoutWallet ?? "").trim();
    if (!isValidSolanaAddress(cleanWallet)) throw new Error("정산 수취 지갑 주소가 유효한 솔라나 주소가 아닙니다.");
    const cleanTx = String(tx ?? "").trim();
    if (!isValidSolanaSignature(cleanTx)) throw new Error("정산 온체인 TX 서명이 유효하지 않습니다.");
    const units = parseMicroUnits(amountUnits, "amountUnits");
    if (units <= 0n) throw new Error("정산 금액은 0보다 커야 합니다.");

    const existing = payoutsByBatch.get(cleanBatch);
    if (existing) {
      const same =
        existing.supplier_id === supplierId &&
        existing.payout_wallet === cleanWallet &&
        existing.amount_units === units.toString() &&
        existing.tx === cleanTx;
      if (!same) throw new Error(`batch_id("${cleanBatch}") 가 기존 정산 기록과 충돌합니다.`);
      return { recorded: false, duplicate: true, entry: existing, flush: Promise.resolve() };
    }

    const row = buildSupplierRow(supplierId, nowMs);
    const unsettled = BigInt(row.unsettled_units);
    if (units > unsettled) {
      throw new Error(
        `정산 요청 금액(${formatUsdcUnits(units)} USDC)이 미정산 잔액(${formatUsdcUnits(unsettled)} USDC)을 초과합니다.`,
      );
    }

    const entry = {
      batch_id: cleanBatch,
      ts: new Date(nowMs).toISOString(),
      supplier_id: supplierId,
      payout_wallet: cleanWallet,
      amount_units: units.toString(),
      tx: cleanTx,
      mode: mode === "onchain_transfer" ? "onchain_transfer" : "manual_recorded",
    };
    payoutsByBatch.set(cleanBatch, entry);
    payouts.push(entry);
    return { recorded: true, duplicate: false, entry, flush: enqueueFlush() };
  }

  function getSummary(nowMs = nowFn()) {
    const ids = new Set(registry.list().map((s) => s.id));
    for (const s of sales) ids.add(s.supplier_id);
    for (const p of payouts) ids.add(p.supplier_id);
    const suppliers = [...ids].map((id) => buildSupplierRow(id, nowMs));

    let gross = 0n;
    let fee = 0n;
    let gatewayDirect = 0n;
    let publicRaw = 0n;
    let net = 0n;
    let settled = 0n;
    let unsettled = 0n;
    for (const r of suppliers) {
      gross += BigInt(r.gross_units);
      fee += BigInt(r.fee_units);
      gatewayDirect += BigInt(r.gateway_direct_units);
      publicRaw += BigInt(r.public_raw_units);
      net += BigInt(r.supplier_net_units);
      settled += BigInt(r.settled_payout_units);
      unsettled += BigInt(r.unsettled_units);
    }
    return {
      sale_count: sales.length,
      payout_count: payouts.length,
      total_gross_usdc: formatUsdcUnits(gross),
      total_fee_usdc: formatUsdcUnits(fee),
      total_gateway_direct_usdc: formatUsdcUnits(gatewayDirect),
      total_budu_revenue_usdc: formatUsdcUnits(fee + gatewayDirect),
      total_public_raw_usdc: formatUsdcUnits(publicRaw),
      total_supplier_net_usdc: formatUsdcUnits(net),
      total_settled_payout_usdc: formatUsdcUnits(settled),
      total_unsettled_usdc: formatUsdcUnits(unsettled),
      fee_policy: FEE_POLICY_SUMMARY,
      suppliers,
    };
  }

  return {
    recordSale,
    recordPayout,
    getSummary,
    getSettlementReport(nowMs = nowFn()) {
      return { ...getSummary(nowMs), recent_sales: sales.slice(-50).reverse(), recent_payouts: payouts.slice(-50).reverse() };
    },
    getSupplier(id, nowMs = nowFn()) {
      return buildSupplierRow(id, nowMs);
    },
    flush() {
      return writeQueue;
    },
  };
}
