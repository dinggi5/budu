// 웹 검증 로직 테스트 — `node docs/test/verify.test.mjs`. 네트워크 없음.
// vector.json 은 Rust(`packages/budu-shared/src/agent_shared.rs write_web_vector`)가 뜬 정답이라, 여기서 통과하면 두 구현이 같은 결론이다.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import * as V from "../verifier/verify.js";
import { judgeSourceRow, sourceEvidenceShaped } from "../verifier/source.js";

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

function rpcTx({ memo = vec.memo, payer = m.from, amount = r.amount, mint = chain.usdc, payTo = r.pay_to, time = 1500, err = null, extra = null, inner = null, source = SRC, destination = DST, preTokenBalances = null, postTokenBalances = null } = {}) {
  const ixs = [
    { programId: "ComputeBudget111111111111111111111111111111", accounts: [], data: "x" },
    {
      program: "spl-token",
      programId: "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
      parsed: { type: "transferChecked", info: { source, mint, destination, authority: payer, tokenAmount: { amount } } },
    },
  ];
  if (extra) ixs.push(extra);
  if (memo !== null) ixs.push({ program: "spl-memo", programId: "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr", parsed: memo });
  const amtBig = /^\d+$/.test(String(amount)) ? BigInt(amount) : 0n;
  const srcStart = amtBig + 1_000_000n;
  const defaultPre = [
    { accountIndex: 2, mint, owner: payer, uiTokenAmount: { amount: srcStart.toString() } },
    { accountIndex: 3, mint, owner: payTo, uiTokenAmount: { amount: "0" } },
  ];
  const defaultPost = [
    { accountIndex: 2, mint, owner: payer, uiTokenAmount: { amount: (srcStart - amtBig).toString() } },
    { accountIndex: 3, mint, owner: payTo, uiTokenAmount: { amount: amtBig.toString() } },
  ];
  return {
    blockTime: time,
    meta: {
      err,
      innerInstructions: inner ?? [],
      preTokenBalances: preTokenBalances ?? defaultPre,
      postTokenBalances: postTokenBalances ?? defaultPost,
    },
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
  assert.deepEqual(states(j), { settled: "ok", payment: "ok", mandate: "ok", receipt: "ok", link: "ok", scope: "ok", org: "ok", source: "skip", biz: "skip" });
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
  // 1.3.1 링크의 계정 이름 `w` 는 모르는 칸 — 파싱은 그대로 되고 묶음에 안 남는다.
  const w = V.parseLink(`#tx=${r.payment_sig}&p=${V.b64urlEncode(JSON.stringify({ ...full, w: "부두운영" }))}`);
  assert.equal(w.broken, false);
  assert.equal(w.bundle.o, full.o);
  assert.equal("w" in w.bundle, false);
});

await t("old-link-name-ignored", async () => {
  const j = await run({ bundle: { ...full, o: "", w: "부두" } });
  assert.equal(j.headline.state, "ok");
  assert.deepEqual(j.headline.signer, { wallet: m.from });
});

