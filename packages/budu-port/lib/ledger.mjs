// 부두 게이트웨이 수수료·공급사 정산 영속 원장.
//
// 원칙:
//   - Pay-on-Success 정산이 실제로 완료(유효한 솔라나 TX 서명 확인)된 거래만 기록한다.
//   - 정산 TX 서명(`tx`)·배치 ID(`batch_id`) 멱등성 + 2단계 예약(`pending_payouts`)으로 이중 송금을 차단한다.
//   - 단일 프로세스 잠금(`.lock`)·네트워크/지갑 바인딩·16 MiB 쓰기 상한·쓰기 실패 복구(`retryFlush`)를 보장한다.

import { isValidSolanaAddress, isValidSolanaSignature } from "./config.mjs";
import {
  BATCH_ID_RE,
  buildLedgerSummary,
  buildSupplierRow,
  LEDGER_VERSION,
  loadLedgerFile,
  MAX_LEDGER_BYTES,
} from "./ledger-validate.mjs";
import { acquireLedgerLock, formatUsdcUnits, parseMicroUnits, writeJsonAtomic } from "./money.mjs";
import { calculateFeeSplit, SUPPLIER_ID_RE } from "./suppliers.mjs";

/** 부두 게이트웨이 수수료·공급사 정산 원장 인스턴스를 생성한다. */
export function createRevenueLedger({
  filePath = "",
  registry,
  networkId = "",
  gatewayPayTo = "",
  nowFn = () => Date.now(),
  writeAtomicFn = writeJsonAtomic,
  maxLedgerBytes = MAX_LEDGER_BYTES,
} = {}) {
  const sales = [];
  const payouts = [];
  const pendingPayouts = [];
  const salesByTx = new Map();
  const saleFlushByTx = new Map();
  const payoutsByBatch = new Map();
  const pendingByBatch = new Map();
  const payoutsByTx = new Map();

  let lock = null;
  let lastBytes = 0;
  let reservedSaleBytes = 0;
  let persistenceHealthy = true;
  let lastWriteError = "";
  let queueTail = Promise.resolve();
  let lastFlushPromise = Promise.resolve();

  if (filePath) {
    lock = acquireLedgerLock(filePath);
    try {
      const loaded = loadLedgerFile(filePath, networkId, gatewayPayTo);
      if (loaded) {
        lastBytes = loaded.byteSize;
        for (const s of loaded.sales) {
          salesByTx.set(s.tx, s);
          sales.push(s);
        }
        for (const p of loaded.payouts) {
          payoutsByBatch.set(p.batch_id, p);
          payoutsByTx.set(p.tx, p.batch_id);
          payouts.push(p);
        }
        for (const r of loaded.pendingPayouts) {
          pendingByBatch.set(r.batch_id, r);
          if (r.tx) payoutsByTx.set(r.tx, r.batch_id);
          pendingPayouts.push(r);
        }
      }
    } catch (e) {
      lock.release();
      throw e;
    }
  }

  const snapshotObject = () => ({
    v: LEDGER_VERSION,
    network: networkId,
    gateway_pay_to: gatewayPayTo,
    sales,
    payouts,
    pending_payouts: pendingPayouts,
  });

  function assertCapacityForAddition(extraObj) {
    if (!filePath) return;
    const extraBytes = Buffer.byteLength(JSON.stringify(extraObj, null, 2), "utf8") + 16;
    if (lastBytes + extraBytes + 512 <= maxLedgerBytes) return;
    const totalBytes = Buffer.byteLength(`${JSON.stringify(snapshotObject(), null, 2)}\n`, "utf8") + extraBytes;
    if (totalBytes > maxLedgerBytes) {
      persistenceHealthy = false;
      lastWriteError = "ledger_capacity_exceeded";
      throw new Error(`원장 크기가 상한(${maxLedgerBytes} B)에 도달했습니다 — 보관/압축 전까지 새 기록을 중단합니다.`);
    }
  }

  function enqueueFlush() {
    if (!filePath) return Promise.resolve();
    const copy = structuredClone(snapshotObject());
    const next = queueTail.then(() => {
      try {
        lastBytes = writeAtomicFn(filePath, copy, maxLedgerBytes);
        persistenceHealthy = true;
        lastWriteError = "";
      } catch (err) {
        persistenceHealthy = false;
        lastWriteError = err instanceof Error ? err.message : String(err);
        throw err;
      }
    });
    lastFlushPromise = next;
    queueTail = next.catch(() => {});
    return next;
  }

  function promoUsedBySupplier(supplierId) {
    let total = 0n;
    for (const s of sales) {
      if (s.supplier_id === supplierId) total += BigInt(s.promo_applied_units);
    }
    return total;
  }

  const rowFor = (supplierId, nowMs) =>
    buildSupplierRow({ registry, sales, payouts, pendingPayouts, supplierId, nowMs });

  function recordSale({ tx, path: paidPath, grossUnits, payer = "", supplierId = "", nowMs = nowFn() }) {
    const cleanTx = String(tx ?? "").trim();
    if (!isValidSolanaSignature(cleanTx)) throw new Error("유효한 솔라나 정산 TX 서명이 아닙니다.");
    if (payoutsByTx.has(cleanTx)) throw new Error(`거래 TX(${cleanTx})가 이미 정산 출금 TX 로 사용되었습니다.`);

    const cleanPath = String(paidPath ?? "").trim();
    const cleanPayer = String(payer ?? "").trim();
    const gross = parseMicroUnits(grossUnits, "grossUnits");
    if (gross <= 0n) throw new Error("거래 금액은 0보다 커야 합니다.");
    const supplier = supplierId ? registry.get(supplierId) : registry.forRoute(cleanPath);
    if (!supplier) throw new Error(`라우트(${cleanPath})에 등록된 공급사를 찾을 수 없습니다.`);

    const existing = salesByTx.get(cleanTx);
    if (existing) {
      const same =
        existing.path === cleanPath &&
        existing.supplier_id === supplier.id &&
        existing.gross_units === gross.toString() &&
        existing.payer === cleanPayer;
      if (!same) {
        throw new Error(`거래 TX(${cleanTx})가 기존 원장 거래와 충돌합니다(수동 대사 필요).`);
      }
      return { recorded: false, duplicate: true, entry: existing, flush: saleFlushByTx.get(cleanTx) ?? lastFlushPromise };
    }

    const split = calculateFeeSplit({
      supplier,
      grossUnits: gross,
      cumulativePromoUnits: promoUsedBySupplier(supplier.id),
      nowMs,
    });
    const entry = {
      tx: cleanTx,
      ts: new Date(nowMs).toISOString(),
      path: cleanPath,
      supplier_id: supplier.id,
      billing_mode: supplier.billing_mode,
      payer: cleanPayer,
      gross_units: split.gross_units.toString(),
      fee_units: split.fee_units.toString(),
      gateway_direct_units: split.gateway_direct_units.toString(),
      supplier_net_units: split.supplier_net_units.toString(),
      public_raw_units: split.public_raw_units.toString(),
      promo_applied_units: split.promo_applied_units.toString(),
      taxable_units: split.taxable_units.toString(),
      taxable_fee_bps: split.taxable_fee_bps,
      fee_reason: split.reason,
    };
    assertCapacityForAddition(entry);
    salesByTx.set(cleanTx, entry);
    sales.push(entry);
    const flush = enqueueFlush();
    saleFlushByTx.set(cleanTx, flush);
    return { recorded: true, duplicate: false, entry, split, flush };
  }

  function reservePayout({
    batchId,
    supplierId,
    payoutWallet,
    amountUnits,
    mode = "onchain_transfer",
    manualTx = "",
    nowMs = nowFn(),
  }) {
    if (!persistenceHealthy) throw new Error("원장 저장소가 비정상 상태입니다 — 복구(flush) 전까지 정산을 중단합니다.");
    const cleanBatch = String(batchId ?? "").trim();
    if (!BATCH_ID_RE.test(cleanBatch)) throw new Error(`유효하지 않은 batch_id 입니다: "${batchId}"`);
    const cleanSup = String(supplierId ?? "").trim();
    if (!SUPPLIER_ID_RE.test(cleanSup)) throw new Error(`유효하지 않은 supplier_id 입니다: "${supplierId}"`);
    const cleanWallet = String(payoutWallet ?? "").trim();
    if (!isValidSolanaAddress(cleanWallet)) throw new Error("정산 수취 지갑 주소가 유효한 솔라나 주소가 아닙니다.");
    const units = parseMicroUnits(amountUnits, "amountUnits");
    if (units <= 0n) throw new Error("정산 금액은 0보다 커야 합니다.");
    const cleanManualTx = String(manualTx ?? "").trim();
    if (cleanManualTx && !isValidSolanaSignature(cleanManualTx)) {
      throw new Error("정산 온체인 TX 서명이 유효하지 않습니다.");
    }

    const targetMode = mode === "onchain_transfer" ? "onchain_transfer" : "manual_recorded";
    const done = payoutsByBatch.get(cleanBatch);
    if (done) {
      const same =
        done.supplier_id === cleanSup &&
        done.payout_wallet === cleanWallet &&
        done.amount_units === units.toString() &&
        done.mode === targetMode &&
        (!cleanManualTx || done.tx === cleanManualTx);
      if (!same) throw new Error(`batch_id("${cleanBatch}") 가 완료된 정산 기록과 충돌합니다.`);
      return { state: "already_completed", entry: done, flush: lastFlushPromise };
    }

    const existingPending = pendingByBatch.get(cleanBatch);
    if (existingPending) {
      const same =
        existingPending.supplier_id === cleanSup &&
        existingPending.payout_wallet === cleanWallet &&
        existingPending.amount_units === units.toString() &&
        existingPending.mode === targetMode &&
        (!cleanManualTx || !existingPending.tx || existingPending.tx === cleanManualTx);
      if (!same) throw new Error(`batch_id("${cleanBatch}") 가 진행 중인 정산 예약과 충돌합니다.`);
      return { state: "existing_pending", reservation: structuredClone(existingPending), flush: lastFlushPromise };
    }

    if (cleanManualTx && (payoutsByTx.has(cleanManualTx) || salesByTx.has(cleanManualTx))) {
      throw new Error(`정산 TX(${cleanManualTx})가 이미 원장에 사용되었습니다.`);
    }

    const row = rowFor(cleanSup, nowMs);
    const available = BigInt(row.available_unsettled_units);
    if (units > available) {
      throw new Error(
        `정산 요청 금액(${formatUsdcUnits(units)} USDC)이 가용 미정산 잔액(${formatUsdcUnits(available)} USDC)을 초과합니다.`,
      );
    }

    const reservation = {
      batch_id: cleanBatch,
      ts: new Date(nowMs).toISOString(),
      supplier_id: cleanSup,
      payout_wallet: cleanWallet,
      amount_units: units.toString(),
      mode: mode === "onchain_transfer" ? "onchain_transfer" : "manual_recorded",
      tx: cleanManualTx,
      signed_wire_base64: "",
      last_valid_block_height: null,
      sign_slot: null,
    };
    assertCapacityForAddition(reservation);
    pendingByBatch.set(cleanBatch, reservation);
    if (cleanManualTx) payoutsByTx.set(cleanManualTx, cleanBatch);
    pendingPayouts.push(reservation);
    return { state: "reserved", reservation: structuredClone(reservation), flush: enqueueFlush() };
  }

  function attachPayoutBroadcast({ batchId, tx, signedWireBase64 = "", lastValidBlockHeight = null, signSlot = null }) {
    const cleanBatch = String(batchId ?? "").trim();
    const pending = pendingByBatch.get(cleanBatch);
    if (!pending) throw new Error(`진행 중인 정산 예약(${cleanBatch})을 찾을 수 없습니다.`);
    const cleanTx = String(tx ?? "").trim();
    if (!isValidSolanaSignature(cleanTx)) throw new Error("유효하지 않은 정산 브로드캐스트 TX 서명입니다.");
    if (pending.tx && pending.tx !== cleanTx) {
      throw new Error(`예약(${cleanBatch})에 이미 다른 TX 서명이 연결되어 있습니다.`);
    }
    const existingOwner = payoutsByTx.get(cleanTx);
    if ((existingOwner && existingOwner !== cleanBatch) || salesByTx.has(cleanTx)) {
      throw new Error(`정산 TX(${cleanTx})가 이미 다른 원장 기록에 사용되었습니다.`);
    }
    const nextMeta = { tx: cleanTx, signed_wire_base64: String(signedWireBase64 ?? ""), last_valid_block_height: lastValidBlockHeight, sign_slot: signSlot };
    assertCapacityForAddition(nextMeta);
    pending.tx = cleanTx;
    pending.signed_wire_base64 = nextMeta.signed_wire_base64;
    pending.last_valid_block_height = lastValidBlockHeight;
    pending.sign_slot = signSlot;
    payoutsByTx.set(cleanTx, cleanBatch);
    return { reservation: structuredClone(pending), flush: enqueueFlush() };
  }

  function finalizePendingPayout({ batchId, tx, nowMs = nowFn() }) {
    const cleanBatch = String(batchId ?? "").trim();
    const cleanTx = String(tx ?? "").trim();
    if (!isValidSolanaSignature(cleanTx)) throw new Error("정산 온체인 TX 서명이 유효하지 않습니다.");

    const already = payoutsByBatch.get(cleanBatch);
    if (already) {
      if (already.tx !== cleanTx) throw new Error(`batch_id("${cleanBatch}") 확정 TX 가 기존 기록과 다릅니다.`);
      return { recorded: false, duplicate: true, entry: already, flush: lastFlushPromise };
    }
    const pending = pendingByBatch.get(cleanBatch);
    if (!pending) throw new Error(`확정할 정산 예약(${cleanBatch})이 존재하지 않습니다.`);
    if (pending.tx && pending.tx !== cleanTx) {
      throw new Error(`예약(${cleanBatch})에 기록된 TX 와 확정 TX 가 다릅니다.`);
    }
    const txOwner = payoutsByTx.get(cleanTx);
    if ((txOwner && txOwner !== cleanBatch) || salesByTx.has(cleanTx)) {
      throw new Error(`정산 TX(${cleanTx})가 이미 다른 기록에 사용되었습니다.`);
    }

    const entry = {
      batch_id: pending.batch_id,
      ts: new Date(nowMs).toISOString(),
      supplier_id: pending.supplier_id,
      payout_wallet: pending.payout_wallet,
      amount_units: pending.amount_units,
      tx: cleanTx,
      mode: pending.mode,
    };
    const idx = pendingPayouts.indexOf(pending);
    if (idx >= 0) pendingPayouts.splice(idx, 1);
    pendingByBatch.delete(cleanBatch);
    payoutsByBatch.set(cleanBatch, entry);
    payoutsByTx.set(cleanTx, cleanBatch);
    payouts.push(entry);
    return { recorded: true, duplicate: false, entry, flush: enqueueFlush() };
  }

  function releasePendingPayout({ batchId }) {
    const cleanBatch = String(batchId ?? "").trim();
    const pending = pendingByBatch.get(cleanBatch);
    if (!pending) return { released: false, flush: lastFlushPromise };
    const idx = pendingPayouts.indexOf(pending);
    if (idx >= 0) pendingPayouts.splice(idx, 1);
    pendingByBatch.delete(cleanBatch);
    if (pending.tx && payoutsByTx.get(pending.tx) === cleanBatch) {
      payoutsByTx.delete(pending.tx);
    }
    return { released: true, flush: enqueueFlush() };
  }

  function recordPayout(params) {
    const res = reservePayout({ ...params, manualTx: params.tx });
    if (res.state === "already_completed") {
      return { recorded: false, duplicate: true, entry: res.entry, flush: res.flush };
    }
    return finalizePendingPayout({ batchId: params.batchId, tx: params.tx, nowMs: params.nowMs });
  }

  const getSummary = (nowMs = nowFn()) =>
    buildLedgerSummary({ registry, sales, payouts, pendingPayouts, nowMs });

  return {
    recordSale,
    reservePayout,
    attachPayoutBroadcast,
    finalizePendingPayout,
    releasePendingPayout,
    recordPayout,
    getSummary,
    getSettlementReport(nowMs = nowFn()) {
      return {
        ...getSummary(nowMs),
        health: { healthy: persistenceHealthy, last_error: lastWriteError, size_bytes: lastBytes, max_bytes: maxLedgerBytes },
        pending_payouts: pendingPayouts.map(({ signed_wire_base64: _w, ...rest }) => rest),
        recent_sales: sales.slice(-50).reverse(),
        recent_payouts: payouts.slice(-50).reverse(),
      };
    },
    getSupplier: (id, nowMs = nowFn()) => rowFor(id, nowMs),
    getPayoutByBatch: (batchId) => {
      const p = payoutsByBatch.get(String(batchId ?? "").trim());
      return p ? { ...p } : null;
    },
    getPendingByBatch: (batchId) => {
      const r = pendingByBatch.get(String(batchId ?? "").trim());
      return r ? structuredClone(r) : null;
    },
    getPendingByBatchPrefix: (prefix) => {
      const p = `${String(prefix ?? "").trim()}:`;
      return pendingPayouts.filter((r) => r.batch_id === `${p}${r.supplier_id}`).map((r) => structuredClone(r));
    },
    isHealthy: () => persistenceHealthy,
    markUnhealthy: (reason = "persistence_error") => {
      persistenceHealthy = false;
      lastWriteError = String(reason);
    },
    canAcceptSale: (reserveBytes = 4096) =>
      persistenceHealthy && (!filePath || lastBytes + reservedSaleBytes + reserveBytes <= maxLedgerBytes),
    reserveSaleCapacity(reserveBytes = 4096) {
      if (!persistenceHealthy || (filePath && lastBytes + reservedSaleBytes + reserveBytes > maxLedgerBytes)) return null;
      reservedSaleBytes += reserveBytes;
      let released = false;
      return () => {
        if (released) return;
        released = true;
        reservedSaleBytes = Math.max(0, reservedSaleBytes - reserveBytes);
      };
    },
    retryFlush: () => enqueueFlush(),
    flush: () => lastFlushPromise,
    close() {
      lock?.release();
      lock = null;
    },
  };
}
