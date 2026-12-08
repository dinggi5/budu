// 부두 게이트웨이 공급사 USDC 일괄 정산 플래너 및 솔라나 SPL TransferChecked 실행기.
//
// 원칙:
//   - 주기 또는 최소 임계액(`min_payout_units`) 도달 공급사를 대상으로 미정산 USDC 를 일괄 정산한다.
//   - 동일 공급사에 대한 동시 정산 요청은 프로세스 내 잠금(`inFlightSuppliers`)으로 직렬화해 이중 송금을 차단한다.
//   - 온체인 송금 전 RPC genesis hash 로 데브넷/메인넷 네트워크 일치를 검증한다.

import crypto from "node:crypto";
import {
  appendTransactionMessageInstructions,
  createKeyPairSignerFromPrivateKeyBytes,
  createSolanaRpc,
  createTransactionMessage,
  getBase64EncodedWireTransaction,
  pipe,
  setTransactionMessageFeePayerSigner,
  setTransactionMessageLifetimeUsingBlockhash,
  signTransactionMessageWithSigners,
} from "@solana/kit";
import {
  findAssociatedTokenPda,
  getCreateAssociatedTokenIdempotentInstruction,
  getTransferCheckedInstruction,
  TOKEN_PROGRAM_ADDRESS,
} from "@solana-program/token";
import { isValidSolanaAddress, isValidSolanaSignature } from "./config.mjs";
import { formatUsdcUnits, parseMicroUnits, USDC_DECIMALS } from "./suppliers.mjs";

export const CLUSTER_META = Object.freeze({
  devnet: {
    genesis: "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG",
    rpcUrl: "https://api.devnet.solana.com",
    usdcMint: "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU",
    explorerSuffix: "?cluster=devnet",
  },
  mainnet: {
    genesis: "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d",
    rpcUrl: "https://api.mainnet-beta.solana.com",
    usdcMint: "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v",
    explorerSuffix: "",
  },
});

const RPC_TIMEOUT_MS = 10_000;
const CONFIRM_DEADLINE_MS = 45_000;

export function explorerTxUrl(tx, networkKey = "mainnet") {
  const meta = CLUSTER_META[networkKey] ?? CLUSTER_META.mainnet;
  return `https://explorer.solana.com/tx/${tx}${meta.explorerSuffix}`;
}

/** 미정산 잔액이 임계액에 도달한 공급사(또는 지정 공급사)의 정산 계획을 생성한다. */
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

    const unsettled = BigInt(row.unsettled_units);
    if (unsettled <= 0n) continue;
    if (!force && !row.eligible_for_payout) continue;

    const plannedUnits = amountUnits != null ? parseMicroUnits(amountUnits, "amountUnits") : unsettled;
    if (plannedUnits <= 0n) continue;
    if (plannedUnits > unsettled) {
      throw new Error(
        `공급사(${row.supplier_id}) 정산 금액(${formatUsdcUnits(plannedUnits)} USDC)이 미정산 잔액(${row.unsettled_usdc} USDC)을 초과합니다.`,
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
    });
  }
  return items;
}