await t("source-evidence-validation-and-judge", () => {
  const validSe = {
    source_hash: "a".repeat(64),
    source: "kma",
    provider: "기상청 API허브 해양관측(sea_obs)",
    collected_at: "2026-12-08T06:00:00.000Z",
    verify_url: "https://dinggi5.github.io/budu/#tx=TXID",
    attestations: [{ kind: "zktls", verifier: "tlsn-v1", proof_hash: "b".repeat(64) }],
  };
  const mainnet = V.CHAINS.mainnet;
  const devnet = V.CHAINS.devnet;
  assert.equal(sourceEvidenceShaped(undefined), true);
  assert.equal(sourceEvidenceShaped(validSe), true);
  assert.equal(sourceEvidenceShaped({ ...validSe, source_hash: "short" }), false);
  assert.equal(sourceEvidenceShaped({ ...validSe, verify_url: "https://evil.example/#tx=TXID" }), false);
  // 원천 기관 서명·zkTLS 미검증 상태에서는 ok 가 아니라 정직한 warn(gateway-claimed)
  const claimed = judgeSourceRow({
    receipt: { settle_tx: "TXID", source_evidence: validSe },
    receiptRowState: "ok",
    tx: { txid: "TXID" },
    chain: mainnet,
  });
  assert.equal(claimed.state, "warn");
  assert.equal(claimed.why, "gateway-claimed");
  // 서명된 settle_tx 누락 또는 조회 tx 불일치는 fail(tx-mismatch)
  assert.equal(
    judgeSourceRow({ receipt: { settle_tx: "", source_evidence: validSe }, receiptRowState: "ok", tx: { txid: "TXID" }, chain: mainnet }).why,
    "tx-mismatch",
  );
  assert.equal(
    judgeSourceRow({ receipt: { settle_tx: "DIFF_TX", source_evidence: validSe }, receiptRowState: "ok", tx: { txid: "TXID" }, chain: mainnet }).why,
    "tx-mismatch",
  );
  // 네트워크 불일치 또는 추가 파라미터(&p=...)가 붙은 verify_url 은 fail(tx-mismatch)
  assert.equal(
    judgeSourceRow({ receipt: { settle_tx: "TXID", source_evidence: validSe }, receiptRowState: "ok", tx: { txid: "TXID" }, chain: devnet }).why,
    "tx-mismatch",
  );
  assert.equal(
    judgeSourceRow({
      receipt: { settle_tx: "TXID", source_evidence: { ...validSe, verify_url: "https://dinggi5.github.io/budu/#tx=TXID&p=forged" } },
      receiptRowState: "ok",
      tx: { txid: "TXID" },
      chain: mainnet,
    }).why,
    "tx-mismatch",
  );
  // 샘플·부분 샘플·원문 미확보 구분 경고
  assert.equal(
    judgeSourceRow({ receipt: { settle_tx: "TXID", source_evidence: { ...validSe, source: "sample" } }, receiptRowState: "ok", tx: { txid: "TXID" }, chain: mainnet }).why,
    "sample",
  );
  assert.equal(
    judgeSourceRow({ receipt: { settle_tx: "TXID", source_evidence: { ...validSe, has_sample: true } }, receiptRowState: "ok", tx: { txid: "TXID" }, chain: mainnet }).why,
    "partial-sample",
  );
  assert.equal(
    judgeSourceRow({ receipt: { settle_tx: "TXID", source_evidence: { ...validSe, raw_captured: false } }, receiptRowState: "ok", tx: { txid: "TXID" }, chain: mainnet }).why,
    "not-raw",
  );
  assert.equal(
    judgeSourceRow({ receipt: { settle_tx: "OTHER", source_evidence: validSe }, receiptRowState: "ok", tx: { txid: "OTHER" }, chain: mainnet }).why,
    "tx-mismatch",
  );
  assert.equal(
    judgeSourceRow({ receipt: { settle_tx: "TXID", source_evidence: validSe }, receiptRowState: "fail", tx: { txid: "TXID" }, chain: mainnet }).why,
    "receipt",
  );
});

