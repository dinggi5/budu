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

const conf = JSON.parse(fs.readFileSync(confPath, "utf8"));
const pubB64 = conf?.plugins?.updater?.pubkey;
if (typeof pubB64 !== "string" || !pubB64.trim()) {
  throw new Error(`Missing plugins.updater.pubkey in ${confPath}`);
}

const pubLines = Buffer.from(pubB64.trim(), "base64").toString("utf8").trim().split(/\r?\n/);
if (pubLines.length < 2) throw new Error("Malformed minisign public key box");
const pubRaw = Buffer.from(pubLines[1].trim(), "base64");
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

const rawSigB64 = fs.readFileSync(sigPath, "utf8").trim();
// Rust tauri-plugin-updater 의 엄격한 표준 Base64 디코더와 동일하게 내부 공백·줄바꿈·비표준 문자를 거부한다.
if (!rawSigB64 || rawSigB64.length % 4 !== 0 || !/^[A-Za-z0-9+/]+={0,2}$/.test(rawSigB64)) {
  throw new Error("Signature file is not strict single-line standard Base64");
}
const sigText = Buffer.from(rawSigB64, "base64").toString("utf8").trim();
const sigLines = sigText.split(/\r?\n/);
if (sigLines.length < 4 || !sigLines[2].startsWith("trusted comment: ")) {
  throw new Error("Malformed minisign signature box");
}
const sigRaw = Buffer.from(sigLines[1].trim(), "base64");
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
const globalSig = Buffer.from(sigLines[3].trim(), "base64");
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
