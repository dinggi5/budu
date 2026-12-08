// 비즈니스 데이터 암호화 첨부 검증·복호화(브라우저·Node 공용, 외부 의존성 없음).
// Rust `packages/budu-shared/src/biz_memo.rs` 와 바이트 단위 동일한 RFC 7748 X25519(네이티브 WebCrypto) + HKDF-SHA256 + AES-256-GCM.

const enc = new TextEncoder();
const dec = new TextDecoder("utf-8", { fatal: true });
const subtle = globalThis.crypto.subtle;

export const PUB_PREFIX = "budu-x25519-pub:";
export const SEC_PREFIX = "budu-x25519-sec:";

const HEX32 = /^[0-9a-f]{32}$/;
const HEX64 = /^[0-9a-f]{64}$/;
const B64URL = /^[A-Za-z0-9_-]+$/;
const MIN_CIPHER_BYTES = 32 + 12 + 16 + 1; // epk(32) + iv(12) + GCM tag(16) + 평문 >= 1B
const MAX_CIPHER_BYTES = 32 + 12 + 16 + 2048;

// RFC 8410 X25519 PKCS#8 개인키 16바이트 고정 헤더 + 32바이트 원시 스칼라.
const PKCS8_X25519_HEAD = Uint8Array.from([
  0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x04, 0x22, 0x04, 0x20,
]);
const BASEPOINT = Uint8Array.from({ length: 32 }, (_, i) => (i === 0 ? 9 : 0));

