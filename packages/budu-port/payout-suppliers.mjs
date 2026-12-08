// 부두 게이트웨이 공급사 일괄 정산 CLI.
//
// 권장(실행 중인 서버에 정산 제출 — 원장 단일 소유권 유지):
//   ADMIN_API_TOKEN=... node payout-suppliers.mjs --server http://127.0.0.1:4021 --dry-run
//   ADMIN_API_TOKEN=... node payout-suppliers.mjs --server http://127.0.0.1:4021 --execute --batch batch-2026-12-08
//
// 오프라인(서버 정지 후 직접 원장 파일 잠금·정산):
//   LEDGER_FILE=./ledger.json SUPPLIERS_FILE=./suppliers.json node payout-suppliers.mjs --dry-run
//   LEDGER_FILE=./ledger.json SUPPLIERS_FILE=./suppliers.json node payout-suppliers.mjs --record-tx <SIG> --supplier <ID> --batch <BATCH_ID>

import path from "node:path";
import { pathToFileURL } from "node:url";
import { resolveNetwork, resolvePayTo } from "./lib/config.mjs";
import { createRevenueLedger } from "./lib/ledger.mjs";
import { parseSignerKeyBytes, parseUsdcUnits } from "./lib/money.mjs";
import {
  broadcastAndConfirmPayout,
  buildSignedUsdcPayout,
  createPayoutRunner,
  verifyOnChainUsdcTransfer,
} from "./lib/payout.mjs";
import { createSupplierRegistry } from "./lib/suppliers.mjs";

export function parseCliArgs(argv) {
  const out = {
    dryRunFlag: false,
    execute: false,
    force: false,
    supplierId: "",
    batchId: "",
    manualTx: "",
    amountUsdc: "",
    serverUrl: "",
  };
  const takeValue = (flag, idx) => {
    const val = argv[idx + 1];
    if (val === undefined || val.trim() === "" || val.startsWith("--")) {
      throw new Error(`${flag} 옵션 뒤에 유효한 값을 지정해야 합니다.`);
    }
    return val.trim();
  };

  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === "--dry-run") out.dryRunFlag = true;
    else if (a === "--execute") out.execute = true;
    else if (a === "--force") out.force = true;
    else if (a === "--supplier") {
      out.supplierId = takeValue(a, i);
      i += 1;
    } else if (a === "--batch") {
      out.batchId = takeValue(a, i);
      i += 1;
    } else if (a === "--record-tx") {
      out.manualTx = takeValue(a, i);
      i += 1;
    } else if (a === "--amount") {
      out.amountUsdc = takeValue(a, i);
      i += 1;
    } else if (a === "--server") {
      out.serverUrl = takeValue(a, i);
      i += 1;
    } else {
      throw new Error(`알 수 없는 옵션입니다: ${a}`);
    }
  }

  if (out.execute && out.manualTx) {
    throw new Error("--execute 와 --record-tx 는 동시에 사용할 수 없습니다.");
  }
  if (out.dryRunFlag && (out.execute || out.manualTx)) {
    throw new Error("--dry-run 은 --execute 또는 --record-tx 와 동시에 사용할 수 없습니다.");
  }
  if (out.manualTx && (!out.supplierId || !out.batchId)) {
    throw new Error("--record-tx 사용 시 --supplier 와 --batch 를 모두 지정해야 합니다.");
  }
  if (out.amountUsdc) {
    const units = parseUsdcUnits(out.amountUsdc);
    if (units <= 0n) throw new Error("--amount 는 0보다 커야 합니다.");
  }
  out.dryRun = out.dryRunFlag || (!out.execute && !out.manualTx);
  return out;
}

