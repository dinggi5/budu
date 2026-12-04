// 웹 검증 로직 테스트 — `node docs/test/verify.test.mjs`. 네트워크 없음.
// vector.json 은 Rust(`packages/shared/agent.rs write_web_vector`)가 뜬 정답이라, 여기서 통과하면 두 구현이 같은 결론이다.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import * as V from "../verify.js";

const vec = JSON.parse(readFileSync(new URL("./vector.json", import.meta.url), "utf8"));
const chain = V.CHAINS.mainnet;
const enc = new TextEncoder();
let n = 0;
const t = async (name, f) => {
  await f();
  n++;
};

// ── Rust 와 같은 바이트·같은 판정 ──
await t("vector", async () => {
  assert.ok(await V.verifyNote(vec.mandate));
  assert.ok(await V.verifyNote(vec.receipt)); // UTF-8(형식 1) 본문
  assert.ok(await V.parseMandate(vec.mandate));
  assert.ok(await V.parseReceipt(vec.receipt));
  assert.equal(await V.mandateHash(vec.mandate.message), vec.mandate_hash);
  assert.equal(V.hex(V.offchainMessage(enc.encode(vec.mandate.message)).slice(0, 20)), vec.mandate_offchain_head_hex);
  assert.equal(V.parseMandateMemo(vec.memo).hash, vec.mandate_hash);
  // 공식 크레이트 정답("Test Message")
  assert.equal(
    V.hex(V.offchainMessage(enc.encode("Test Message"))),
    "ff736f6c616e61206f6666636861696e00000c0054657374204d657373616765",
  );
  const bad = { ...vec.mandate, message: vec.mandate.message.replace("200000", "900000") };
  assert.equal(await V.parseMandate(bad), null);
});

await t("memo-lookalikes", () => {
  const nonce = "0123456789abcdef0123456789abcdef";
  assert.equal(V.parseMandateMemo(nonce), null);
  assert.equal(V.parseMandateMemo(`budu:${nonce.toUpperCase()}:${nonce}`), null);
  assert.equal(V.parseMandateMemo(`budu:${nonce}:${nonce}:x`), null);
  assert.equal(V.parseMandateMemo(`BUDU:${nonce}:${nonce}`), null);
});

await t("b58-b64", () => {
  assert.equal(V.b58decode("11").length, 2);
  assert.ok(V.b58len(vec.mandate.signer, 32));
  assert.equal(V.b58decode("0OIl"), null);
  const s = JSON.stringify({ a: "부두" });
  assert.equal(V.b64urlDecode(V.b64urlEncode(s)), s);
});

await t("org-normalize", () => {
  assert.equal(V.normalizeOrg("https://Dinggi5.GitHub.io/budu/"), "dinggi5.github.io/budu");
  assert.equal(V.normalizeOrg("haeun.co.kr"), "haeun.co.kr");
  for (const bad of ["localhost", "a.b:8080", "a.com/../x", "a.com/?q", "http://a.com", "a.com/x y", "10.0.0.1", "169.254.169.254", "10.0.0.0x1", "a.b1"]) assert.equal(V.normalizeOrg(bad), null, bad);
  assert.deepEqual(V.parseOrgFile(JSON.stringify({ v: 1, name: "부두", wallets: [vec.mandate.signer, "x"] })), {
    name: "부두",
    wallets: [vec.mandate.signer],
  });
  assert.equal(V.parseOrgFile('{"v":2,"name":"a","wallets":[]}'), null);
});

// ── 판정 ──
const m = JSON.parse(vec.mandate.message);
const r = JSON.parse(vec.receipt.message);
const FEE = "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5";
const SRC = "So11111111111111111111111111111111111111112";
const DST = "Sysvar1111111111111111111111111111111111111";