function bytesToB64url(bytes) {
  let bin = "";
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function b64urlToBytes(s) {
  if (typeof s !== "string" || !s || s.length % 4 === 1 || !B64URL.test(s)) return null;
  try {
    const pad = "=".repeat((4 - (s.length % 4)) % 4);
    const bin = atob(s.replace(/-/g, "+").replace(/_/g, "/") + pad);
    const out = Uint8Array.from(bin, (c) => c.charCodeAt(0));
    return bytesToB64url(out) === s ? out : null; // 비정규 패딩 비트 거절
  } catch {
    return null;
  }
}

export function isValidCipherEnvelope(s) {
  const b = b64urlToBytes(s);
  return b !== null && b.length >= MIN_CIPHER_BYTES && b.length <= MAX_CIPHER_BYTES;
}

const isZero32 = (b) => b.every((x) => x === 0);

export function parseSecretKey(s) {
  const t = String(s ?? "").trim();
  if (!t || t.startsWith(PUB_PREFIX)) return null;
  const body = t.startsWith(SEC_PREFIX) ? t.slice(SEC_PREFIX.length) : t;
  const b = b64urlToBytes(body);
  return b && b.length === 32 && !isZero32(b) ? b : null;
}

export function parsePublicKey(s) {
  const t = String(s ?? "").trim();
  if (!t || t.startsWith(SEC_PREFIX)) return null;
  const body = t.startsWith(PUB_PREFIX) ? t.slice(PUB_PREFIX.length) : t;
  const b = b64urlToBytes(body);
  return b && b.length === 32 && !isZero32(b) ? b : null;
}

const hex = (b) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");

async function sha256Hex(text) {
  const d = new Uint8Array(await subtle.digest("SHA-256", enc.encode(text)));
  return hex(d);
}

export const bizHash = (nonce, plaintext) => sha256Hex(`budu.biz.v1:${nonce}:${plaintext}`);
export const cipherHash = (encB64) => sha256Hex(`budu.biz.x25519.ct.v1:${encB64}`);

let x25519Support = null;
export function x25519Supported() {
  x25519Support ??= subtle
    .importKey("raw", BASEPOINT, { name: "X25519" }, false, [])
    .then(() => true, () => false);
  return x25519Support;
}

/// 네이티브 WebCrypto X25519 스칼라 곱셈(상수 시간 구현 — JS 비밀키 분기 없음).
export async function x25519(skBytes, uBytes) {
  if (!(await x25519Supported())) throw new Error("unsupported-browser");
  const pkcs8 = new Uint8Array(48);
  pkcs8.set(PKCS8_X25519_HEAD, 0);
  pkcs8.set(skBytes, 16);
  try {
    const skKey = await subtle.importKey("pkcs8", pkcs8, { name: "X25519" }, false, ["deriveBits"]);
    const pubKey = await subtle.importKey("raw", uBytes, { name: "X25519" }, false, []);
    return new Uint8Array(await subtle.deriveBits({ name: "X25519", public: pubKey }, skKey, 256));
  } finally {
    pkcs8.fill(0);
  }
}

export const x25519PublicKey = (skBytes) => x25519(skBytes, BASEPOINT);

/// `budu:<m32|->:<n32>[:(h|x|xh):<val>]` 파싱 — Rust `biz_memo::parse_budu_memo` 와 동일.
export function parseBuduMemo(memo) {
  if (typeof memo !== "string" || !memo.startsWith("budu:")) return null;
  const parts = memo.slice(5).split(":");
  if (parts.length !== 2 && parts.length !== 4) return null;
  const [mRaw, nonce, kind, val] = parts;
  if (!HEX32.test(nonce)) return null;
  const hash = mRaw === "-" ? null : HEX32.test(mRaw) ? mRaw : undefined;
  if (hash === undefined) return null;
  if (parts.length === 2) return hash ? { hash, nonce, biz: null } : null;
  if (kind === "h" && HEX64.test(val)) return { hash, nonce, biz: { mode: "h", hash: val } };
  if (kind === "x" && B64URL.test(val)) return { hash, nonce, biz: { mode: "x", cipher: val } };
  if (kind === "xh" && HEX64.test(val)) return { hash, nonce, biz: { mode: "xh", hash: val } };
  return null;
}

/// X25519(네이티브 WebCrypto) + HKDF-SHA256 + AES-256-GCM 복호화(브라우저 로컬 전용).
/// 호출이 끝나면 입력·중간 비밀 버퍼(`pkcs8`·`ss`·`recipientPk`)를 즉시 0으로 지운다.
export async function openX25519(skBytes, mandateTag, nonce, encB64) {
  if (!(skBytes instanceof Uint8Array) || skBytes.length !== 32 || isZero32(skBytes)) {
    throw new Error("bad-key");
  }
  const blob = b64urlToBytes(encB64);
  if (!blob || blob.length < MIN_CIPHER_BYTES || blob.length > MAX_CIPHER_BYTES) {
    throw new Error("bad-cipher");
  }
  if (!(await x25519Supported())) throw new Error("unsupported-browser");

  const epk = blob.slice(0, 32);
  const iv = blob.slice(32, 44);
  const ct = blob.slice(44);
  const pkcs8 = new Uint8Array(48);
  pkcs8.set(PKCS8_X25519_HEAD, 0);
  pkcs8.set(skBytes, 16);
  let recipientPk = null;
  let ss = null;
  try {
    const skKey = await subtle.importKey("pkcs8", pkcs8, { name: "X25519" }, false, ["deriveBits"]);
    const baseKey = await subtle.importKey("raw", BASEPOINT, { name: "X25519" }, false, []);
    const epkKey = await subtle.importKey("raw", epk, { name: "X25519" }, false, []);
    recipientPk = new Uint8Array(await subtle.deriveBits({ name: "X25519", public: baseKey }, skKey, 256));
    ss = new Uint8Array(await subtle.deriveBits({ name: "X25519", public: epkKey }, skKey, 256));
    if (isZero32(ss)) throw new Error("low-order");

    const salt = new Uint8Array(64);
    salt.set(epk, 0);
    salt.set(recipientPk, 32);
    const hkdfKey = await subtle.importKey("raw", ss, { name: "HKDF" }, false, ["deriveKey"]);
    const aesKey = await subtle.deriveKey(
      { name: "HKDF", hash: "SHA-256", salt, info: enc.encode(`budu.biz.x25519.v1:${nonce}`) },
      hkdfKey,
      { name: "AES-GCM", length: 256 },
      false,
      ["decrypt"],
    );
    const aad = enc.encode(`budu.biz.x25519.v1:${nonce}:${mandateTag}`);
    const plainBuf = await subtle.decrypt({ name: "AES-GCM", iv, additionalData: aad }, aesKey, ct);
    return dec.decode(new Uint8Array(plainBuf));
  } finally {
    pkcs8.fill(0);
    recipientPk?.fill(0);
    ss?.fill(0);
  }
}

/// Row 9 — 비즈니스 데이터 보호(SHA-256 해시 · X25519 암호문 온체인·번들 대조).
export async function judgeBizRow({ tx, bundle }) {
  const hasB = bundle != null && Object.prototype.hasOwnProperty.call(bundle, "b") && bundle.b !== undefined;
  const rawB = hasB ? bundle.b : "";
  if (rawB !== "" && (typeof rawB !== "string" || !isValidCipherEnvelope(rawB))) {
    return { key: "biz", state: "fail", why: "format" };
  }
  const bCipher = rawB;
  const parsed = parseBuduMemo(tx.memo);
  if (typeof tx.memo === "string" && tx.memo.startsWith("budu:") && !parsed) {
    // 예약된 `budu:` 접두인데 형식이 깨진 메모는 조용히 skip 하지 않고 실패로 잡는다.
    return { key: "biz", state: "fail", why: "format" };
  }
  if (!parsed?.biz) {
    if (!bCipher) return { key: "biz", state: "skip" };
    // 메모 없음 또는 `budu:` 지갑 메모인데 온체인 해시(:xh:) 없이 번들 암호문만 붙었으면 불일치다.
    // (판매자가 지정한 32자 hex 인보이스 ID 는 지갑 난수와 구분 불가하므로 아래 warn 으로 정직하게 안내한다.)
    if (tx.memo === null || tx.memo.startsWith("budu:") || !tx.paySig) {
      return { key: "biz", state: "fail", why: "unexpected-bundle" };
    }
    return {
      key: "biz",
      state: "warn",
      why: "bundle",
      mode: "bundle",
      cipher: bCipher,
      mandateTag: "-",
      nonce: tx.paySig,
    };
  }
  const mandateTag = parsed.hash ?? "-";
  if (parsed.biz.mode === "h") {
    if (bCipher) return { key: "biz", state: "fail", why: "unexpected-bundle" };
    return {
      key: "biz",
      state: "ok",
      why: "hash",
      mode: "h",
      hash: parsed.biz.hash,
      mandateTag,
      nonce: parsed.nonce,
    };
  }
  if (parsed.biz.mode === "x") {
    if (bCipher) return { key: "biz", state: "fail", why: "unexpected-bundle" };
    if (!isValidCipherEnvelope(parsed.biz.cipher)) {
      return { key: "biz", state: "fail", why: "format", mode: "x" };
    }
    return {
      key: "biz",
      state: "ok",
      why: "x25519",
      mode: "x",
      cipher: parsed.biz.cipher,
      mandateTag,
      nonce: parsed.nonce,
    };
  }
  // mode === "xh": 온체인 암호문 해시 + 검증 링크 번들 암호문 대조(봉투 형식은 위에서 이미 검증됨)
  if (!bCipher) {
    return { key: "biz", state: "warn", why: "no-bundle", mode: "xh", hash: parsed.biz.hash, mandateTag, nonce: parsed.nonce };
  }
  const got = await cipherHash(bCipher);
  if (got !== parsed.biz.hash) {
    return { key: "biz", state: "fail", why: "cipher-hash", mode: "xh", hash: parsed.biz.hash };
  }
  return {
    key: "biz",
    state: "ok",
    why: "x25519-hash",
    mode: "xh",
    hash: parsed.biz.hash,
    cipher: bCipher,
    mandateTag,
    nonce: parsed.nonce,
  };
}