async function runViaServer(serverUrl, args) {
  const token = (process.env.ADMIN_API_TOKEN ?? "").trim();
  if (!token) throw new Error("서버 API 정산 모드에는 ADMIN_API_TOKEN 환경변수가 필요합니다.");
  const target = `${serverUrl.replace(/\/+$/, "")}/settlements/payout`;
  const body = {
    dry_run: args.dryRun,
    ...(args.execute ? { execute: true } : {}),
    ...(args.force ? { force: true } : {}),
    ...(args.supplierId ? { supplier_id: args.supplierId } : {}),
    ...(args.batchId ? { batch_id: args.batchId } : {}),
    ...(args.manualTx ? { manual_tx: args.manualTx } : {}),
    ...(args.amountUsdc ? { amount_usdc: args.amountUsdc } : {}),
  };
  const res = await fetch(target, {
    method: "POST",
    headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  const json = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new Error(json?.error || `서버 정산 요청 실패(HTTP ${res.status})`);
  }
  return json;
}

async function main() {
  const args = parseCliArgs(process.argv.slice(2));
  const serverUrl = args.serverUrl || (process.env.GATEWAY_URL ?? "").trim();
  if (serverUrl) {
    const result = await runViaServer(serverUrl, args);
    console.log(JSON.stringify(result, null, 2));
    return;
  }

  const net = resolveNetwork(process.env.NETWORK);
  const ledgerFile = (process.env.LEDGER_FILE ?? "").trim();
  if (!ledgerFile) {
    throw new Error("LEDGER_FILE 환경변수(오프라인 모드) 또는 --server <URL>(실행 중인 서버 모드)을 지정하세요.");
  }

  const sellerFile = new URL("./.seller-devnet.json", import.meta.url);
  const payTo = resolvePayTo(net, (process.env.PAY_TO ?? "").trim(), sellerFile);
  const rpcUrl = (process.env.SOLANA_RPC_URL ?? "").trim();
  const registry = createSupplierRegistry({ payTo, suppliersFile: (process.env.SUPPLIERS_FILE ?? "").trim() });
  const ledger = createRevenueLedger({ filePath: ledgerFile, registry, networkId: net.id, gatewayPayTo: payTo });

  try {
    let prepareTransferFn = null;
    let broadcastTransferFn = null;
    if (args.execute) {
      const keyFile = (process.env.GATEWAY_SIGNER_FILE ?? "").trim();
      const targetKey = keyFile || (net.key === "devnet" ? sellerFile : "");
      if (!targetKey) throw new Error("온체인 자동 송금에는 GATEWAY_SIGNER_FILE 환경변수가 필요합니다.");
      const signerSecretBytes = parseSignerKeyBytes(targetKey);
      prepareTransferFn = ({ recipientAddress, amountUnits, networkKey }) =>
        buildSignedUsdcPayout({
          networkKey,
          rpcUrl,
          signerSecretBytes,
          expectedGatewayAddress: payTo,
          recipientAddress,
          amountUnits,
        });
      broadcastTransferFn = ({ networkKey, tx, signedWireBase64, lastValidBlockHeight, signSlot }) =>
        broadcastAndConfirmPayout({ networkKey, rpcUrl, tx, signedWireBase64, lastValidBlockHeight, signSlot });
    }

    const runPayout = createPayoutRunner({
      ledger,
      net,
      gatewayPayTo: payTo,
      rpcUrl,
      prepareTransferFn,
      broadcastTransferFn,
      verifyManualTxFn: ({ recipientAddress, amountUnits, tx, networkKey }) =>
        verifyOnChainUsdcTransfer({
          networkKey,
          rpcUrl,
          tx,
          expectedGatewayAddress: payTo,
          recipientAddress,
          amountUnits,
        }),
    });

    const result = await runPayout({
      supplierId: args.supplierId,
      batchId: args.batchId,
      amountUnits: args.amountUsdc ? parseUsdcUnits(args.amountUsdc) : null,
      dryRun: args.dryRun,
      force: args.force,
      manualTx: args.manualTx,
    });
    console.log(JSON.stringify(result, null, 2));
  } finally {
    ledger.close();
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  main().catch((e) => {
    console.error(e instanceof Error ? e.message : "정산 CLI 실행에 실패했습니다.");
    process.exit(1);
  });
}