function rpcTx({ memo = vec.memo, payer = m.from, amount = r.amount, mint = chain.usdc, payTo = r.pay_to, time = 1500, err = null, extra = null, inner = null } = {}) {
  const ixs = [
    { programId: "ComputeBudget111111111111111111111111111111", accounts: [], data: "x" },
    {
      program: "spl-token",
      programId: "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
      parsed: { type: "transferChecked", info: { source: SRC, mint, destination: DST, authority: payer, tokenAmount: { amount } } },
    },
  ];
  if (extra) ixs.push(extra);
  if (memo !== null) ixs.push({ program: "spl-memo", programId: "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr", parsed: memo });
  return {
    blockTime: time,
    meta: { err, innerInstructions: inner ?? [], postTokenBalances: [{ accountIndex: 3, mint, owner: payTo }] },
    transaction: {
      signatures: ["TXID", r.payment_sig],
      message: { accountKeys: [FEE, payer, SRC, DST].map((pubkey) => ({ pubkey })), instructions: ixs },
    },
  };
}
const ORG = { name: "부두 팀", wallets: [m.from] };
const full = { m: vec.mandate, r: vec.receipt, o: "dinggi5.github.io/budu" };
const run = (o = {}) =>
  V.judge({ tx: V.readTx(rpcTx(o.tx), chain), chain, finalized: o.finalized ?? true, bundle: o.bundle === undefined ? full : o.bundle, org: o.org === undefined ? ORG : o.org });
const states = (j) => Object.fromEntries(j.rows.map((x) => [x.key, x.state]));
const why = (j, k) => j.rows.find((x) => x.key === k).why;

await t("all-ok", async () => {
  const j = await run();
  assert.deepEqual(states(j), { settled: "ok", payment: "ok", mandate: "ok", receipt: "ok", link: "ok", scope: "ok", org: "ok" });
  assert.deepEqual(j.headline, { state: "ok", signer: { name: "부두 팀", org: "dinggi5.github.io/budu" } });
});

await t("tx-only", async () => {
  const j = await run({ tx: { memo: "inv-1" }, bundle: null });
  assert.equal(j.headline.state, "ok");
  assert.equal(j.headline.signer.wallet, m.from);
  assert.equal(states(j).mandate, "skip");
});

await t("memo-hash-mismatch", async () => {
  const other = `budu:${"0".repeat(32)}:${"1".repeat(32)}`;
  const j = await run({ tx: { memo: other } });
  assert.equal(states(j).link, "fail");
  assert.equal(j.headline.state, "fail");
});

await t("seller-memo-links-via-receipt", async () => {
  const j = await run({ tx: { memo: "inv-1" } });
  assert.equal(states(j).link, "ok");
  assert.equal(j.rows.find((x) => x.key === "link").via, "receipt");
  const k = await run({ tx: { memo: "inv-1" }, bundle: { ...full, r: null } });
  assert.equal(states(k).link, "warn"); // 영수증 없는 판매자 메모 결제 — 끈이 «없음» 이지 «틀림» 이 아니다
  assert.equal(k.headline.state, "warn");
});

await t("receipt-without-mandate-is-unverified", async () => {
  const j = await run({ tx: { memo: "inv-1" }, bundle: { m: null, r: vec.receipt, o: "" } });
  assert.equal(why(j, "receipt"), "signer-unknown");
  assert.equal(j.headline.state, "warn");
});

await t("receipt-link-needs-seller-memo", async () => {
  // 메모 없음·지갑 난수 메모 = 위임장 없이 낸 결제 — 영수증만으로 위임장 결제가 되지 않는다
  assert.equal(why(await run({ tx: { memo: null } }), "link"), "memo-random");
  assert.equal(why(await run({ tx: { memo: "0123456789abcdef0123456789abcdef" } }), "link"), "memo-random");
});

await t("memo-commitment-without-mandate-warns", async () => {
  const j = await run({ bundle: { m: null, r: null, o: "" } });
  assert.equal(states(j).link, "warn");
});

await t("payment-sig-must-match", async () => {
  assert.equal(states(await run({ bundle: { ...full, s: r.payment_sig } })).payment, "ok");
  assert.equal(why(await run({ bundle: { ...full, s: FEE } }), "payment"), "sig");
});

await t("extra-instructions-break-shape", () => {
  const x = { programId: "11111111111111111111111111111111", parsed: { type: "transfer" } };
  assert.equal(V.readTx(rpcTx({ extra: x }), chain).shape, "extra");
  assert.equal(V.readTx(rpcTx({ inner: [{ index: 1, instructions: [x] }] }), chain).shape, "extra");
});

