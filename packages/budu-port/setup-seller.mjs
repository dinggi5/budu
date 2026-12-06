// 데모 판매자 준비 (데브넷 전용, 한 번만) — 판매자 키를 만들고 그 USDC 토큰 계정(ATA)을 체인에 만든다.
//
// x402 구매자 지갑(부두)은 판매자 ATA 가 없으면 승인 창을 띄우기 전에 멈춘다. 그래서 판매자 쪽 ATA 를 미리 만든다.
// ATA 생성 수수료·렌트(~0.002 SOL)는 **공개 테스트 니모닉**(abandon ×11 about — BIP-39 표준 문구, 누구나 쓰는 데브넷 지갑)
// 의 첫 계정이 낸다. 메인넷에서는 절대 쓰지 않는다 — 이 스크립트는 데브넷 genesis 가 아니면 멈춘다.
//
// 판매자 키는 `.seller-devnet.json`(gitignore)에 남긴다 — 받은 데브넷 USDC 를 나중에 옮길 수 있게.
// 실행: `npm run setup-seller`  → 판매자 주소를 출력. 서버는 이 파일에서 payTo 를 읽는다.

import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { fileURLToPath } from "node:url";
import { hmac } from "@noble/hashes/hmac";
import { sha512 } from "@noble/hashes/sha512";
import { pbkdf2 } from "@noble/hashes/pbkdf2";
import {
  appendTransactionMessageInstructions,
  createKeyPairSignerFromPrivateKeyBytes,
  createSolanaRpc,
  createTransactionMessage,
  getAddressDecoder,
  getBase64EncodedWireTransaction,
  pipe,
  setTransactionMessageFeePayerSigner,
  setTransactionMessageLifetimeUsingBlockhash,
  signTransactionMessageWithSigners,
} from "@solana/kit";
import {
  findAssociatedTokenPda,
  getCreateAssociatedTokenIdempotentInstruction,
  TOKEN_PROGRAM_ADDRESS,
} from "@solana-program/token";

const RPC = "https://api.devnet.solana.com";
const DEVNET_GENESIS = "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG";
const USDC_DEVNET = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";
const TEST_MNEMONIC =
  "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const TEST_ADDRESS = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk"; // 팬텀 첫 계정 (부두 keys.rs 테스트와 같은 값)
const SELLER_PATH = fileURLToPath(new URL("./.seller-devnet.json", import.meta.url));
const RPC_TIMEOUT_MS = 10_000;
const CONFIRM_DEADLINE_MS = 45_000;

const addressDecoder = getAddressDecoder();

// BIP-39 시드 → SLIP-0010 ed25519 m/44'/501'/0'/0' (부두 keys.rs 와 같은 경로).
function testKeyBytes() {
  const seed = pbkdf2(sha512, TEST_MNEMONIC.normalize("NFKD"), "mnemonic", { c: 2048, dkLen: 64 });
  let I = hmac(sha512, new TextEncoder().encode("ed25519 seed"), seed);
  let k = I.slice(0, 32);
  let c = I.slice(32);
  for (const i of [44, 501, 0, 0]) {
    const data = new Uint8Array(37);
    data.set(k, 1);
    new DataView(data.buffer).setUint32(33, (i | 0x80000000) >>> 0);
    I = hmac(sha512, c, data);
    k = I.slice(0, 32);
    c = I.slice(32);
  }
  return k;
}

/** 기존 `.seller-devnet.json` 을 한 번만 열어 파일 종류·스키마·32바이트 시크릿 배열을 검증한다. */
function readExistingSeller(filePath) {
  const stat = fs.lstatSync(filePath);
  if (!stat.isFile()) {
    throw new Error(`${filePath} 이 일반 파일이 아니다(심볼릭 링크 금지).`);
  }
  const parsed = JSON.parse(fs.readFileSync(filePath, "utf8"));
  if (!parsed || typeof parsed !== "object" || parsed.cluster !== "devnet") {
    throw new Error(`${filePath} 의 cluster 가 devnet 이 아니다.`);
  }
  if (
    !Array.isArray(parsed.secret) ||
    parsed.secret.length !== 32 ||
    !parsed.secret.every((b) => Number.isInteger(b) && b >= 0 && b <= 255)
  ) {
    throw new Error(`${filePath} 의 secret 은 0~255 정수 32바이트 배열이어야 한다.`);
  }
  if (typeof parsed.address !== "string" || !parsed.address.trim()) {
    throw new Error(`${filePath} 의 address 가 비어 있다.`);
  }
  return { address: parsed.address.trim(), secret: Uint8Array.from(parsed.secret) };
}

/** 임시 파일에 `0600` 으로 써서 fsync 한 뒤 `linkSync` 로 기존 파일을 덮지 않고 원자적으로 게시한다. */
function writeNewSellerAtomic(filePath, payload) {
  const dir = path.dirname(filePath);
  const tmp = path.join(dir, `.seller-devnet.tmp.${process.pid}.${crypto.randomBytes(6).toString("hex")}`);
  let fd = null;
  try {
    fd = fs.openSync(tmp, "wx", 0o600);
    fs.writeFileSync(fd, JSON.stringify(payload, null, 2), "utf8");
    fs.fsyncSync(fd);
    fs.closeSync(fd);
    fd = null;
    fs.linkSync(tmp, filePath);
  } finally {
    if (fd !== null) {
      try {
        fs.closeSync(fd);
      } catch {
        /* 닫기 실패 무시 */
      }
    }
    try {
      fs.unlinkSync(tmp);
    } catch {
      /* 임시 파일 정리 실패 무시 */
    }
  }
}

