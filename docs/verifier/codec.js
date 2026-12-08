// 부두 결제 검증 — 인코딩 · 솔라나 오프체인 메시지 v0 · Ed25519 서명 · 문서 파싱 (브라우저·Node 공용).
// 서명 형식·메모 규칙은 Rust `packages/budu-shared/src/agent_shared.rs` 가 정본이며,
// `docs/test/vector.json` 으로 두 구현이 같은 결론을 내는지 교차 고정한다.

import { sourceEvidenceShaped } from "./source.js";

export const AGENTS = ["antigravity", "claude-code", "codex"];

const enc = new TextEncoder();
const subtle = globalThis.crypto.subtle;

// ── base58 · hex · base64url ──────────────────────────────────────────────────────────────────

const B58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

export function b58decode(s) {
  if (typeof s !== "string" || s.length === 0 || s.length > 128) return null;
  let n = 0n;
  for (const c of s) {
    const i = B58.indexOf(c);
    if (i < 0) return null;
    n = n * 58n + BigInt(i);
  }
  const out = [];
  while (n > 0n) {
    out.push(Number(n & 0xffn));
    n >>= 8n;
  }
  for (const c of s) {
    if (c !== "1") break;
    out.push(0);
  }
  return Uint8Array.from(out.reverse());
}

export function b58len(s, len) {
  const b = b58decode(s);
  return b !== null && b.length === len;
}

export const hex = (b) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");

export function b64urlEncode(text) {
  let bin = "";
  for (const b of enc.encode(text)) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export function b64urlDecode(s) {
  if (!/^[A-Za-z0-9_-]*$/.test(s)) return null;
  try {
    const bin = atob(s.replace(/-/g, "+").replace(/_/g, "/"));
    return new TextDecoder("utf-8", { fatal: true }).decode(Uint8Array.from(bin, (c) => c.charCodeAt(0)));
  } catch {
    return null;
  }
}

// ── 솔라나 오프체인 메시지 v0 · 서명 ────────────────────────────────────────────────────────────

/// Rust `offchain_message` 와 같은 바이트. 빈 본문·UTF-8 아님·너무 긴 본문은 null.
export function offchainMessage(body) {
  const LEDGER_MAX = 1212;
  const MAX = 65515;
  if (body.length === 0 || body.length > MAX) return null;
  let format;
  if (body.length <= LEDGER_MAX && body.every((b) => b >= 0x20 && b <= 0x7e)) {
    format = 0;
  } else {
    try {
      new TextDecoder("utf-8", { fatal: true }).decode(body);
    } catch {
      return null;
    }
    format = body.length <= LEDGER_MAX ? 1 : 2;
  }
  const head = enc.encode("solana offchain"); // 앞의 0xff 는 따로 — UTF-8 로 넣으면 2바이트가 된다
  const out = new Uint8Array(1 + head.length + 4 + body.length);
  out[0] = 0xff;
  out.set(head, 1);
  let i = 1 + head.length;
  out[i++] = 0; // 버전
  out[i++] = format;
  out[i++] = body.length & 0xff;
  out[i++] = body.length >> 8;
  out.set(body, i);
  return out;
}

/// 이 브라우저가 Ed25519 를 검증할 수 있나(Chrome 137 미만 등은 못 한다). 못 하면 서명 줄은 «실패» 가 아니라 «확인 못 함».
let edSupport = null;
export function ed25519Supported() {
  edSupport ??= subtle
    // 기저점 인코딩(0x58 66…66) — 모두 0 인 키는 작은 위수의 점이라 거부하는 구현이 있을 수 있다.
    .importKey("raw", Uint8Array.from({ length: 32 }, (_, i) => (i === 0 ? 0x58 : 0x66)), { name: "Ed25519" }, false, ["verify"])
    .then(() => true, () => false);
  return edSupport;
}

export async function verifyRaw(pubkey, msg, sig) {
  const pk = b58decode(pubkey);
  const s = b58decode(sig);
  if (!pk || pk.length !== 32 || !s || s.length !== 64) return false;
  try {
    const key = await subtle.importKey("raw", pk, { name: "Ed25519" }, false, ["verify"]);
    return await subtle.verify({ name: "Ed25519" }, key, s, msg);
  } catch {
    return false;
  }
}

/// 서명한 문서 한 장 `{message, signer, sig}` — 받은 글자 그대로 감싸 검증한다(정규화 없음).
export async function verifyNote(n) {
  if (!n || typeof n.message !== "string" || typeof n.signer !== "string" || typeof n.sig !== "string") return false;
  const m = offchainMessage(enc.encode(n.message));
  return m !== null && (await verifyRaw(n.signer, m, n.sig));
}

export function parseJson(s) {
  try {
    const v = JSON.parse(s);
    return v && typeof v === "object" && !Array.isArray(v) ? v : null;
  } catch {
    return null;
  }
}

// Rust 구조체(serde)가 받는 모양과 같게 — 칸이 빠지거나 타입이 다르면 Rust 처럼 문서 전체를 거부한다.
const isStr = (v) => typeof v === "string";
const isU64 = (v) => Number.isSafeInteger(v) && v >= 0;
const isDec = (v) => isStr(v) && /^\d+$/.test(v); // 금액 칸(Rust 는 String 이지만 쓰는 곳에서 숫자로 읽는다)
const shaped = (o, spec) => Object.entries(spec).every(([k, ok]) => ok(o[k]));

const MANDATE_SPEC = {
  v: isU64, kind: isStr, id: isStr, chain_id: isU64, from: isStr, signer_role: isStr, agent: isStr, agent_key: isStr,
  budget: isDec, daily: isDec, sellers: (v) => Array.isArray(v) && v.every(isStr),
  expires_at: isU64, issued_at: isU64, prev: isStr, revoked: (v) => typeof v === "boolean",
};
const RECEIPT_SPEC = {
  v: isU64, kind: isStr, chain_id: isU64, payment_sig: isStr, settle_tx: isStr, pay_to: isStr, amount: isDec,
  method: isStr, url: isStr, received_at: isU64, sha256: isStr, bytes: isU64, content_type: isStr,
  job: isStr, mandate: isStr, agent: isStr, source_evidence: sourceEvidenceShaped,
};

/// 서명과 별개로 칸 모양만 — 테스트가 직접 부른다.
export const mandateShaped = (o) => shaped(o, MANDATE_SPEC);
export const receiptShaped = (o) => shaped(o, RECEIPT_SPEC);

/// Rust `parse_mandate` 와 같은 조건 — 서명 · 형식 · 서명자 = from · 아는 에이전트.
export async function parseMandate(n) {
  if (!(await verifyNote(n))) return null;
  const m = parseJson(n.message);
  if (!m || !shaped(m, MANDATE_SPEC)) return null;
  if (m.v !== 1 || m.kind !== "budu.mandate" || m.from !== n.signer || !AGENTS.includes(m.agent)) return null;
  return m;
}

export async function parseReceipt(n) {
  if (!(await verifyNote(n))) return null;
  const r = parseJson(n.message);
  return r && shaped(r, RECEIPT_SPEC) && r.v === 1 && r.kind === "budu.receipt" ? r : null;
}

/// 위임장 원문 SHA-256 앞 16바이트 hex(32자) — Rust `mandate_hash`.
export async function mandateHash(message) {
  const d = new Uint8Array(await subtle.digest("SHA-256", enc.encode(message)));
  return hex(d.slice(0, 16));
}