/** 실제 솔라나 SPL Token TransferChecked 로 공급사 수취 지갑에 USDC 를 정산 송금한다. */
export async function executeUsdcPayout({
  networkKey = "devnet",
  rpcUrl = "",
  signerSecretBytes,
  recipientAddress,
  amountUnits,
  createDestAta = true,
}) {
  const meta = CLUSTER_META[networkKey];
  if (!meta) throw new Error(`지원하지 않는 네트워크입니다: "${networkKey}"`);
  if (!isValidSolanaAddress(recipientAddress)) {
    throw new Error("수취 솔라나 주소가 올바르지 않습니다.");
  }
  const units = parseMicroUnits(amountUnits, "amountUnits");
  if (units <= 0n) throw new Error("정산 송금 금액은 0보다 커야 합니다.");
  if (!(signerSecretBytes instanceof Uint8Array) || signerSecretBytes.length !== 32) {
    throw new Error("게이트웨이 서명자 비밀키는 32바이트 Uint8Array 여야 합니다.");
  }

  const rpc = createSolanaRpc(rpcUrl || meta.rpcUrl);
  const sendRpc = (plan) => plan.send({ abortSignal: AbortSignal.timeout(RPC_TIMEOUT_MS) });

  const genesis = await sendRpc(rpc.getGenesisHash());
  if (genesis !== meta.genesis) {
    throw new Error(`RPC genesis 불일치: 기대=${meta.genesis}, 실제=${genesis}`);
  }

  const signer = await createKeyPairSignerFromPrivateKeyBytes(signerSecretBytes);
  const [sourceAta] = await findAssociatedTokenPda({
    owner: signer.address,
    mint: meta.usdcMint,
    tokenProgram: TOKEN_PROGRAM_ADDRESS,
  });
  const [destAta] = await findAssociatedTokenPda({
    owner: recipientAddress,
    mint: meta.usdcMint,
    tokenProgram: TOKEN_PROGRAM_ADDRESS,
  });

  const instructions = [];
  if (createDestAta) {
    instructions.push(
      getCreateAssociatedTokenIdempotentInstruction({
        payer: signer,
        ata: destAta,
        owner: recipientAddress,
        mint: meta.usdcMint,
      }),
    );
  }
  instructions.push(
    getTransferCheckedInstruction({
      source: sourceAta,
      mint: meta.usdcMint,
      destination: destAta,
      authority: signer,
      amount: units,
      decimals: USDC_DECIMALS,
    }),
  );

  const { value: latest } = await sendRpc(rpc.getLatestBlockhash());
  const msg = pipe(
    createTransactionMessage({ version: 0 }),
    (m) => setTransactionMessageFeePayerSigner(signer, m),
    (m) => setTransactionMessageLifetimeUsingBlockhash(latest, m),
    (m) => appendTransactionMessageInstructions(instructions, m),
  );
  const signed = await signTransactionMessageWithSigners(msg);
  const tx = await sendRpc(
    rpc.sendTransaction(getBase64EncodedWireTransaction(signed), {
      encoding: "base64",
      preflightCommitment: "confirmed",
    }),
  );
  if (!isValidSolanaSignature(tx)) {
    throw new Error("RPC 가 유효한 솔라나 거래 서명을 반환하지 않았습니다.");
  }

  const deadline = Date.now() + CONFIRM_DEADLINE_MS;
  while (Date.now() < deadline) {
    const { value } = await sendRpc(rpc.getSignatureStatuses([tx]));
    const st = value[0];
    if (st?.err) {
      throw new Error(`정산 온체인 전송 실패(${tx}): ${JSON.stringify(st.err)}`);
    }
    if (st?.confirmationStatus === "confirmed" || st?.confirmationStatus === "finalized") {
      return {
        tx,
        source_ata: sourceAta,
        destination_ata: destAta,
        amount_units: units.toString(),
        amount_usdc: formatUsdcUnits(units),
        explorer_url: explorerTxUrl(tx, networkKey),
      };
    }
    await new Promise((r) => setTimeout(r, 1000));
  }
  throw new Error(`정산 트랜잭션 확정을 제한 시간 내에 확인하지 못했습니다(tx=${tx}).`);
}

/**
 * 공급사 정산 배치를 실행하거나 외부 온체인 지급 TX 증빙을 원장에 기록한다.
 * 동일 공급사의 중복 동시 정산을 막기 위해 `inFlight` 세트로 보호한다.
 */
export function createPayoutRunner({ ledger, net, gatewayPayTo = "", transferFn = null }) {
  const inFlight = new Set();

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
    const plan = planSupplierPayouts({
      ledger,
      gatewayPayTo,
      supplierId,
      amountUnits,
      force,
      includeSelfWallet,
      nowMs,
    });
    if (dryRun || plan.length === 0) {
      return { dry_run: true, count: plan.length, items: plan };
    }
    if (manualTx && plan.length > 1) {
      throw new Error("수동 TX 증빙 기록(manual_tx)은 공급사 한 곳(supplier_id)만 지정해야 합니다.");
    }
    if (!manualTx && typeof transferFn !== "function") {
      throw new Error("온체인 자동 송금 실행기가 설정되지 않았습니다 — dry_run 또는 manual_tx 증빙 기록을 사용하세요.");
    }

    const results = [];
    for (const item of plan) {
      if (inFlight.has(item.supplier_id)) {
        throw new Error(`공급사(${item.supplier_id}) 정산이 이미 진행 중입니다.`);
      }
      inFlight.add(item.supplier_id);
      try {
        const effectiveBatch =
          batchId && plan.length === 1
            ? batchId
            : `payout-${item.supplier_id}-${nowMs}-${crypto.randomBytes(3).toString("hex")}`;
        let tx;
        let mode;
        if (manualTx) {
          tx = manualTx.trim();
          mode = "manual_recorded";
        } else {
          const sent = await transferFn({
            supplierId: item.supplier_id,
            recipientAddress: item.payout_wallet,
            amountUnits: BigInt(item.amount_units),
            batchId: effectiveBatch,
            networkKey: net.key,
          });
          tx = String(sent?.tx ?? "").trim();
          mode = "onchain_transfer";
        }
        const rec = ledger.recordPayout({
          batchId: effectiveBatch,
          supplierId: item.supplier_id,
          payoutWallet: item.payout_wallet,
          amountUnits: BigInt(item.amount_units),
          tx,
          mode,
          nowMs,
        });
        await rec.flush;
        results.push({
          ...rec.entry,
          amount_usdc: formatUsdcUnits(rec.entry.amount_units),
          duplicate: rec.duplicate,
          explorer_url: explorerTxUrl(rec.entry.tx, net.key),
        });
      } finally {
        inFlight.delete(item.supplier_id);
      }
    }
    return { dry_run: false, count: results.length, items: results };
  };
}
