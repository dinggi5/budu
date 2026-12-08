// 부두 결제 검증 — 판정 로직(브라우저·Node 공용, 의존성 없음).
//
// 무엇을 믿고 무엇을 안 믿나:
//   · 믿는 것: 솔라나 RPC 가 돌려준 트랜잭션(제네시스 해시로 그 RPC 가 말한 네트워크인지 먼저 본다), 브라우저의 Ed25519·SHA-256.
//   · 안 믿는 것: 검증 링크에 담긴 위임장·영수증·도메인 — 전부 서명·해시·체인 사실과 대조한 뒤에만 «맞음» 이 된다.
// 서명 형식·메모 규칙은 Rust `packages/budu-shared/src/agent_shared.rs` 가 정본이다. 두 구현이 같은 결론을 내는지는
// `docs/test/vector.json`(Rust 가 뜬 정답)을 양쪽 테스트가 같이 읽어 고정한다.

import { judgeSourceRow } from "./source.js";
import { bizHash, cipherHash, judgeBizRow, openX25519, parseBuduMemo, parseSecretKey, x25519, x25519PublicKey } from "./biz.js";
import {
  AGENTS, b58decode, b58len, b64urlDecode, b64urlEncode, ed25519Supported, hex, mandateHash,
  mandateShaped, offchainMessage, parseJson, parseMandate, parseReceipt, receiptShaped, verifyNote, verifyRaw,
} from "./codec.js";

export {
  AGENTS, b58decode, b58len, b64urlDecode, b64urlEncode, bizHash, cipherHash, ed25519Supported, hex, mandateHash,
  mandateShaped, offchainMessage, openX25519, parseBuduMemo, parseMandate, parseReceipt, parseSecretKey,
  receiptShaped, verifyNote, verifyRaw, x25519, x25519PublicKey,
};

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

const MEMO_PROGRAM = "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr";
const COMPUTE_PROGRAM = "ComputeBudget111111111111111111111111111111";
/// 결제는 만료 전에 서명돼도 정산은 조금 뒤에 온다 — Rust `receipt_within` 과 같은 10분 여유.
const EXPIRY_SLACK = 600;

// ── 메모의 위임장 약속 ─────────────────────────────────────────────────────────────────────────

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
  if (typeof amt !== "string" || !/^\d+$/.test(amt) || BigInt(amt) <= 0n) {
    out.shape = "amount";
    return out;
  }
  out.amount = BigInt(amt);
  if (!info.source || !info.destination || info.source === info.destination) {
    out.shape = "self";
    return out;
  }
  const si = keys.indexOf(info.source);
  const di = keys.indexOf(info.destination);
  const preBals = res?.meta?.preTokenBalances ?? [];
  const postBals = res?.meta?.postTokenBalances ?? [];
  const preSrc = preBals.find((b) => b.accountIndex === si && b.mint === chain.usdc);
  const postSrc = postBals.find((b) => b.accountIndex === si && b.mint === chain.usdc);
  const preDst = preBals.find((b) => b.accountIndex === di && b.mint === chain.usdc);
  const postDst = postBals.find((b) => b.accountIndex === di && b.mint === chain.usdc);
  const rawBal = (b) => {
    const s = b?.uiTokenAmount?.amount;
    return typeof s === "string" && /^\d+$/.test(s) ? BigInt(s) : null;
  };
  const srcPre = rawBal(preSrc);
  const srcPost = rawBal(postSrc);
  const dstPre = preDst ? rawBal(preDst) : 0n;
  const dstPost = rawBal(postDst);
  out.payTo = postDst?.owner ?? "";
  if (!out.payTo) out.shape = "payTo";
  else if (out.payTo === out.payer) out.shape = "self";
  else if (
    !out.failed &&
    (srcPre === null ||
      srcPost === null ||
      dstPre === null ||
      dstPost === null ||
      preSrc?.owner !== out.payer ||
      postSrc?.owner !== out.payer ||
      (preDst && preDst.owner !== out.payTo) ||
      srcPre - srcPost !== out.amount ||
      dstPost - dstPre !== out.amount)
  ) {
    out.shape = "balance";
  }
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
    else if (r.settle_tx && r.settle_tx !== tx.txid) why = "tx";
    else if (r.pay_to !== tx.payTo || tx.amount === null || r.amount !== tx.amount.toString()) why = "terms";
    else if (r.chain_id !== chain.id) why = "chain";
    else if (m && (b.r.signer !== m.agent_key || r.agent !== m.agent)) why = "agent";
    else if (m && r.mandate !== m.id) why = "mandate";
    else if (m && r.received_at + EXPIRY_SLACK < m.issued_at) why = "before";
    else if (m && m.expires_at > 0 && r.received_at > m.expires_at + EXPIRY_SLACK) why = "expired";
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
    let text;
    if (res.body && typeof res.body.getReader === "function") {
      const reader = res.body.getReader();
      const chunks = [];
      let total = 0;
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        total += value.byteLength;
        if (total > 65_536) {
          await reader.cancel().catch(() => {});
          return { error: "format" };
        }
        chunks.push(value);
      }
      const joined = new Uint8Array(total);
      let off = 0;
      for (const c of chunks) {
        joined.set(c, off);
        off += c.byteLength;
      }
      text = new TextDecoder().decode(joined);
    } else {
      const buf = new Uint8Array(await res.arrayBuffer());
      if (buf.byteLength > 65_536) return { error: "format" };
      text = new TextDecoder().decode(buf);
    }
    const f = parseOrgFile(text);
    return f ?? { error: "format" };
  } catch {
    return { error: "unreachable" };
  }
}