await t("biz-x25519-rust-cross-vector-and-judge", async () => {
  // Rust `biz_memo::tests::deterministic_web_cross_vector` 와 바이트 단위 동일한 정답 벡터.
  const secStr = "budu-x25519-sec:dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo";
  const pubStr = "budu-x25519-pub:hSDwCYkwp1R0i33ctD73Wg2_Og0mOBr066SpjqqbTmo";
  const ct = "3p7bfXt9wbTTW2HC7OQ1Nz-DQ8hbeGdNrfx-FG-IK08BAgMEBQYHCAkKCwy37aAEgS2Y1It9XlFdEsq-F0Y-oJwpsvd48Bkh3h-JcRKzbFM2cTe7E9jd2U1ORXcZuRXQUpSaAg9Gjg";
  const pt = '{"po":"PO-2026-0412","vessel":"HMM 부산"}';
  const mtag = "fedcba9876543210fedcba9876543210";
  const nonce = "0123456789abcdef0123456789abcdef";
  const bhash = "7d9f3b00ca81a6f0f59f92e9fc6e2b157216c49b7c7d890ea60b7ce333e15d78";
  const chash = "2d5f1ab51b6035c495b7f0cb50d5e7919d2b132e5d35cd8468d9e916bf39a25f";

  const sk = V.parseSecretKey(secStr);
  assert.ok(sk && sk.length === 32);
  assert.equal(V.parseSecretKey(pubStr), null);
  assert.equal(await V.bizHash(nonce, pt), bhash);
  assert.equal(await V.cipherHash(ct), chash);
  assert.equal(await V.openX25519(sk, mtag, nonce, ct), pt);
  // AAD(위임장 태그 · 난수) 또는 다른 키는 복호화 실패
  await assert.rejects(() => V.openX25519(sk, "-", nonce, ct));
  await assert.rejects(() => V.openX25519(sk, mtag, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", ct));
  const otherSk = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
  await assert.rejects(() => V.openX25519(otherSk, mtag, nonce, ct));

  // 1) 온체인 SHA-256 해시(:h:) + 위임장 연결 동시 통과
  const memoH = `budu:${vec.mandate_hash}:${nonce}:h:${bhash}`;
  const jh = await run({ tx: { memo: memoH } });
  assert.equal(states(jh).link, "ok");
  assert.equal(states(jh).biz, "ok");
  assert.equal(why(jh, "biz"), "hash");
  assert.equal(jh.headline.state, "ok");

  // 2) 온체인 X25519 인라인(:x:) + 위임장 연결 동시 통과
  const memoX = `budu:${vec.mandate_hash}:${nonce}:x:${ct}`;
  const jx = await run({ tx: { memo: memoX } });
  assert.equal(states(jx).link, "ok");
  assert.equal(states(jx).biz, "ok");
  assert.equal(why(jx, "biz"), "x25519");

  // 3) 온체인 암호문 해시(:xh:) + 번들 암호문 대조(일치 ok / 누락 warn / 변조 fail)
  const memoXh = `budu:-:${nonce}:xh:${chash}`;
  const jxhOk = await run({ tx: { memo: memoXh }, bundle: { m: null, r: null, o: "", b: ct } });
  assert.equal(states(jxhOk).biz, "ok");
  assert.equal(why(jxhOk, "biz"), "x25519-hash");
  // 위임장 없는 budu:-: 메모는 영수증만으로 위임장 결제로 올라가지 않는다
  const jxhNoMandate = await run({ tx: { memo: memoXh }, bundle: { ...full, b: ct } });
  assert.equal(why(jxhNoMandate, "link"), "memo-random");
  const jxhMissing = await run({ tx: { memo: memoXh }, bundle: { m: null, r: null, o: "" } });
  assert.equal(states(jxhMissing).biz, "warn");
  assert.equal(why(jxhMissing, "biz"), "no-bundle");
  // 유효 길이·정규 base64url 봉투지만 해시가 다르면 cipher-hash, 비정규 패딩·짧은 봉투는 format
  const otherCt = (ct.startsWith("3") ? "4" : "3") + ct.slice(1);
  const jxhBad = await run({ tx: { memo: memoXh }, bundle: { m: null, r: null, o: "", b: otherCt } });
  assert.equal(states(jxhBad).biz, "fail");
  assert.equal(why(jxhBad, "biz"), "cipher-hash");
  const nonCanonCt = ct.slice(0, -1) + (ct.endsWith("g") ? "h" : "g");
  assert.equal(why(await run({ tx: { memo: memoXh }, bundle: { m: null, r: null, o: "", b: nonCanonCt } }), "biz"), "format");
  const jxhShort = await run({ tx: { memo: memoXh }, bundle: { m: null, r: null, o: "", b: "AAAA" } });
  assert.equal(states(jxhShort).biz, "fail");
  assert.equal(why(jxhShort, "biz"), "format");
  // 불가능한 길이의 인라인 :x: 암호문은 초록 ok 가 아니라 format 실패
  const jxShort = await run({ tx: { memo: `budu:${vec.mandate_hash}:${nonce}:x:A` } });
  assert.equal(states(jxShort).biz, "fail");
  assert.equal(why(jxShort, "biz"), "format");

  // 4) 판매자 메모(32자 hex 인보이스 포함) + 번들 암호문은 정직하게 warn(온체인 앵커링 없음), budu: 지갑 메모 + 번들은 fail
  const jSeller = await run({ tx: { memo: "inv-1" }, bundle: { ...full, b: ct } });
  assert.equal(states(jSeller).biz, "warn");
  assert.equal(why(jSeller, "biz"), "bundle");
  const jSellerHex32 = await run({ tx: { memo: nonce }, bundle: { m: null, r: null, o: "", b: ct } });
  assert.equal(states(jSellerHex32).biz, "warn");
  assert.equal(why(jSellerHex32, "biz"), "bundle");
  const jWalletInjected = await run({ tx: { memo: vec.memo }, bundle: { ...full, b: ct } });
  assert.equal(states(jWalletInjected).biz, "fail");
  assert.equal(why(jWalletInjected, "biz"), "unexpected-bundle");
  const jBadFmt = await run({ tx: { memo: "inv-1" }, bundle: { ...full, b: "not!valid" } });
  assert.equal(states(jBadFmt).biz, "fail");
  assert.equal(why(jBadFmt, "biz"), "format");

  // 5) parseLink 가 bundle.b 를 보존하며, 비문자열·null b, 깨진 budu: 메모, :h:/:x: 잉여 번들 모두 fail
  const pl = V.parseLink(`#tx=${r.payment_sig}&p=${V.b64urlEncode(JSON.stringify({ ...full, b: ct }))}`);
  assert.equal(pl.broken, false);
  assert.equal(pl.bundle.b, ct);
  const plBad = V.parseLink(`#tx=${r.payment_sig}&p=${V.b64urlEncode(JSON.stringify({ ...full, b: 123 }))}`);
  assert.equal(why(await run({ tx: { memo: "inv-1" }, bundle: plBad.bundle }), "biz"), "format");
  const plNull = V.parseLink(`#tx=${r.payment_sig}&p=${V.b64urlEncode(JSON.stringify({ ...full, b: null }))}`);
  assert.equal(why(await run({ tx: { memo: "inv-1" }, bundle: plNull.bundle }), "biz"), "format");
  assert.equal(why(await run({ tx: { memo: `budu:${vec.mandate_hash}:${nonce}:x:` }, bundle: { m: null, r: null, o: "" } }), "biz"), "format");
  assert.equal(why(await run({ tx: { memo: memoH }, bundle: { ...full, b: ct } }), "biz"), "unexpected-bundle");
  assert.equal(why(await run({ tx: { memo: memoX }, bundle: { ...full, b: ct } }), "biz"), "unexpected-bundle");
});

await t("self-transfer-and-zero-balance-delta-rejected", async () => {
  const selfTx = await run({ tx: { source: SRC, destination: SRC }, bundle: null });
  assert.equal(states(selfTx).payment, "fail");
  assert.equal(why(selfTx, "payment"), "self");

  // 같은 지갑이 소유한 서로 다른 두 토큰 계정(SRC != DST, postDst.owner === payer) 간 이체도 자기 이체로 거부
  const sameWalletTwoAta = await run({ tx: { payTo: m.from }, bundle: null });
  assert.equal(states(sameWalletTwoAta).payment, "fail");
  assert.equal(why(sameWalletTwoAta, "payment"), "self");

  const zeroTx = await run({ tx: { amount: "0" }, bundle: null });
  assert.equal(states(zeroTx).payment, "fail");
  assert.equal(why(zeroTx, "payment"), "amount");

  const noDeltaTx = await run({
    tx: {
      preTokenBalances: [
        { accountIndex: 2, mint: chain.usdc, owner: m.from, uiTokenAmount: { amount: "1000000" } },
        { accountIndex: 3, mint: chain.usdc, owner: r.pay_to, uiTokenAmount: { amount: "0" } },
      ],
      postTokenBalances: [
        { accountIndex: 2, mint: chain.usdc, owner: m.from, uiTokenAmount: { amount: "1000000" } },
        { accountIndex: 3, mint: chain.usdc, owner: r.pay_to, uiTokenAmount: { amount: "0" } },
      ],
    },
    bundle: null,
  });
  assert.equal(states(noDeltaTx).payment, "fail");
  assert.equal(why(noDeltaTx, "payment"), "balance");
});

await t("receipt-settle-tx-mismatch-rejected", async () => {
  const kp = await crypto.subtle.generateKey("Ed25519", true, ["sign", "verify"]);
  const pubRaw = new Uint8Array(await crypto.subtle.exportKey("raw", kp.publicKey));
  const B58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
  const b58 = (bytes) => {
    let x = 0n, out = "";
    for (const b of bytes) x = (x << 8n) | BigInt(b);
    for (; x > 0n; x /= 58n) out = B58[Number(x % 58n)] + out;
    for (const b of bytes) { if (b === 0) out = "1" + out; else break; }
    return out || "1";
  };
  const msg = JSON.stringify({ ...r, settle_tx: "DIFFERENT_SETTLE_TX" });
  const sig = new Uint8Array(await crypto.subtle.sign("Ed25519", kp.privateKey, V.offchainMessage(enc.encode(msg))));
  const badReceipt = { message: msg, signer: b58(pubRaw), sig: b58(sig) };
  const j = await run({ bundle: { m: null, r: badReceipt, o: "" } });
  assert.equal(states(j).receipt, "fail");
  assert.equal(why(j, "receipt"), "tx");
});

console.log(`verify ok (${n})`);