await t("malformed-fields-rejected-like-rust", async () => {
  // 서명은 맞지만 칸 타입이 다른 문서는 vector 로 못 만드니, 모양 검사를 서명 없이 직접 본다.
  assert.ok(V.mandateShaped(m) && V.receiptShaped(r));
  for (const bad of [{ budget: "abc" }, { budget: 1.5 }, { sellers: "x" }, { expires_at: undefined }, { revoked: 0 }])
    assert.equal(V.mandateShaped({ ...m, ...bad }), false, JSON.stringify(bad));
  for (const bad of [{ sha256: undefined }, { amount: "1e4" }, { bytes: -1 }]) assert.equal(V.receiptShaped({ ...r, ...bad }), false, JSON.stringify(bad));
  // 판정까지 가도 예외 없이 «서명 실패» 로 끝난다
  const j = await run({ bundle: { ...full, m: { ...vec.mandate, message: JSON.stringify({ ...m, budget: 1.5 }) } } });
  assert.equal(why(j, "mandate"), "signature");
});

await t("signer-and-tamper", async () => {
  assert.equal(why(await run({ tx: { payer: FEE } }), "mandate"), "signer");
  const bad = { ...vec.mandate, message: vec.mandate.message.replace("200000", "900000") };
  assert.equal(why(await run({ bundle: { ...full, m: bad } }), "mandate"), "signature");
});

await t("scope", async () => {
  assert.equal(why(await run({ tx: { time: 2000 + 601 } }), "scope"), "expired");
  assert.equal(states(await run({ tx: { time: 2000 + 600 } })).scope, "ok");
  assert.equal(why(await run({ tx: { time: 100 } }), "scope"), "before");
  // 금액이 예산(200000)을 넘으면 — 영수증과도 어긋나니 영수증은 빼고 본다
  assert.equal(why(await run({ tx: { amount: "200001" }, bundle: { ...full, r: null } }), "scope"), "budget");
  assert.equal(why(await run({ tx: { payTo: FEE }, bundle: { ...full, r: null } }), "scope"), "seller");
});

await t("receipt-mismatch", async () => {
  assert.equal(why(await run({ tx: { amount: "20000" } }), "receipt"), "terms");
});

await t("org", async () => {
  assert.equal(why(await run({ org: { name: "x", wallets: [FEE] } }), "org"), "wallet");
  const j = await run({ org: { error: "unreachable" } });
  assert.equal(states(j).org, "warn");
  assert.equal(j.headline.state, "warn");
  assert.equal(j.headline.signer.wallet, m.from);
});

await t("shape-and-chain-state", async () => {
  assert.equal(V.readTx(rpcTx({ mint: V.CHAINS.devnet.usdc }), chain).shape, "mint");
  assert.equal(states(await run({ tx: { err: { x: 1 } } })).settled, "fail");
  assert.equal(states(await run({ finalized: false })).settled, "warn");
});

await t("link-parse", () => {
  const p = V.b64urlEncode(JSON.stringify(full));
  const l = V.parseLink(`https://dinggi5.github.io/budu/#tx=${r.payment_sig}&net=devnet&p=${p}`);
  assert.equal(l.tx, r.payment_sig);
  assert.equal(l.net, "devnet");
  assert.equal(l.bundle.o, full.o);
  assert.equal(V.parseLink(r.payment_sig).tx, r.payment_sig);
  assert.equal(V.parseLink("garbage").tx, "");
  assert.equal(V.parseLink(`#tx=${r.payment_sig}&p=!!!`).broken, true);
  // 지갑 이름: 없으면 빈 글자, 숨은 글자는 빠지고 24자까지.
  assert.equal(l.bundle.w, "");
  const w = V.parseLink(`#tx=${r.payment_sig}&p=${V.b64urlEncode(JSON.stringify({ ...full, w: " 부두\u202e운영 " }))}`);
  assert.equal(w.bundle.w, "부두운영");
  assert.equal(V.cleanLabel("가".repeat(40)).length, 24);
  assert.equal(V.cleanLabel(42), "");
});

await t("wallet-label-in-headline", async () => {
  const j = await run({ bundle: { ...full, o: "", w: "부두\u200b" } });
  assert.equal(j.headline.state, "ok");
  assert.deepEqual(j.headline.signer, { wallet: m.from, label: "부두" });
});

console.log(`verify ok (${n})`);
