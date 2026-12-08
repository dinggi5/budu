// 부두 게이트웨이 공급사 일괄 정산 CLI.
//
// 사용 예:
//   LEDGER_FILE=./ledger.json SUPPLIERS_FILE=./suppliers.json node payout-suppliers.mjs --dry-run
//   LEDGER_FILE=./ledger.json SUPPLIERS_FILE=./suppliers.json node payout-suppliers.mjs --record-tx <SIG> --supplier <ID> --batch <BATCH_ID>
//   NETWORK=devnet LEDGER_FILE=./ledger.json SUPPLIERS_FILE=./suppliers.json node payout-suppliers.mjs --execute

import fs from "node:fs";
import { resolveNetwork, resolvePayTo } from "./lib/config.mjs";
import { createRevenueLedger } from "./lib/ledger.mjs";
import { parseUsdcUnits } from "./lib/money.mjs";
import { createPayoutRunner, executeUsdcPayout } from "./lib/payout.mjs";
import { createSupplierRegistry } from "./lib/suppliers.mjs";

function parseArgs(argv) {
  const out = { dryRun: true, execute: false, force: false, supplierId: "", batchId: "", manualTx: "", amountUsdc: "" };
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === "--dry-run") out.dryRun = true;
    else if (a === "--execute") {
      out.execute = true;
      out.dryRun = false;
    } else if (a === "--force") out.force = true;
    else if (a === "--supplier") out.supplierId = String(argv[++i] ?? "").trim();
    else if (a === "--batch") out.batchId = String(argv[++i] ?? "").trim();
    else if (a === "--record-tx") {
      out.manualTx = String(argv[++i] ?? "").trim();
      out.dryRun = false;
    } else if (a === "--amount") out.amountUsdc = String(argv[++i] ?? "").trim();
    else throw new Error(`알 수 없는 옵션입니다: ${a}`);
  }
  return out;
}

function loadGatewaySecret(net) {
  const keyFile = (process.env.GATEWAY_SIGNER_FILE ?? "").trim();
  const target = keyFile || (net.key === "devnet" ? new URL("./.seller-devnet.json", import.meta.url) : "");
  if (!target) throw new Error("온체인 자동 송금에는 GATEWAY_SIGNER_FILE 환경변수가 필요합니다.");
  const st = fs.lstatSync(target);
  if (!st.isFile()) throw new Error("GATEWAY_SIGNER_FILE 은 일반 파일이어야 합니다(심볼릭 링크 금지).");
  const parsed = JSON.parse(fs.readFileSync(target, "utf8"));
  const secretArr = Array.isArray(parsed) ? parsed : Array.isArray(parsed?.secret) ? parsed.secret : null;
  if (!secretArr || (secretArr.length !== 32 && secretArr.length !== 64)) {
    throw new Error("게이트웨이 서명자 파일에 32바이트(또는 64바이트) 키 배열이 필요합니다.");
  }
  return Uint8Array.from(secretArr.slice(0, 32));
}

const args = parseArgs(process.argv.slice(2));
const net = resolveNetwork(process.env.NETWORK);
const ledgerFile = (process.env.LEDGER_FILE ?? "").trim();
if (!ledgerFile) throw new Error("LEDGER_FILE 환경변수를 지정하세요.");

const sellerFile = new URL("./.seller-devnet.json", import.meta.url);
const payTo = resolvePayTo(net, (process.env.PAY_TO ?? "").trim(), sellerFile);
const registry = createSupplierRegistry({ payTo, suppliersFile: (process.env.SUPPLIERS_FILE ?? "").trim() });
const ledger = createRevenueLedger({ filePath: ledgerFile, registry, networkId: net.id, gatewayPayTo: payTo });

const transferFn = args.execute
  ? async ({ recipientAddress, amountUnits, networkKey }) =>
      executeUsdcPayout({
        networkKey,
        rpcUrl: (process.env.SOLANA_RPC_URL ?? "").trim(),
        signerSecretBytes: loadGatewaySecret(net),
        recipientAddress,
        amountUnits,
      })
  : null;

const runPayout = createPayoutRunner({ ledger, net, gatewayPayTo: payTo, transferFn });
const result = await runPayout({
  supplierId: args.supplierId,
  batchId: args.batchId,
  amountUnits: args.amountUsdc ? parseUsdcUnits(args.amountUsdc) : null,
  dryRun: args.dryRun,
  force: args.force,
  manualTx: args.manualTx,
});
console.log(JSON.stringify(result, null, 2));
