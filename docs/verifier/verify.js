// 부두 결제 검증 — 판정 로직(브라우저·Node 공용, 의존성 없음).
//
// 무엇을 믿고 무엇을 안 믿나:
//   · 믿는 것: 솔라나 RPC 가 돌려준 트랜잭션(제네시스 해시로 그 RPC 가 말한 네트워크인지 먼저 본다), 브라우저의 Ed25519·SHA-256.
//   · 안 믿는 것: 검증 링크에 담긴 위임장·영수증·도메인 — 전부 서명·해시·체인 사실과 대조한 뒤에만 «맞음» 이 된다.
// 서명 형식·메모 규칙은 Rust `packages/budu-shared/src/agent_shared.rs` 가 정본이다. 두 구현이 같은 결론을 내는지는
// `docs/test/vector.json`(Rust 가 뜬 정답)을 양쪽 테스트가 같이 읽어 고정한다.

import { judgeSourceRow, sourceEvidenceShaped } from "./source.js";
import { bizHash, cipherHash, judgeBizRow, openX25519, parseBuduMemo, parseSecretKey, x25519, x25519PublicKey } from "./biz.js";
export { bizHash, cipherHash, openX25519, parseBuduMemo, parseSecretKey, x25519, x25519PublicKey };

export const CHAINS = {
  mainnet: {
    id: 101,
    genesis: "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d",
    usdc: "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v",
    // api.mainnet-beta.solana.com 은 브라우저(Origin 있는 요청)를 403 으로 막는다 — CORS 를 여는 공용 노드를 기본으로.
    rpc: "https://solana-rpc.publicnode.com",
    explorer: "",
  },
  devnet: {
    id: 103,
    genesis: "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG",
    usdc: "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU",
    rpc: "https://api.devnet.solana.com",
    explorer: "?cluster=devnet",
  },
};

export const AGENTS = ["claude-code", "codex", "antigravity"];
const MEMO_PROGRAM = "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr";
const COMPUTE_PROGRAM = "ComputeBudget111111111111111111111111111111";
/// 결제는 만료 전에 서명돼도 정산은 조금 뒤에 온다 — Rust `receipt_within` 과 같은 10분 여유.
const EXPIRY_SLACK = 600;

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