/** SPL Token 계정(165바이트)의 프로그램·민트·소유자·초기화 상태를 검증한다. */
function isValidUsdcAta(accountInfo, expectedOwner) {
  if (!accountInfo) return false;
  if (accountInfo.owner !== TOKEN_PROGRAM_ADDRESS) return false;
  const rawData = Array.isArray(accountInfo.data) ? accountInfo.data[0] : null;
  if (typeof rawData !== "string") return false;
  const bytes = Buffer.from(rawData, "base64");
  if (bytes.length < 165) return false;
  const mint = addressDecoder.decode(bytes.subarray(0, 32));
  const owner = addressDecoder.decode(bytes.subarray(32, 64));
  const state = bytes[108]; // 0 = Uninitialized, 1 = Initialized, 2 = Frozen
  return mint === USDC_DEVNET && owner === expectedOwner && state === 1;
}

function sendRpc(plan) {
  return plan.send({ abortSignal: AbortSignal.timeout(RPC_TIMEOUT_MS) });
}

const rpc = createSolanaRpc(RPC);
if ((await sendRpc(rpc.getGenesisHash())) !== DEVNET_GENESIS) throw new Error("데브넷이 아니다 — 멈춤");

const funder = await createKeyPairSignerFromPrivateKeyBytes(testKeyBytes());
if (funder.address !== TEST_ADDRESS) throw new Error(`테스트 키 파생이 다르다: ${funder.address}`);

let sellerSecret;
let existingAddress = null;
const fresh = !fs.existsSync(SELLER_PATH);
if (fresh) {
  sellerSecret = crypto.getRandomValues(new Uint8Array(32));
} else {
  const existing = readExistingSeller(SELLER_PATH);
  sellerSecret = existing.secret;
  existingAddress = existing.address;
}
const seller = await createKeyPairSignerFromPrivateKeyBytes(sellerSecret);
if (!fresh && existingAddress !== seller.address) {
  throw new Error(`${SELLER_PATH} 의 address 가 secret 과 맞지 않는다 — 서버는 address 로 받는다. 파일을 확인하라`);
}
if (fresh) {
  writeNewSellerAtomic(SELLER_PATH, {
    cluster: "devnet",
    address: seller.address,
    secret: Array.from(sellerSecret),
  });
}

const [ata] = await findAssociatedTokenPda({ owner: seller.address, mint: USDC_DEVNET, tokenProgram: TOKEN_PROGRAM_ADDRESS });
const existingAta = await sendRpc(rpc.getAccountInfo(ata, { encoding: "base64" }));
if (existingAta.value) {
  if (!isValidUsdcAta(existingAta.value, seller.address)) {
    throw new Error(`기존 ATA(${ata}) 가 유효한 초기화된 데브넷 USDC 토큰 계정이 아니다`);
  }
  console.log(JSON.stringify({ seller: seller.address, ata, created: false }));
  process.exit(0);
}

const { value: latest } = await sendRpc(rpc.getLatestBlockhash());
const ix = getCreateAssociatedTokenIdempotentInstruction({
  payer: funder,
  ata,
  owner: seller.address,
  mint: USDC_DEVNET,
});
const msg = pipe(
  createTransactionMessage({ version: 0 }),
  (m) => setTransactionMessageFeePayerSigner(funder, m),
  (m) => setTransactionMessageLifetimeUsingBlockhash(latest, m),
  (m) => appendTransactionMessageInstructions([ix], m),
);
const signed = await signTransactionMessageWithSigners(msg);
const sig = await sendRpc(
  rpc.sendTransaction(getBase64EncodedWireTransaction(signed), { encoding: "base64", preflightCommitment: "confirmed" }),
);

const deadline = Date.now() + CONFIRM_DEADLINE_MS;
let confirmed = false;
while (Date.now() < deadline) {
  const { value } = await sendRpc(rpc.getSignatureStatuses([sig]));
  const st = value[0];
  if (st?.err) throw new Error(`ATA 생성 실패(${sig}): ${JSON.stringify(st.err)}`);
  if (st?.confirmationStatus === "confirmed" || st?.confirmationStatus === "finalized") {
    confirmed = true;
    break;
  }
  await new Promise((r) => setTimeout(r, 1000));
}

if (!confirmed) {
  throw new Error(`ATA 생성 트랜잭션 확정을 시간 내에 확인하지 못함(confirmed=false, tx=${sig})`);
}

const verifyAta = await sendRpc(rpc.getAccountInfo(ata, { encoding: "base64" }));
if (!isValidUsdcAta(verifyAta.value, seller.address)) {
  throw new Error(`ATA(${ata}) 생성 후 온체인 토큰 계정 검증 실패(tx=${sig})`);
}

console.log(JSON.stringify({ seller: seller.address, ata, created: true, tx: sig }));
