// 부두 게이트웨이 공급사 USDC 일괄 정산 플래너 및 2단계 예약·복구 실행기.
//
// 원칙:
//   - 서명·송금 전 `batch_id` 검증 및 원장 예약(`reservePayout`)을 먼저 영속화한다.
//   - 브로드캐스트 전에 로컬 서명·와이어 바이트·블록해시 수명을 영속화해 타임아웃·재시작 후 동일 배치 재시도 시
//     이중 송금 없이 기존 서명을 대사(reconcile)한다.
//   - 공급사 잠금(`inFlight`)을 잡은 뒤 최신 가용 잔액을 다시 읽어 동시 정산 과지급을 차단한다.

import crypto from "node:crypto";
import { isValidSolanaAddress, isValidSolanaSignature } from "./config.mjs";
import { BATCH_ID_RE } from "./ledger-validate.mjs";
import {
  broadcastAndConfirmPayout,
  buildSignedUsdcPayout,
  CLUSTER_META,
  executeUsdcPayout,
  explorerTxUrl,
  verifyOnChainUsdcTransfer,
} from "./payout-chain.mjs";
import { formatUsdcUnits, parseMicroUnits } from "./suppliers.mjs";

export {
  broadcastAndConfirmPayout,
  buildSignedUsdcPayout,
  CLUSTER_META,
  executeUsdcPayout,
  explorerTxUrl,
  verifyOnChainUsdcTransfer,
};

/** 가용 미정산 잔액이 임계액에 도달한 공급사(또는 지정 공급사)의 정산 계획을 생성한다. */
export function planSupplierPayouts({
  ledger,
  gatewayPayTo = "",
  supplierId = "",
  amountUnits = null,
  force = false,
  includeSelfWallet = false,
  nowMs = Date.now(),
}) {
  const summary = ledger.getSummary(nowMs);
  const items = [];
  for (const row of summary.suppliers) {
    if (supplierId && row.supplier_id !== supplierId) continue;
    if (row.billing_mode === "public_raw_free" || row.gateway_owned) continue;
    if (!isValidSolanaAddress(row.payout_wallet)) continue;
    if (!includeSelfWallet && gatewayPayTo && row.payout_wallet === gatewayPayTo) continue;

    const available = BigInt(row.available_unsettled_units);
    if (available <= 0n) continue;
    if (!force && !row.eligible_for_payout) continue;

    const plannedUnits = amountUnits != null ? parseMicroUnits(amountUnits, "amountUnits") : available;
    if (plannedUnits <= 0n) throw new Error("정산 금액은 0보다 커야 합니다.");
    if (plannedUnits > available) {
      throw new Error(
        `공급사(${row.supplier_id}) 정산 금액(${formatUsdcUnits(plannedUnits)} USDC)이 가용 미정산 잔액(${row.available_unsettled_usdc} USDC)을 초과합니다.`,
      );
    }

    items.push({
      supplier_id: row.supplier_id,
      name: row.name,
      payout_wallet: row.payout_wallet,
      amount_units: plannedUnits.toString(),
      amount_usdc: formatUsdcUnits(plannedUnits),
      unsettled_units: row.unsettled_units,
      unsettled_usdc: row.unsettled_usdc,
      available_unsettled_units: row.available_unsettled_units,
      available_unsettled_usdc: row.available_unsettled_usdc,
    });
  }
  return items;
}

function deriveBatchId(baseBatchId, supplierId, multiSupplier, nowMs) {
  if (!baseBatchId) {
    return `payout-${supplierId}-${nowMs}-${crypto.randomBytes(3).toString("hex")}`;
  }
  const derived = multiSupplier ? `${baseBatchId}:${supplierId}` : baseBatchId;
  if (!BATCH_ID_RE.test(derived)) {
    throw new Error(`유효하지 않은 batch_id 입니다(3~96자 영숫자·._:-): "${derived}"`);
  }
  return derived;
}

/**
 * 공급사 정산 배치를 실행하거나 검증된 외부 온체인 지급 TX 증빙을 원장에 기록한다.
 * `prepareTransferFn` + `broadcastTransferFn` 으로 브로드캐스트 전 복구 기록 영속화를 지원한다.
 */