function parseJson(s) {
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

// ── 메모의 위임장 약속 ─────────────────────────────────────────────────────────────────────────

/// 위임장 원문 SHA-256 앞 16바이트 hex(32자) — Rust `mandate_hash`.
export async function mandateHash(message) {
  const d = new Uint8Array(await subtle.digest("SHA-256", enc.encode(message)));
  return hex(d.slice(0, 16));
}

/// `budu:<해시>:<난수>[:(h|x|xh):…]` 이면 {hash, nonce}, 아니면 null — Rust `parse_mandate_memo`.
export function parseMandateMemo(memo) {
  const p = parseBuduMemo(memo);
  return p?.hash ? { hash: p.hash, nonce: p.nonce } : null;
}

// ── 트랜잭션 읽기 ─────────────────────────────────────────────────────────────────────────────

/// `getTransaction(…, {encoding: "jsonParsed"})` 결과 → 결제 사실. 부두가 만드는 모양(USDC TransferChecked 하나 + Memo 하나,
/// 서명자 [수수료 지불자, 지갑])이 아니면 `shape` 에 이유를 적는다.
export function readTx(res, chain) {
  const msg = res?.transaction?.message;
  const keys = (msg?.accountKeys ?? []).map((k) => (typeof k === "string" ? k : k.pubkey));
  const sigs = res?.transaction?.signatures ?? [];
  const ixs = msg?.instructions ?? [];
  const out = {
    txid: sigs[0] ?? "",
    payer: keys[1] ?? "",
    paySig: sigs[1] ?? "",
    failed: res?.meta?.err != null,
    blockTime: typeof res?.blockTime === "number" ? res.blockTime : null,
    amount: null,
    payTo: "",
    memo: null,
    shape: "",
  };
  const transfers = ixs.filter((ix) => ix?.program === "spl-token" && ix?.parsed?.type === "transferChecked");
  const memos = ixs.filter((ix) => ix?.programId === MEMO_PROGRAM);
  // 그 밖의 명령(다른 이체·임의 프로그램)이나 안쪽 호출이 있으면 부두가 만든 tx 가 아니다.
  const extra = ixs.filter((ix) => !transfers.includes(ix) && !memos.includes(ix) && ix?.programId !== COMPUTE_PROGRAM);
  const inner = (res?.meta?.innerInstructions ?? []).some((x) => (x?.instructions ?? []).length > 0);
  if (sigs.length !== 2) out.shape = "signers";
  else if (transfers.length !== 1) out.shape = "transfer";
  else if (memos.length > 1) out.shape = "memo";
  else if (extra.length > 0 || inner) out.shape = "extra";
  if (out.shape) return out;
  const info = transfers[0].parsed.info ?? {};
  if (info.mint !== chain.usdc) {
    out.shape = "mint";
    return out;
  }
  if (info.authority !== out.payer) {
    out.shape = "authority";
    return out;
  }
  const amt = info.tokenAmount?.amount;
  if (typeof amt !== "string" || !/^\d+$/.test(amt)) {
    out.shape = "amount";
    return out;
  }
  out.amount = BigInt(amt);
  // 받는 «주소»(payTo)는 받는 토큰 계정의 주인 — 정산 뒤 잔액 목록에 적혀 있다(ATA 를 다시 유도하지 않는다).
  const di = keys.indexOf(info.destination);
  const bal = (res?.meta?.postTokenBalances ?? []).find((b) => b.accountIndex === di && b.mint === chain.usdc);
  out.payTo = bal?.owner ?? "";
  if (!out.payTo) out.shape = "payTo";
  if (memos.length === 1) out.memo = typeof memos[0].parsed === "string" ? memos[0].parsed : null;
  return out;
}

// ── 회사 신원 (도메인 증명) ─────────────────────────────────────────────────────────────────────

/// `haeun.co.kr` · `dinggi5.github.io/budu` 같은 «호스트[/경로]». 스킴·포트·질의·`..` 는 받지 않는다.
export function normalizeOrg(s) {
  if (typeof s !== "string") return null;
  const t = s.trim().replace(/^https:\/\//, "").replace(/\/+$/, "");
  const [host, ...path] = t.split("/");
  const h = host.toLowerCase();
  // 끝 라벨에 글자가 없으면(IP) 받지 않는다 — 링크를 연 사람의 브라우저가 내부망으로 요청하게 된다(Rust 와 같음).
  // 끝 라벨은 글자만(또는 punycode) — `10.0.0.0x1` 같은 16진 옥텟도 브라우저는 IP 로 읽는다(Rust 와 같음).
  if (!/^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(h) || !/^([a-z]{2,}|xn--[a-z0-9-]+)$/.test(h.split(".").at(-1)) || h.length > 253) return null;
  if (path.some((p) => !/^[A-Za-z0-9._~-]+$/.test(p) || p === "." || p === "..")) return null;
  return [h, ...path].join("/");
}

export const orgUrl = (org) => `https://${org}/.well-known/budu.json`;

/// budu.json → {name, wallets} 또는 null. 이름은 그 도메인이 스스로 적은 글자다(묶이는 건 도메인).
export function parseOrgFile(text) {
  const j = parseJson(text);
  if (!j || j.v !== 1 || typeof j.name !== "string" || !Array.isArray(j.wallets)) return null;
  const name = Array.from(j.name.trim()).slice(0, 64).join(""); // 글자 단위(Rust chars) — 서로게이트를 반으로 자르지 않는다
  const wallets = j.wallets.filter((w) => typeof w === "string" && b58len(w, 32));
  return name ? { name, wallets } : null;
}

// ── 검증 링크 ─────────────────────────────────────────────────────────────────────────────────

/// `#tx=…&net=…&p=…` → {tx, net, bundle:{m, r, o, s}}. 모양이 틀린 칸은 버린다(판정은 뒤에서).
/// 모르는 칸은 조용히 무시한다 — 1.3.1 이 만든 링크엔 계정 이름 `w` 가 있다(1.3.2 부터 안 싣고, 안 보인다).
export function parseLink(input) {
  const s = String(input ?? "").trim();
  const i = s.indexOf("#");
  const q = new URLSearchParams(i >= 0 ? s.slice(i + 1) : s.includes("=") ? s : "");
  let tx = q.get("tx") ?? "";
  if (i < 0 && !s.includes("=")) tx = s; // tx 서명만 붙여 넣은 경우
  const net = q.get("net") === "devnet" ? "devnet" : q.get("net") === "mainnet" ? "mainnet" : null;
  let bundle = null;
  let broken = false;
  const p = q.get("p");
  if (p) {
    const j = parseJson(b64urlDecode(p) ?? "");
    broken = !j; // 묶음이 있는데 못 읽으면 조용히 버리지 않는다 — 대조 없이 «✓» 가 되지 않게
    if (j) bundle = { m: j.m ?? null, r: j.r ?? null, o: typeof j.o === "string" ? j.o : "", s: typeof j.s === "string" ? j.s : "", b: j.b === undefined ? "" : j.b };
  }
  return { tx: b58len(tx, 64) ? tx : "", net, bundle, broken };
}

// ── 판정 ──────────────────────────────────────────────────────────────────────────────────────

/// 한 줄 판정. state: ok · fail · warn(확인 못 함·주의) · skip(자료 없음).
const row = (key, state, data = {}) => ({ key, state, ...data });

/// tx(readTx 결과) · 체인 · 링크 묶음 · 회사 파일(이미 받아 온 것, 없으면 null) → 판정 목록과 머리말.
/// 네트워크를 쓰지 않는다 — 호출자가 RPC·budu.json 을 받아 넘긴다(테스트가 그대로 부른다).
export async function judge({ tx, chain, finalized, bundle, org }) {
  const rows = [];
  const b = { m: null, r: null, o: "", s: "", b: "", ...(bundle ?? {}) };
  const canSign = await ed25519Supported();

  // 1 정산
  if (tx.failed) rows.push(row("settled", "fail", { why: "failed" }));
  else rows.push(row("settled", finalized ? "ok" : "warn", { why: finalized ? "" : "confirmed" }));

  // 2 결제 모양
  // 링크의 `s`(앱이 아는 우리 부분 서명)와 다르면 판매자가 말한 정산 tx 가 이 결제가 아니다.
  const shape = tx.shape || (b.s && b.s !== tx.paySig ? "sig" : "");
  rows.push(row("payment", shape ? "fail" : "ok", { why: shape, amount: tx.amount, payTo: tx.payTo, payer: tx.payer }));

  // 3 위임장 서명
  const m = b.m && canSign ? await parseMandate(b.m) : null;
  if (!b.m) rows.push(row("mandate", "skip"));
  else if (!canSign) rows.push(row("mandate", "warn", { why: "browser" }));
  else if (!m) rows.push(row("mandate", "fail", { why: "signature" }));
  else if (m.from !== tx.payer) rows.push(row("mandate", "fail", { why: "signer" }));
  else rows.push(row("mandate", "ok", { m }));
  const mandateOk = rows.at(-1).state === "ok";

  // 4 영수증 (있으면) — 위임장의 에이전트 키가 서명했고 이 결제를 가리키는가
  const r = b.r && canSign ? await parseReceipt(b.r) : null;
  let receiptOk = false;
  if (!b.r) rows.push(row("receipt", "skip"));
  else if (!canSign) rows.push(row("receipt", "warn", { why: "browser" }));
  else if (!r) rows.push(row("receipt", "fail", { why: "signature" }));
  else {
    let why = "";
    if (r.payment_sig !== tx.paySig) why = "payment";
    else if (r.pay_to !== tx.payTo || tx.amount === null || r.amount !== tx.amount.toString()) why = "terms";
    else if (r.chain_id !== chain.id) why = "chain";
    else if (m && (b.r.signer !== m.agent_key || r.agent !== m.agent)) why = "agent";
    else if (m && r.mandate !== m.id) why = "mandate";
    receiptOk = !why;
    // 위임장이 없으면 영수증 서명 키가 누구 것인지 묶을 근거가 없다 — 아무 키나 같은 내용을 서명할 수 있다.
    if (!why && !m) rows.push(row("receipt", "warn", { why: "signer-unknown", r }));
    else rows.push(row("receipt", why ? "fail" : "ok", { why, r }));
  }

  // 5 결제 ↔ 위임장 끈 — 메모의 약속(지갑 서명 안) 또는 영수증(에이전트 키)
  const memo = parseMandateMemo(tx.memo);
  if (memo) {
    // 약속은 있는데 위임장이 안 왔다 — AI 예산 결제인데 그 범위를 못 봤으니 «✓» 가 아니라 «확인 못 함».
    if (!b.m) rows.push(row("link", "warn", { why: "no-mandate", via: "memo" }));
    else if (!canSign) rows.push(row("link", "warn", { why: "browser", via: "memo" }));
    else if (memo.hash === (await mandateHash(b.m.message)) && mandateOk) rows.push(row("link", "ok", { via: "memo" }));
    else rows.push(row("link", "fail", { why: "hash", via: "memo" }));
  } else if (m && receiptOk && r.mandate === m.id) {
    // 위임장 결제에서 해시가 빠지는 건 판매자 메모가 있을 때뿐(x402/mod.rs). 메모가 없거나 지갑의 난수(소문자 hex 32자)면
    // 지갑이 위임장 없이 낸 결제다 — 에이전트 키의 영수증 주장만으로 위임장 결제로 올리지 않는다.
    const walletMemo = tx.memo === null || /^[0-9a-f]{32}$/.test(tx.memo) || tx.memo.startsWith("budu:-:");
    rows.push(walletMemo ? row("link", "warn", { why: "memo-random", via: "receipt" }) : row("link", "ok", { via: "receipt" }));
  } else {
    // 판매자 메모가 있던 결제에 영수증까지 없으면(응답을 못 받음·옛 버전) 끈이 «틀린» 게 아니라 «없는» 것이다.
    rows.push(row("link", b.m ? "warn" : "skip", { why: b.m ? "none" : "", via: "" }));
  }
  const linked = rows.at(-1).state === "ok";

  // 6 범위 — 결제 한 건이 위임장 안인가(누적 사용액은 한 장으로 알 수 없다)
  if (!m || !linked) rows.push(row("scope", "skip"));
  else {
    let why = "";
    const t = tx.blockTime;
    if (m.revoked) why = "revoked";
    else if (m.chain_id !== chain.id) why = "chain";
    else if (Array.isArray(m.sellers) && m.sellers.length > 0 && !m.sellers.includes(tx.payTo)) why = "seller";
    else if (t !== null && t + EXPIRY_SLACK < m.issued_at) why = "before";
    else if (t !== null && m.expires_at > 0 && t > m.expires_at + EXPIRY_SLACK) why = "expired";
    else if (tx.amount !== null && BigInt(m.budget || "0") > 0n && tx.amount > BigInt(m.budget)) why = "budget";
    else if (tx.amount !== null && BigInt(m.daily || "0") > 0n && tx.amount > BigInt(m.daily)) why = "daily";
    rows.push(row("scope", why ? "fail" : t === null ? "warn" : "ok", { why: why || (t === null ? "time" : "") }));
  }

  // 7 회사 신원 — 도메인의 budu.json 이 이 지갑을 «우리 것» 이라 적었나
  let orgName = "";
  const o = b.o ? normalizeOrg(b.o) : null;
  if (!b.o) rows.push(row("org", "skip"));
  else if (!o) rows.push(row("org", "fail", { why: "domain", org: b.o }));
  else if (!org || org.error) rows.push(row("org", "warn", { why: org?.error ?? "unreachable", org: o }));
  else if (!org.wallets.includes(tx.payer)) rows.push(row("org", "fail", { why: "wallet", org: o, name: org.name }));
  else {
    orgName = org.name;
    rows.push(row("org", "ok", { org: o, name: org.name }));
  }

  // 8 원천 API 감사 증빙 — 판매자 응답의 source_hash · 출처 · 수집 시각 · verify_url 대조
  const receiptRow = rows.find((x) => x.key === "receipt");
  rows.push(judgeSourceRow({ receipt: r, receiptRowState: receiptRow?.state ?? "skip", tx, chain }));

  // 9 비즈니스 데이터 보호 — 온체인 SHA-256 해시 · X25519 암호문 확인
  rows.push(await judgeBizRow({ tx, bundle: b }));

  const state = rows.some((x) => x.state === "fail") ? "fail" : rows.some((x) => x.state === "warn") ? "warn" : "ok";
  const headline = state === "fail" ? { state } : { state, signer: orgName ? { name: orgName, org: o } : { wallet: tx.payer } };
  return { rows, headline };
}

// ── 네트워크 (브라우저에서만 부른다) ─────────────────────────────────────────────────────────────

async function rpc(url, method, params) {
  const res = await fetch(url, {
    signal: AbortSignal.timeout(15_000),
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
  });
  const j = await res.json();
  if (j.error) throw new Error(j.error.message || "rpc");
  return j.result;
}

/// RPC 가 정말 그 네트워크인지(제네시스) 본 뒤 tx 를 받는다. finalized 가 없으면 confirmed 로 한 번 더.
export async function fetchTx(chain, rpcUrl, txid) {
  const g = await rpc(rpcUrl, "getGenesisHash", []);
  if (g !== chain.genesis) throw new Error("genesis");
  const opts = (commitment) => [txid, { encoding: "jsonParsed", maxSupportedTransactionVersion: 0, commitment }];
  const fin = await rpc(rpcUrl, "getTransaction", opts("finalized"));
  if (fin) return { res: fin, finalized: true };
  const conf = await rpc(rpcUrl, "getTransaction", opts("confirmed"));
  return conf ? { res: conf, finalized: false } : null;
}

/// 도메인의 budu.json. CORS 가 없거나 못 받으면 {error} — «틀림» 이 아니라 «확인 못 함».
export async function fetchOrg(org) {
  try {
    // 링크를 연 사람의 탭이 멈추거나 큰 응답에 묶이지 않게 — 앱(identity.rs)과 같은 10초 · 64KB.
    const res = await fetch(orgUrl(org), { cache: "no-store", redirect: "error", signal: AbortSignal.timeout(10_000) });
    if (!res.ok) return { error: "missing" };
    if (Number(res.headers.get("content-length") || 0) > 65_536) return { error: "format" };
    const text = await res.text();
    if (text.length > 65_536) return { error: "format" };
    const f = parseOrgFile(text);
    return f ?? { error: "format" };
  } catch {
    return { error: "unreachable" };
  }
}
