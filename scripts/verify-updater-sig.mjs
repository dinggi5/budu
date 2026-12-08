#!/usr/bin/env node
// Tauri 업데이터 Ed25519 minisign 서명 검증기 — 외부 의존성 없이 Node 22 표준 crypto 만 사용한다.
// 사용법: node scripts/verify-updater-sig.mjs <artifact-path> <sig-path> <expected-version> [tauri-conf-path]
// 검증 항목:
// 1) tauri.conf.json 의 plugins.updater.pubkey 파싱 및 keynum 일치
// 2) 아티팩트 본문에 대한 Ed25519(prehashed Blake2b-512 또는 raw) 서명 검증
// 3) trusted comment(global signature) 검증
// 4) trusted comment 내 `version:<expected-version>` 일치(requireSignedVersion 호환)

import crypto from "node:crypto";
import fs from "node:fs";

const [artifactPath, sigPath, expectedVersion, confPath = "src-tauri/tauri.conf.json"] = process.argv.slice(2);
if (!artifactPath || !sigPath || !expectedVersion) {
  console.error("Usage: verify-updater-sig.mjs <artifact> <sig> <expected-version> [tauri.conf.json]");
  process.exit(1);
}

function decodeStrictBase64(raw, label) {
  const s = String(raw ?? "");
  if (!s || s.length % 4 !== 0 || !/^[A-Za-z0-9+/]+={0,2}$/.test(s)) {
    throw new Error(`${label} is not strict single-line standard Base64`);
  }
  const buf = Buffer.from(s, "base64");
  if (buf.toString("base64") !== s) {
    throw new Error(`${label} is not canonical padded Base64`);
  }
  return buf;
}

const conf = JSON.parse(fs.readFileSync(confPath, "utf8"));
const pubB64 = conf?.plugins?.updater?.pubkey;
if (typeof pubB64 !== "string" || !pubB64) {
  throw new Error(`Missing plugins.updater.pubkey in ${confPath}`);
}

const pubText = decodeStrictBase64(pubB64, "Updater pubkey").toString("utf8").replace(/\r?\n$/, "");
const pubLines = pubText.split(/\r?\n/);
if (pubLines.length !== 2) throw new Error("Malformed minisign public key box");
const pubRaw = decodeStrictBase64(pubLines[1], "Minisign public key line");
if (pubRaw.length !== 42 || pubRaw.subarray(0, 2).toString("ascii") !== "Ed") {
  throw new Error("Unsupported minisign public key format");
}
const pubKeyId = pubRaw.subarray(2, 10);
const pubKeyBytes = pubRaw.subarray(10, 42);
const ed25519SpkiPrefix = Buffer.from("302a300506032b6570032100", "hex");
const publicKey = crypto.createPublicKey({
  key: Buffer.concat([ed25519SpkiPrefix, pubKeyBytes]),
  format: "der",
  type: "spki",
});

// release.sh 가 latest.json 에 넣는 바깥 문자열 정규화(.trim)와 동일하게 맞추되, 내부 줄은 원문 그대로 엄격히 검사한다.
const rawSigB64 = fs.readFileSync(sigPath, "utf8").trim();
const sigText = decodeStrictBase64(rawSigB64, "Signature file").toString("utf8").replace(/\r?\n$/, "");
const sigLines = sigText.split(/\r?\n/);
if (sigLines.length !== 4 || !sigLines[2].startsWith("trusted comment: ")) {
  throw new Error("Malformed minisign signature box");
}
const sigRaw = decodeStrictBase64(sigLines[1], "Minisign signature line");
if (sigRaw.length !== 74) throw new Error("Invalid minisign signature payload length");
const alg = sigRaw.subarray(0, 2).toString("ascii");
const sigKeyId = sigRaw.subarray(2, 10);
const fileSig = sigRaw.subarray(10, 74);

if (!pubKeyId.equals(sigKeyId)) {
  throw new Error(`Updater key ID mismatch: pub=${pubKeyId.toString("hex")} sig=${sigKeyId.toString("hex")}`);
}

const artifactBytes = fs.readFileSync(artifactPath);
let signedPayload;
if (alg === "ED") {
  signedPayload = crypto.createHash("blake2b512").update(artifactBytes).digest();
} else if (alg === "Ed") {
  signedPayload = artifactBytes;
} else {
  throw new Error(`Unsupported minisign signature algorithm: ${alg}`);
}
if (!crypto.verify(null, signedPayload, publicKey, fileSig)) {
  throw new Error("Artifact Ed25519 signature verification failed");
}

const trustedComment = sigLines[2].slice("trusted comment: ".length);
const globalSig = decodeStrictBase64(sigLines[3], "Minisign global signature line");
if (globalSig.length !== 64) throw new Error("Invalid global signature length");
const globalPayload = Buffer.concat([fileSig, Buffer.from(trustedComment, "utf8")]);
if (!crypto.verify(null, globalPayload, publicKey, globalSig)) {
  throw new Error("Trusted comment global signature verification failed");
}

const tokens = trustedComment.split("\t");
const versionToken = tokens.find((t) => t.startsWith("version:"));
if (versionToken !== `version:${expectedVersion}`) {
  throw new Error(`Signed version mismatch: expected version:${expectedVersion}, got ${versionToken ?? "(missing)"}`);
}

console.log(`Verified updater signature (${artifactPath}, version:${expectedVersion}, key:${pubKeyId.toString("hex")})`);