export function createPayoutRunner({
  ledger,
  net,
  gatewayPayTo = "",
  rpcUrl = "",
  prepareTransferFn = null,
  broadcastTransferFn = null,
  transferFn = null,
  verifyManualTxFn = null,
}) {
  const inFlight = new Set();
  const hasTwoPhase = typeof prepareTransferFn === "function" && typeof broadcastTransferFn === "function";
  const manualVerifier =
    verifyManualTxFn ??
    ((p) =>
      verifyOnChainUsdcTransfer({
        networkKey: net.key,
        rpcUrl,
        tx: p.tx,
        expectedGatewayAddress: gatewayPayTo,
        recipientAddress: p.recipientAddress,
        amountUnits: p.amountUnits,
      }));

  return async function runPayout({
    supplierId = "",
    batchId = "",
    amountUnits = null,
    dryRun = false,
    force = false,
    includeSelfWallet = false,
    manualTx = "",
    nowMs = Date.now(),
  } = {}) {
    const cleanBatch = String(batchId ?? "").trim();
    const cleanSup = String(supplierId ?? "").trim();
    const cleanManualTx = String(manualTx ?? "").trim();
    const explicitAmount = amountUnits != null ? parseMicroUnits(amountUnits, "amountUnits") : null;
    if (explicitAmount !== null && explicitAmount <= 0n) {
      throw new Error("정산 금액은 0보다 커야 합니다.");
    }
    if (cleanBatch && !BATCH_ID_RE.test(cleanBatch)) {
      throw new Error(`유효하지 않은 batch_id 입니다: "${batchId}"`);
    }
    if (cleanManualTx && !isValidSolanaSignature(cleanManualTx)) {
      throw new Error("수동 정산 TX 서명이 유효한 솔라나 서명이 아닙니다.");
    }
    if (!dryRun && !ledger.isHealthy()) {
      throw new Error("원장 저장소가 비정상 상태입니다 — 복구 전까지 정산을 실행할 수 없습니다.");
    }

    // 기존 완료·예약 배치의 멱등 재시도(잔액이 이미 0 이어도 동일 batchId 로 재호출 가능)를 먼저 처리한다.
    if (!dryRun && cleanBatch) {
      const existingDone = ledger.getPayoutByBatch(cleanBatch);
      const existingPending = ledger.getPendingByBatch(cleanBatch);
      if (existingDone || existingPending) {
        const ref = existingDone ?? existingPending;
        if (cleanSup && ref.supplier_id !== cleanSup) {
          throw new Error(`batch_id("${cleanBatch}") 가 다른 공급사(${ref.supplier_id})에 이미 사용되었습니다.`);
        }
        const targetUnits = explicitAmount ?? BigInt(ref.amount_units);
        if (targetUnits.toString() !== ref.amount_units) {
          throw new Error(`batch_id("${cleanBatch}") 요청 금액이 기존 기록(${ref.amount_units})과 다릅니다.`);
        }
        if (existingDone) {
          if (cleanManualTx && existingDone.tx !== cleanManualTx) {
            throw new Error(`batch_id("${cleanBatch}") 요청 TX 가 완료 기록과 다릅니다.`);
          }
          return {
            dry_run: false,
            count: 1,
            items: [{
              ...existingDone,
              amount_usdc: formatUsdcUnits(existingDone.amount_units),
              duplicate: true,
              explorer_url: explorerTxUrl(existingDone.tx, net.key),
            }],
          };
        }
        // 진행 중(pending) 배치 복구 경로: 아래 실행 루프로 단일 항목을 넘긴다.
        return await executeTargets(
          [{ supplier_id: ref.supplier_id, payout_wallet: ref.payout_wallet, recover_pending: true, amount_units: ref.amount_units }],
          { cleanBatch, explicitAmount: BigInt(ref.amount_units), force: true, cleanManualTx, nowMs },
        );
      }
    }

    const plan = planSupplierPayouts({
      ledger,
      gatewayPayTo,
      supplierId: cleanSup,
      amountUnits: explicitAmount,
      force,
      includeSelfWallet,
      nowMs,
    });
    if (dryRun || plan.length === 0) {
      return { dry_run: true, count: plan.length, items: plan };
    }
    if (cleanManualTx && plan.length > 1) {
      throw new Error("수동 TX 증빙 기록(manual_tx)은 공급사 한 곳(supplier_id)만 지정해야 합니다.");
    }
    if (!cleanManualTx && !hasTwoPhase && typeof transferFn !== "function") {
      throw new Error("온체인 자동 송금 실행기가 설정되지 않았습니다 — dry_run 또는 manual_tx 증빙 기록을 사용하세요.");
    }

    // 모든 대상의 배치 ID 유효성을 송금 전에 미리 검증한다.
    const multi = plan.length > 1;
    for (const item of plan) {
      deriveBatchId(cleanBatch, item.supplier_id, multi, nowMs);
    }

    return await executeTargets(plan, { cleanBatch, explicitAmount, force, cleanManualTx, nowMs });
  };

  async function executeTargets(targets, { cleanBatch, explicitAmount, force, cleanManualTx, nowMs }) {
    const multi = targets.length > 1;
    const results = [];

    for (const target of targets) {
      const supId = target.supplier_id;
      if (inFlight.has(supId)) {
        throw new Error(`공급사(${supId}) 정산이 이미 진행 중입니다.`);
      }
      inFlight.add(supId);
      try {
        const effectiveBatch = deriveBatchId(cleanBatch, supId, multi, nowMs);
        const liveRow = ledger.getSupplier(supId, nowMs);
        let units;
        if (target.recover_pending) {
          units = BigInt(target.amount_units);
        } else {
          const available = BigInt(liveRow.available_unsettled_units);
          if (explicitAmount !== null) {
            if (explicitAmount > available) {
              throw new Error(
                `공급사(${supId}) 정산 금액(${formatUsdcUnits(explicitAmount)} USDC)이 최신 가용 잔액(${formatUsdcUnits(available)} USDC)을 초과합니다.`,
              );
            }
            units = explicitAmount;
          } else {
            const minReq = force ? 1n : BigInt(liveRow.min_payout_units || "1");
            if (available <= 0n || available < minReq) continue;
            units = available;
          }
        }

        const mode = cleanManualTx ? "manual_recorded" : "onchain_transfer";
        const reserved = ledger.reservePayout({
          batchId: effectiveBatch,
          supplierId: supId,
          payoutWallet: liveRow.payout_wallet || target.payout_wallet,
          amountUnits: units,
          mode,
          manualTx: cleanManualTx,
          nowMs,
        });
        await reserved.flush;

        if (reserved.state === "already_completed") {
          results.push({
            ...reserved.entry,
            amount_usdc: formatUsdcUnits(reserved.entry.amount_units),
            duplicate: true,
            explorer_url: explorerTxUrl(reserved.entry.tx, net.key),
          });
          continue;
        }

        const reservation = reserved.reservation;
        let finalTx = "";

        if (cleanManualTx) {
          try {
            await manualVerifier({
              supplierId: supId,
              recipientAddress: reservation.payout_wallet,
              amountUnits: units,
              tx: cleanManualTx,
              networkKey: net.key,
            });
          } catch (err) {
            const rel = ledger.releasePendingPayout({ batchId: effectiveBatch });
            await rel.flush.catch(() => {});
            throw err;
          }
          finalTx = cleanManualTx;
        } else if (hasTwoPhase) {
          let tx = reservation.tx;
          let wire = reservation.signed_wire_base64;
          let lastValid = reservation.last_valid_block_height;
          if (!tx) {
            let prepared;
            try {
              prepared = await prepareTransferFn({
                supplierId: supId,
                recipientAddress: reservation.payout_wallet,
                amountUnits: units,
                batchId: effectiveBatch,
                networkKey: net.key,
              });
            } catch (err) {
              const rel = ledger.releasePendingPayout({ batchId: effectiveBatch });
              await rel.flush.catch(() => {});
              throw err;
            }
            tx = String(prepared?.tx ?? "").trim();
            wire = String(prepared?.signedWireBase64 ?? "");
            lastValid = prepared?.lastValidBlockHeight ?? null;
            const attached = ledger.attachPayoutBroadcast({
              batchId: effectiveBatch,
              tx,
              signedWireBase64: wire,
              lastValidBlockHeight: lastValid,
            });
            await attached.flush;
          }
          const outcome = await broadcastTransferFn({
            supplierId: supId,
            recipientAddress: reservation.payout_wallet,
            amountUnits: units,
            batchId: effectiveBatch,
            networkKey: net.key,
            tx,
            signedWireBase64: wire,
            lastValidBlockHeight: lastValid,
          });
          if (outcome?.state === "confirmed") {
            finalTx = tx;
          } else if (outcome?.state === "failed" || outcome?.state === "expired") {
            const rel = ledger.releasePendingPayout({ batchId: effectiveBatch });
            await rel.flush.catch(() => {});
            throw new Error(`정산 전송 실패 또는 만료(state=${outcome.state}, batch=${effectiveBatch}, tx=${tx})`);
          } else {
            throw new Error(
              `정산 트랜잭션 확정이 아직 보류 중입니다(batch=${effectiveBatch}, tx=${tx}) — 동일 batch_id 로 재시도해 대사하세요.`,
            );
          }
        } else {
          let sent;
          try {
            sent = await transferFn({
              supplierId: supId,
              recipientAddress: reservation.payout_wallet,
              amountUnits: units,
              batchId: effectiveBatch,
              networkKey: net.key,
            });
          } catch (err) {
            if (err?.broadcasted !== true) {
              const rel = ledger.releasePendingPayout({ batchId: effectiveBatch });
              await rel.flush.catch(() => {});
            }
            throw err;
          }
          const tx = String(sent?.tx ?? "").trim();
          if (sent?.state === "pending" && isValidSolanaSignature(tx)) {
            const attached = ledger.attachPayoutBroadcast({ batchId: effectiveBatch, tx });
            await attached.flush.catch(() => {});
            throw new Error(`정산 트랜잭션 확정 보류(batch=${effectiveBatch}, tx=${tx}) — 동일 batch_id 로 재시도하세요.`);
          }
          finalTx = tx;
        }

        const fin = ledger.finalizePendingPayout({ batchId: effectiveBatch, tx: finalTx, nowMs });
        await fin.flush;
        results.push({
          ...fin.entry,
          amount_usdc: formatUsdcUnits(fin.entry.amount_units),
          duplicate: fin.duplicate,
          explorer_url: explorerTxUrl(fin.entry.tx, net.key),
        });
      } finally {
        inFlight.delete(supId);
      }
    }

    return { dry_run: false, count: results.length, items: results };
  }
}
