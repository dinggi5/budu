// 솔라나 SPL USDC 정산 트랜잭션 서명 · 브로드캐스트/확정 · 수동 TX 온체인 검증 헬퍼.
// 브로드캐스트 전에 로컬 서명·와이어 바이트·블록해시 수명을 원장에 먼저 기록할 수 있게 2단계로 분리했다.

import {
  appendTransactionMessageInstructions,
  createKeyPairSignerFromPrivateKeyBytes,
  createSolanaRpc,
  createTransactionMessage,
  getBase64EncodedWireTransaction,
  getSignatureFromTransaction,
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

function makeRpc(networkKey, rpcUrl, rpcOverride = null) {
  const meta = CLUSTER_META[networkKey];
  if (!meta) throw new Error(`지원하지 않는 네트워크입니다: "${networkKey}"`);
  const rpc = rpcOverride ?? createSolanaRpc(rpcUrl || meta.rpcUrl);
  const sendRpc = (plan) =>
    typeof plan?.send === "function" ? plan.send({ abortSignal: AbortSignal.timeout(RPC_TIMEOUT_MS) }) : Promise.resolve(plan);
  return { meta, rpc, sendRpc };
}

async function assertGenesis(rpc, sendRpc, meta) {
  const genesis = await sendRpc(rpc.getGenesisHash());
  if (genesis !== meta.genesis) {
    throw new Error(`RPC genesis 불일치: 기대=${meta.genesis}, 실제=${genesis}`);
  }
}

/**
 * 1단계: 게이트웨이 서명 지갑 일치와 genesis 를 검증한 뒤 SPL TransferChecked 를 로컬 서명한다.
 * 브로드캐스트 전에 호출자가 `tx`, `signedWireBase64`, `lastValidBlockHeight` 를 원장에 영속화한다.
 */
export async function buildSignedUsdcPayout({
  networkKey = "devnet",
  rpcUrl = "",
  rpc: rpcOverride = null,
  signerSecretBytes,
  expectedGatewayAddress,
  recipientAddress,
  amountUnits,
  createDestAta = true,
}) {
  if (!isValidSolanaAddress(expectedGatewayAddress)) {
    throw new Error("게이트웨이 기대 수취 지갑 주소(expectedGatewayAddress)가 올바르지 않습니다.");
  }
  if (!isValidSolanaAddress(recipientAddress)) {
    throw new Error("수취 솔라나 주소가 올바르지 않습니다.");
  }
  const units = parseMicroUnits(amountUnits, "amountUnits");
  if (units <= 0n) throw new Error("정산 송금 금액은 0보다 커야 합니다.");
  if (!(signerSecretBytes instanceof Uint8Array) || signerSecretBytes.length !== 32) {
    throw new Error("게이트웨이 서명자 비밀키는 32바이트 Uint8Array 여야 합니다.");
  }

  const signer = await createKeyPairSignerFromPrivateKeyBytes(signerSecretBytes);
  if (signer.address !== expectedGatewayAddress) {
    throw new Error(`게이트웨이 서명자 지갑(${signer.address})이 설정된 PAY_TO(${expectedGatewayAddress})와 일치하지 않습니다.`);
  }

  const { meta, rpc, sendRpc } = makeRpc(networkKey, rpcUrl, rpcOverride);
  await assertGenesis(rpc, sendRpc, meta);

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

  const { context: bhCtx, value: latest } = await sendRpc(rpc.getLatestBlockhash());
  const rawSignSlot = Number(bhCtx?.slot ?? 0);
  const signSlot = Number.isSafeInteger(rawSignSlot) && rawSignSlot > 0 ? rawSignSlot : null;
  const msg = pipe(
    createTransactionMessage({ version: 0 }),
    (m) => setTransactionMessageFeePayerSigner(signer, m),
    (m) => setTransactionMessageLifetimeUsingBlockhash(latest, m),
    (m) => appendTransactionMessageInstructions(instructions, m),
  );
  const signed = await signTransactionMessageWithSigners(msg);
  const tx = String(getSignatureFromTransaction(signed));
  if (!isValidSolanaSignature(tx)) {
    throw new Error("로컬 서명에서 유효한 솔라나 거래 서명을 추출하지 못했습니다.");
  }
  return {
    tx,
    signedWireBase64: getBase64EncodedWireTransaction(signed),
    lastValidBlockHeight: Number(latest.lastValidBlockHeight),
    signSlot,
    source_ata: sourceAta,
    destination_ata: destAta,
    amount_units: units.toString(),
    amount_usdc: formatUsdcUnits(units),
  };
}

/**
 * 2단계: 이미 영속화된 서명 트랜잭션을 브로드캐스트(또는 재전송/상태 대사)하고 확정·실패·만료를 판정한다.
 * 반환 `state`: `"confirmed"` | `"failed"` | `"expired"` | `"pending"` (pending 은 예약을 유지해 이중 송금 방지).
 */
function stringifyRpcErr(err) {
  try {
    return JSON.stringify(err, (_k, v) => (typeof v === "bigint" ? v.toString() : v));
  } catch {
    return String(err);
  }
}

function definitiveError(message) {
  const err = new Error(message);
  err.definitive = true;
  return err;
}

function classifyStatus(st, tx, networkKey) {
  if (!st || (st.confirmationStatus !== "confirmed" && st.confirmationStatus !== "finalized")) return null;
  if (st.err) return { state: "failed", tx, reason: stringifyRpcErr(st.err) };
  return { state: "confirmed", tx, explorer_url: explorerTxUrl(tx, networkKey) };
}

async function isDefinitivelyExpired(rpc, sendRpc, lastValidBlockHeight, signSlot, statusRes) {
  if (!statusRes?.absent || lastValidBlockHeight == null || !signSlot) return false;
  if (typeof rpc.getEpochInfo !== "function" || typeof rpc.minimumLedgerSlot !== "function") return false;
  try {
    const [epoch, minLedger] = await Promise.all([
      sendRpc(rpc.getEpochInfo({ commitment: "finalized" })),
      sendRpc(rpc.minimumLedgerSlot()),
    ]);
    const finHeight = Number(epoch?.blockHeight ?? 0);
    const finSlot = Number(epoch?.absoluteSlot ?? 0);
    const validMin = typeof minLedger === "number" || typeof minLedger === "bigint" || (typeof minLedger === "string" && /^\d+$/.test(minLedger));
    if (!validMin) return false;
    const minSlot = Number(minLedger);
    return finHeight > lastValidBlockHeight && finSlot > 0 && statusRes.ctxSlot >= finSlot && Number.isSafeInteger(minSlot) && minSlot >= 0 && minSlot <= signSlot;
  } catch {
    return false;
  }
}

export async function broadcastAndConfirmPayout({
  networkKey = "devnet", rpcUrl = "", rpc: rpcOverride = null, tx,
  signedWireBase64 = "", lastValidBlockHeight = null, signSlot = null,
  confirmDeadlineMs = CONFIRM_DEADLINE_MS, pollIntervalMs = 1000,
}) {
  if (!isValidSolanaSignature(tx)) throw new Error("브로드캐스트할 TX 서명이 올바르지 않습니다.");
  const { meta, rpc, sendRpc } = makeRpc(networkKey, rpcUrl, rpcOverride);
  await assertGenesis(rpc, sendRpc, meta);

  const checkStatus = async () => {
    const res = await sendRpc(rpc.getSignatureStatuses([tx], { searchTransactionHistory: true }));
    const vals = Array.isArray(res?.value) ? res.value : null;
    return {
      status: vals && vals.length === 1 ? vals[0] : null,
      absent: Boolean(vals && vals.length === 1 && vals[0] === null),
      ctxSlot: Number(res?.context?.slot ?? 0),
    };
  };

  const initialVerdict = classifyStatus((await checkStatus()).status, tx, networkKey);
  if (initialVerdict) return initialVerdict;

  if (signedWireBase64) {
    const height = lastValidBlockHeight != null ? Number(await sendRpc(rpc.getBlockHeight())) : 0;
    if (lastValidBlockHeight == null || height <= lastValidBlockHeight) {
      try {
        await sendRpc(
          rpc.sendTransaction(signedWireBase64, {
            encoding: "base64",
            preflightCommitment: "confirmed",
          }),
        );
      } catch (err) {
        const msg = String(err?.message ?? err);
        if (!/AlreadyProcessed|already been processed/i.test(msg)) {
          // 전송 오류가 네트워크 단절일 수도 있으므로 상태 조회 실패는 절대 null(만료)로 바꾸지 않고 pending 을 유지한다.
          let afterRes;
          try {
            afterRes = await checkStatus();
          } catch {
            return { state: "pending", tx, reason: "broadcast_uncertain" };
          }
          const afterVerdict = classifyStatus(afterRes.status, tx, networkKey);
          if (afterVerdict) return afterVerdict;
          if (/BlockhashNotFound|Blockhash not found/i.test(msg) && (await isDefinitivelyExpired(rpc, sendRpc, lastValidBlockHeight, signSlot, afterRes))) {
            return { state: "expired", tx, reason: "blockhash_expired" };
          }
          return { state: "pending", tx, reason: "broadcast_uncertain" };
        }
      }
    }
  }

  const deadline = Date.now() + confirmDeadlineMs;
  while (Date.now() < deadline) {
    const stRes = await checkStatus();
    const verdict = classifyStatus(stRes.status, tx, networkKey);
    if (verdict) return verdict;
    if (lastValidBlockHeight != null && stRes.absent) {
      let h;
      try {
        h = Number(await sendRpc(rpc.getBlockHeight({ commitment: "finalized" })));
      } catch {
        return { state: "pending", tx, reason: "block_height_unavailable" };
      }
      if (h > lastValidBlockHeight) {
        let finalRes;
        try {
          finalRes = await checkStatus();
        } catch {
          return { state: "pending", tx, reason: "status_check_unavailable" };
        }
        const finalVerdict = classifyStatus(finalRes.status, tx, networkKey);
        if (finalVerdict) return finalVerdict;
        if (await isDefinitivelyExpired(rpc, sendRpc, lastValidBlockHeight, signSlot, finalRes)) {
          return { state: "expired", tx, reason: "blockhash_expired" };
        }
        return { state: "pending", tx, reason: "expiry_unconfirmed" };
      }
    }
    await new Promise((r) => setTimeout(r, pollIntervalMs));
  }
  return { state: "pending", tx, reason: "confirmation_timeout" };
}

/** 단일 호출용 래퍼(서명 + 브로드캐스트 + 확정). */
export async function executeUsdcPayout(params) {
  const prepared = await buildSignedUsdcPayout(params);
  const res = await broadcastAndConfirmPayout({
    networkKey: params.networkKey,
    rpcUrl: params.rpcUrl,
    rpc: params.rpc,
    tx: prepared.tx,
    signedWireBase64: prepared.signedWireBase64,
    lastValidBlockHeight: prepared.lastValidBlockHeight,
    signSlot: prepared.signSlot,
  });
  if (res.state !== "confirmed") {
    throw new Error(`정산 트랜잭션 미확정(state=${res.state}, tx=${prepared.tx})`);
  }
  return { ...prepared, explorer_url: res.explorer_url };
}

function extractAccountKey(entry) {
  return typeof entry === "string" ? entry : String(entry?.pubkey ?? "");
}

/** 수동 증빙 TX(`manual_tx`)가 지정 클러스터에서 게이트웨이→공급사 USDC ATA 로 정확히 전송됐는지 온체인 검증한다. */
export async function verifyOnChainUsdcTransfer({
  networkKey = "devnet",
  rpcUrl = "",
  rpc: rpcOverride = null,
  tx,
  expectedGatewayAddress,
  recipientAddress,
  amountUnits,
}) {
  if (!isValidSolanaSignature(tx)) throw definitiveError("검증할 정산 TX 서명이 올바르지 않습니다.");
  if (!isValidSolanaAddress(expectedGatewayAddress) || !isValidSolanaAddress(recipientAddress)) {
    throw definitiveError("게이트웨이 또는 수취 지갑 주소가 올바르지 않습니다.");
  }
  const units = parseMicroUnits(amountUnits, "amountUnits");
  if (units <= 0n) throw definitiveError("정산 검증 금액은 0보다 커야 합니다.");

  const { meta, rpc, sendRpc } = makeRpc(networkKey, rpcUrl, rpcOverride);
  await assertGenesis(rpc, sendRpc, meta);

  const txInfo = await sendRpc(
    rpc.getTransaction(tx, {
      encoding: "jsonParsed",
      maxSupportedTransactionVersion: 0,
      commitment: "confirmed",
    }),
  );
  if (!txInfo || !txInfo.meta) {
    throw new Error(`온체인에서 확정된 정산 TX(${tx})를 아직 찾지 못했습니다(일시적 미인덱싱 또는 RPC 지연).`);
  }
  if (txInfo.meta.err !== null && txInfo.meta.err !== undefined) {
    throw definitiveError(`정산 TX(${tx})가 온체인에서 실패한 거래입니다.`);
  }

  const [sourceAta] = await findAssociatedTokenPda({
    owner: expectedGatewayAddress,
    mint: meta.usdcMint,
    tokenProgram: TOKEN_PROGRAM_ADDRESS,
  });
  const [destAta] = await findAssociatedTokenPda({
    owner: recipientAddress,
    mint: meta.usdcMint,
    tokenProgram: TOKEN_PROGRAM_ADDRESS,
  });

  const topIxs = txInfo.transaction?.message?.instructions ?? [];
  const innerIxs = (txInfo.meta.innerInstructions ?? []).flatMap((g) => g.instructions ?? []);
  const allIxs = [...topIxs, ...innerIxs];
  const accountKeys = (txInfo.transaction?.message?.accountKeys ?? []).map(extractAccountKey);

  const ixMatched = allIxs.some((ix) => {
    const isTokenProg = ix?.program === "spl-token" || ix?.programId === TOKEN_PROGRAM_ADDRESS;
    if (!isTokenProg || !ix?.parsed || typeof ix.parsed !== "object") return false;
    const { type, info } = ix.parsed;
    if (!info || info.source !== sourceAta || info.destination !== destAta) return false;
    const auth = info.authority ?? info.multisigAuthority ?? "";
    if (auth !== expectedGatewayAddress) return false;
    if (type === "transferChecked") {
      return info.mint === meta.usdcMint && String(info.tokenAmount?.amount ?? "") === units.toString();
    }
    if (type === "transfer") {
      return String(info.amount ?? "") === units.toString();
    }
    return false;
  });
  const destIdx = accountKeys.indexOf(destAta);
  if (!ixMatched || destIdx < 0) {
    throw definitiveError(
      `정산 TX(${tx})에서 게이트웨이(${sourceAta}) → 공급사(${destAta}) ${formatUsdcUnits(units)} USDC 전송을 확인하지 못했습니다.`,
    );
  }
  if (!Array.isArray(txInfo.meta.preTokenBalances) || !Array.isArray(txInfo.meta.postTokenBalances)) {
    throw new Error(`정산 TX(${tx})의 토큰 잔액 배열이 RPC 응답에 누락되어 검증을 보류합니다.`);
  }
  const preDest = txInfo.meta.preTokenBalances.find((b) => b.accountIndex === destIdx && b.mint === meta.usdcMint);
  const postDest = txInfo.meta.postTokenBalances.find((b) => b.accountIndex === destIdx && b.mint === meta.usdcMint);
  const missingMeta = !postDest || !postDest.owner || (preDest && !preDest.owner)
    || typeof postDest.uiTokenAmount?.amount !== "string" || (preDest && typeof preDest.uiTokenAmount?.amount !== "string");
  if (missingMeta) {
    throw new Error(`정산 TX(${tx})의 토큰 잔액·소유자 증빙이 RPC 응답에 누락되어 검증을 보류합니다.`);
  }
  const preUnits = preDest ? BigInt(preDest.uiTokenAmount.amount) : 0n;
  const postUnits = BigInt(postDest.uiTokenAmount.amount);
  if (postDest.owner !== recipientAddress || (preDest && preDest.owner !== recipientAddress) || postUnits - preUnits !== units) {
    throw definitiveError(
      `정산 TX(${tx})의 수취 소유자 또는 순증가(${formatUsdcUnits(postUnits - preUnits)} USDC)가 요청(${formatUsdcUnits(units)} USDC)과 다릅니다.`,
    );
  }
  return { ok: true, tx, source_ata: sourceAta, destination_ata: destAta };
}
