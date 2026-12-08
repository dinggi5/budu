// budu-port x402 수수료(10% · 도메인 인증 프로모션 0%) 원장 및 공급사 정산 단위·통합 확인.
import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { findAssociatedTokenPda, TOKEN_PROGRAM_ADDRESS } from "@solana-program/token";

process.env.BUDU_PORT_NO_LISTEN = "1";
const {
  buildSignedUsdcPayout,
  calculateFeeSplit,
  createApp,
  createPayoutRunner,
  createRevenueLedger,
  createSupplierRegistry,
  formatUsdcUnits,
  normalizeSupplier,
  parseSignerKeyBytes,
  parseUsdcUnits,
  planSupplierPayouts,
  resolveNetwork,
  verifyOnChainUsdcTransfer,
  verifySupplierDomain,
} = await import("../server.mjs");
const { parseCliArgs } = await import("../payout-suppliers.mjs");
const { CLUSTER_META } = await import("../lib/payout-chain.mjs");

const GATEWAY_WALLET = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk";
const PARTNER_WALLET = "FTJv216m3TxgSpVJK5sr7JfoXCuUB8Wsnmyb4D7Bciww";
const PARTNER2_WALLET = "Fu3EW25qJEQPpmCt97UqjBuEYdkkkfmxqVN8RXJxq6ei";

const SIG_1 = "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";
const SIG_2 = "3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu";
const SIG_3 = "5uBETEMXneBiEx5Qj29Cg8zoR7cMpVg7WAK3Lag3aApygmCrsV7dGmMWWnwxZirp6jVUKcikt21j3Z2qTSNKGdPW";
const SIG_4 = "2AeZpThyMu74ryLdB8c2ydEkbHyUvDSnKm1BSEw7gsw7FjqyVqN69CZa13a8SXg9uhta7xWC8nsbfcz3p57PRop";
const SIG_5 = "4VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";
const SIG_PAYOUT = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";
const SIG_PAYOUT2 = "2zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";

// 1. USDC 정수 마이크로단위 & 공급사 엄격 검증(문자열 boolean·외부 지갑 누락 거부)
assert.equal(parseUsdcUnits("$0.06"), 60_000n);
assert.equal(parseUsdcUnits("100 USDC"), 100_000_000n);
assert.equal(formatUsdcUnits(60_000n), "0.06");
assert.equal(formatUsdcUnits(0n), "0");
assert.throws(() => parseUsdcUnits("-1"));
assert.throws(() => parseUsdcUnits("0.1234567"));
assert.throws(() =>
  normalizeSupplier({ id: "bad-bool", billing_mode: "partner_api", gateway_owned: "false", payout_wallet: PARTNER_WALLET }),
);
assert.throws(() =>
  normalizeSupplier({ id: "bad-ver", billing_mode: "partner_api", domain: "a.example.com", domain_verified: "false", payout_wallet: PARTNER_WALLET }),
);
assert.throws(() =>
  normalizeSupplier({ id: "missing-wallet", billing_mode: "partner_api" }, GATEWAY_WALLET),
);

// 2. 수수료·프로모션 순수 계산기 검증 (`taxable_units`, `taxable_fee_bps`)
const t0 = Date.parse("2026-12-01T00:00:00Z");
const pubSup = normalizeSupplier({
  id: "pub",
  name: "공공 원본",
  billing_mode: "public_raw_free",
  payout_wallet: GATEWAY_WALLET,
  routes: ["/wave"],
});
const pubSplit = calculateFeeSplit({ supplier: pubSup, grossUnits: 10_000n, nowMs: t0 });
assert.equal(pubSplit.fee_units, 0n);
assert.equal(pubSplit.public_raw_units, 10_000n);
assert.equal(pubSplit.taxable_fee_bps, 0);

const verifiedPartner = normalizeSupplier({
  id: "partner-ais",
  name: "해운 AIS 파트너",
  billing_mode: "partner_api",
  payout_wallet: PARTNER_WALLET,
  domain: "ais.example.com",
  domain_verified: true,
  promo_started_at: "2026-12-01T00:00:00Z",
  min_payout_usdc: "10",
  routes: ["/partner/ais"],
});
const p1 = calculateFeeSplit({
  supplier: verifiedPartner,
  grossUnits: parseUsdcUnits("99.98"),
  cumulativePromoUnits: 0n,
  nowMs: t0 + 5 * 86_400_000,
});
assert.equal(p1.fee_units, 0n);
assert.equal(p1.taxable_units, 0n);
assert.equal(p1.taxable_fee_bps, 0);
assert.equal(p1.reason, "promo_domain_verified");

const p2 = calculateFeeSplit({
  supplier: verifiedPartner,
  grossUnits: parseUsdcUnits("0.06"),
  cumulativePromoUnits: p1.promo_applied_units,
  nowMs: t0 + 10 * 86_400_000,
});
assert.equal(p2.promo_applied_units, parseUsdcUnits("0.02"));
assert.equal(p2.taxable_units, parseUsdcUnits("0.04"));
assert.equal(p2.taxable_fee_bps, 1000);
assert.equal(p2.fee_units, 4_000n);
assert.equal(p2.supplier_net_units, 56_000n);
assert.equal(p2.reason, "promo_cap_split");

const pExpired = calculateFeeSplit({
  supplier: verifiedPartner,
  grossUnits: parseUsdcUnits("1.00"),
  cumulativePromoUnits: 0n,
  nowMs: t0 + 91 * 86_400_000,
});
assert.equal(pExpired.fee_units, 100_000n);
assert.equal(pExpired.supplier_net_units, 900_000n);

// 3. 도메인 검증: 스트리밍 64 KiB 초과 시 즉시 cancel
let canceledStream = false;
const oversizedRes = {
  status: 200,
  body: new ReadableStream({
    pull(ctrl) {
      ctrl.enqueue(new Uint8Array(40 * 1024));
    },
    cancel() {
      canceledStream = true;
    },
  }),
};
const bigDom = await verifySupplierDomain({
  domain: "ais.example.com",
  payoutWallet: PARTNER_WALLET,
  fetchImpl: async () => oversizedRes,
});
assert.equal(bigDom.ok, false);
assert.equal(bigDom.state, "format");
assert.equal(canceledStream, true);

// 4. CLI 인자 파싱 엄격 검증
assert.throws(() => parseCliArgs(["--execute", "--supplier"]));
assert.throws(() => parseCliArgs(["--execute", "--amount"]));
assert.throws(() => parseCliArgs(["--dry-run", "--execute"]));
assert.throws(() => parseCliArgs(["--execute", "--record-tx", SIG_PAYOUT]));
assert.throws(() => parseCliArgs(["--record-tx", SIG_PAYOUT, "--supplier", "partner-ais"]));
const parsedCli = parseCliArgs(["--server", "http://127.0.0.1:4021", "--execute", "--supplier", "partner-ais", "--batch", "b-1"]);
assert.equal(parsedCli.dryRun, false);
assert.equal(parsedCli.execute, true);
assert.equal(parsedCli.serverUrl, "http://127.0.0.1:4021");

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "budu-port-ledger-"));
try {
  // 5. 서명자 키 파일 파싱: 키 문구 미노출 + 범위 밖 바이트 거부 + 지갑 불일치 차단
  const badKeyFile = path.join(tmpDir, "bad-key.json");
  fs.writeFileSync(badKeyFile, "{ SECRET_SHOULD_NOT_LEAK_12345");
  try {
    parseSignerKeyBytes(badKeyFile);
    assert.fail("bad JSON must throw");
  } catch (e) {
    assert.equal(String(e.message).includes("SECRET_SHOULD_NOT_LEAK"), false);
  }
  const badByteFile = path.join(tmpDir, "bad-byte.json");
  fs.writeFileSync(badByteFile, JSON.stringify(new Array(32).fill(300)));
  assert.throws(() => parseSignerKeyBytes(badByteFile));

  const dummySecret = new Uint8Array(32).fill(7);
  await assert.rejects(() =>
    buildSignedUsdcPayout({
      networkKey: "devnet",
      signerSecretBytes: dummySecret,
      expectedGatewayAddress: GATEWAY_WALLET,
      recipientAddress: PARTNER_WALLET,
      amountUnits: 1_000_000n,
    }),
  );

  // 6. 영속 원장 잠금 · 재로드 바인딩 · 회계 불변식 · 충돌 재전송 거부 · 16 MiB 상한
  const ledgerFile = path.join(tmpDir, "ledger.json");
  const net = resolveNetwork("devnet");
  const reg = createSupplierRegistry({
    payTo: GATEWAY_WALLET,
    suppliers: [
      {
        id: "partner-ais",
        name: "해운 AIS 파트너",
        billing_mode: "partner_api",
        payout_wallet: PARTNER_WALLET,
        domain: "ais.example.com",
        domain_verified: true,
        promo_started_at: "2026-12-01T00:00:00Z",
        promo_cap_usdc: "10",
        min_payout_usdc: "10",
        routes: ["/partner/ais"],
      },
      {
        id: "partner-b",
        name: "파트너 B",
        billing_mode: "partner_api",
        payout_wallet: PARTNER2_WALLET,
        min_payout_usdc: "1",
        routes: ["/partner/b"],
      },
    ],
  });

  const ledger = createRevenueLedger({
    filePath: ledgerFile,
    registry: reg,
    networkId: net.id,
    gatewayPayTo: GATEWAY_WALLET,
    nowFn: () => t0 + 86_400_000,
  });

  // 동일 원장 파일에 두 번째 프로세스/인스턴스가 직접 열려고 하면 잠금으로 차단
  assert.throws(() =>
    createRevenueLedger({ filePath: ledgerFile, registry: reg, networkId: net.id, gatewayPayTo: GATEWAY_WALLET }),
  );

  const r1 = ledger.recordSale({ tx: SIG_1, path: "/partner/ais", grossUnits: parseUsdcUnits("8"), payer: PARTNER2_WALLET });
  assert.equal(r1.recorded, true);
  // 동일 필드 재전송 → 기존 flush 프라미스 반환, 다른 금액/경로 충돌 → 오류
  const r1Dup = ledger.recordSale({ tx: SIG_1, path: "/partner/ais", grossUnits: parseUsdcUnits("8"), payer: PARTNER2_WALLET });
  assert.equal(r1Dup.duplicate, true);
  assert.equal(r1Dup.flush, r1.flush);
  assert.throws(() =>
    ledger.recordSale({ tx: SIG_1, path: "/partner/ais", grossUnits: parseUsdcUnits("9"), payer: PARTNER2_WALLET }),
  );

  ledger.recordSale({ tx: SIG_2, path: "/partner/ais", grossUnits: parseUsdcUnits("6") });
  await ledger.flush();
  ledger.close();

  // 게이트웨이 지갑 불일치 · 누락된 네트워크 · 불가능한 회계 상태(promo>gross, payout>net) 재로드 차단
  assert.throws(() =>
    createRevenueLedger({ filePath: ledgerFile, registry: reg, networkId: net.id, gatewayPayTo: PARTNER_WALLET }),
  );
  const badStateFile = path.join(tmpDir, "bad-state.json");
  const diskData = JSON.parse(fs.readFileSync(ledgerFile, "utf8"));
  diskData.sales[0].promo_applied_units = "999999999";
  fs.writeFileSync(badStateFile, JSON.stringify(diskData));
  assert.throws(() =>
    createRevenueLedger({ filePath: badStateFile, registry: reg, networkId: net.id, gatewayPayTo: GATEWAY_WALLET }),
  );

  // 7. 2단계 예약 · 브로드캐스트 전 영속화 · 타임아웃 보류 복구 · 만료 해제 · 중복 배치 멱등성
  let signCalls = 0;
  let broadcastMode = "pending";
  const reloaded = createRevenueLedger({
    filePath: ledgerFile,
    registry: reg,
    networkId: net.id,
    gatewayPayTo: GATEWAY_WALLET,
    nowFn: () => t0 + 86_400_000,
  });
  const twoPhaseRunner = createPayoutRunner({
    ledger: reloaded,
    net,
    gatewayPayTo: GATEWAY_WALLET,
    prepareTransferFn: async () => {
      signCalls += 1;
      return { tx: SIG_PAYOUT, signedWireBase64: "AQID", lastValidBlockHeight: 500 };
    },
    broadcastTransferFn: async ({ tx, signedWireBase64 }) => {
      assert.equal(tx, SIG_PAYOUT);
      assert.equal(signedWireBase64, "AQID");
      return { state: broadcastMode, tx };
    },
  });

  // 잘못된 batch_id 는 서명/전송 전에 거부
  await assert.rejects(() => twoPhaseRunner({ supplierId: "partner-ais", batchId: "bad batch!" }));
  assert.equal(signCalls, 0);

  // 1차 시도: 브로드캐스트 전 영속화 후 타임아웃(pending) → 예약 유지, 가용 잔액 0
  await assert.rejects(() => twoPhaseRunner({ supplierId: "partner-ais", batchId: "batch-rec-1", amountUnits: 5_000_000n }));
  assert.equal(signCalls, 1);
  assert.equal(reloaded.getSupplier("partner-ais").pending_payout_usdc, "5");
  assert.equal(reloaded.getSupplier("partner-ais").available_unsettled_usdc, "8.6");
  reloaded.close();

  // 프로세스 재시작 후 동일 batch_id 재시도 → 새로 서명하지 않고(signCalls 그대로 1) 기존 서명 대사·확정
  broadcastMode = "confirmed";
  const restarted = createRevenueLedger({
    filePath: ledgerFile,
    registry: reg,
    networkId: net.id,
    gatewayPayTo: GATEWAY_WALLET,
    nowFn: () => t0 + 86_400_000,
  });
  const recoverRunner = createPayoutRunner({
    ledger: restarted,
    net,
    gatewayPayTo: GATEWAY_WALLET,
    prepareTransferFn: async () => {
      signCalls += 1;
      return { tx: SIG_PAYOUT2, signedWireBase64: "BAUG", lastValidBlockHeight: 600 };
    },
    broadcastTransferFn: async ({ tx }) => ({ state: "confirmed", tx }),
  });
  const recovered = await recoverRunner({ supplierId: "partner-ais", batchId: "batch-rec-1", amountUnits: 5_000_000n });
  assert.equal(signCalls, 1);
  assert.equal(recovered.items[0].tx, SIG_PAYOUT);
  assert.equal(restarted.getSupplier("partner-ais").settled_payout_usdc, "5");
  assert.equal(restarted.getSupplier("partner-ais").available_unsettled_usdc, "8.6");

  // 완료된 부분 정산 배치 재시도 → 잔액이 남아 있어도 이중 송금하지 않고 duplicate:true 반환
  const retryDone = await recoverRunner({ supplierId: "partner-ais", batchId: "batch-rec-1", amountUnits: 5_000_000n });
  assert.equal(signCalls, 1);
  assert.equal(retryDone.items[0].duplicate, true);

  // 만료된(expired) 전송은 예약을 안전하게 해제
  const expRunner = createPayoutRunner({
    ledger: restarted,
    net,
    gatewayPayTo: GATEWAY_WALLET,
    prepareTransferFn: async () => ({ tx: SIG_PAYOUT2, signedWireBase64: "BAUG", lastValidBlockHeight: 700 }),
    broadcastTransferFn: async ({ tx }) => ({ state: "expired", tx }),
  });
  await assert.rejects(() =>
    expRunner({ supplierId: "partner-ais", batchId: "batch-exp-1", amountUnits: 2_000_000n, force: true }),
  );
  assert.equal(restarted.getSupplier("partner-ais").pending_payout_usdc, "0");
  assert.equal(restarted.getSupplier("partner-ais").available_unsettled_usdc, "8.6");

  // 8. 다중 공급사 배치 도중 B 가 다른 요청으로 선지급된 경우 → 잠금 후 잔액 재조회로 B 건너뜀(과지급 방지)
  restarted.recordSale({ tx: SIG_5, path: "/partner/b", grossUnits: parseUsdcUnits("10") });
  await restarted.flush();
  const paidCalls = [];
  const staleSafeRunner = createPayoutRunner({
    ledger: restarted,
    net,
    gatewayPayTo: GATEWAY_WALLET,
    transferFn: async ({ supplierId, amountUnits, batchId }) => {
      paidCalls.push({ supplierId, amountUnits, batchId });
      if (supplierId === "partner-ais") {
        // partner-ais 송금 대기 중 다른 요청이 partner-b 전액을 먼저 정산 완료
        const recB = restarted.recordPayout({
          batchId: "concurrent-b-done",
          supplierId: "partner-b",
          payoutWallet: PARTNER2_WALLET,
          amountUnits: 9_000_000n,
          tx: SIG_4,
        });
        await recB.flush;
      }
      return { tx: SIG_PAYOUT2 };
    },
  });
  const multiRes = await staleSafeRunner({ batchId: "multi-1", force: true });
  assert.equal(paidCalls.length, 1);
  assert.equal(paidCalls[0].supplierId, "partner-ais");
  assert.equal(paidCalls[0].batchId, "multi-1:partner-ais");
  assert.equal(multiRes.count, 1);
  restarted.close();

  // 9. 수동 TX 온체인 검증(`verifyOnChainUsdcTransfer`) — 정상 통과 · 금액/수취인 불일치 차단
  const meta = CLUSTER_META.devnet;
  const [srcAta] = await findAssociatedTokenPda({ owner: GATEWAY_WALLET, mint: meta.usdcMint, tokenProgram: TOKEN_PROGRAM_ADDRESS });
  const [dstAta] = await findAssociatedTokenPda({ owner: PARTNER_WALLET, mint: meta.usdcMint, tokenProgram: TOKEN_PROGRAM_ADDRESS });
  const mockRpc = {
    getGenesisHash: () => ({ send: async () => meta.genesis }),
    getTransaction: () => ({
      send: async () => ({
        meta: {
          err: null,
          innerInstructions: [],
          preTokenBalances: [{ accountIndex: 2, mint: meta.usdcMint, owner: PARTNER_WALLET, uiTokenAmount: { amount: "0" } }],
          postTokenBalances: [{ accountIndex: 2, mint: meta.usdcMint, owner: PARTNER_WALLET, uiTokenAmount: { amount: "5000000" } }],
        },
        transaction: {
          message: {
            accountKeys: [GATEWAY_WALLET, srcAta, dstAta],
            instructions: [
              {
                program: "spl-token",
                parsed: {
                  type: "transferChecked",
                  info: {
                    source: srcAta,
                    destination: dstAta,
                    mint: meta.usdcMint,
                    authority: GATEWAY_WALLET,
                    tokenAmount: { amount: "5000000" },
                  },
                },
              },
            ],
          },
        },
      }),
    }),
  };
  const verifiedManual = await verifyOnChainUsdcTransfer({
    networkKey: "devnet",
    rpc: mockRpc,
    tx: SIG_PAYOUT,
    expectedGatewayAddress: GATEWAY_WALLET,
    recipientAddress: PARTNER_WALLET,
    amountUnits: 5_000_000n,
  });
  assert.equal(verifiedManual.ok, true);
  await assert.rejects(() =>
    verifyOnChainUsdcTransfer({
      networkKey: "devnet",
      rpc: mockRpc,
      tx: SIG_PAYOUT,
      expectedGatewayAddress: GATEWAY_WALLET,
      recipientAddress: PARTNER_WALLET,
      amountUnits: 9_000_000n,
    }),
  );

  // 10. 외부 공급사 + LEDGER_FILE 미설정 시 시작 거부(명시 allowMemoryLedger 없이 불가)
  const mockFac = {
    getSupported: async () => ({
      kinds: [{ x402Version: 2, scheme: "exact", network: net.id, extra: { feePayer: "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5" } }],
      extensions: [],
      signers: {},
    }),
    verify: async () => ({ isValid: true, payer: PARTNER2_WALLET }),
    settle: async () => ({ success: true, network: net.id, transaction: nextTx, payer: PARTNER2_WALLET }),
  };
  let nextTx = SIG_3;
  assert.throws(() =>
    createApp({
      net,
      payTo: GATEWAY_WALLET,
      facilitatorClient: mockFac,
      suppliers: [{ id: "ext-1", billing_mode: "partner_api", payout_wallet: PARTNER_WALLET, routes: ["/busan-arrival-brief"] }],
    }),
  );
  // 메인넷에서는 allowMemoryLedger=true 여도 외부 공급사 메모리 원장 시작 거부
  assert.throws(
    () =>
      createApp({
        net: resolveNetwork("mainnet"),
        payTo: GATEWAY_WALLET,
        allowMemoryLedger: true,
        facilitatorClient: mockFac,
        suppliers: [{ id: "ext-1", billing_mode: "partner_api", payout_wallet: PARTNER_WALLET, routes: ["/busan-arrival-brief"] }],
      }),
    /메인넷.*LEDGER_FILE/,
  );

  // 11. HTTP 통합: 쓰기 장애 시 /ready 503 + 신규 정산 차단 + /settlements/flush 복구 + 엄격 JSON 제어 + /directory 미인증 기본
  let failWrite = true;
  let settleCalls = 0;
  const httpLedgerFile = path.join(tmpDir, "http-ledger.json");
  const httpInst = createApp({
    net,
    payTo: GATEWAY_WALLET,
    ledgerFile: httpLedgerFile,
    facilitatorClient: {
      ...mockFac,
      settle: async () => {
        settleCalls += 1;
        return { success: true, network: net.id, transaction: nextTx, payer: PARTNER2_WALLET };
      },
    },
    writeAtomicFn: (fp, data, cap) => {
      if (failWrite) throw new Error("disk full");
      fs.writeFileSync(fp, `${JSON.stringify(data)}\n`);
      return Buffer.byteLength(JSON.stringify(data), "utf8");
    },
    adminApiToken: "secret-admin-token-1234",
    suppliers: [
      {
        id: "partner-brief",
        name: "외부 브리핑 파트너",
        billing_mode: "partner_api",
        payout_wallet: PARTNER_WALLET,
        min_payout_usdc: "0.05",
        routes: ["/busan-arrival-brief"],
      },
    ],
    waveData: async () => ({ source: "kma", stations: [{ id: "22104", name: "거제도", wave_height_m: 1.0 }] }),
    tideData: async () => ({ source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "06:00", height_cm: 120 }] }),
    congestionData: async () => ({ source: "mof", summary: { fetched_vessels: 5 }, anchorages: [], terminals: [{ name: "신항" }] }),
    payoutTransfer: async () => ({ tx: SIG_4 }),
  });

  const srv = http.createServer(httpInst.app);
  await new Promise((resolve) => srv.listen(0, "127.0.0.1", resolve));
  const base = `http://127.0.0.1:${srv.address().port}`;
  try {
    // /directory 는 검증 결과 없이 domain_verified:true 를 주장하지 않음
    const dir = await (await fetch(`${base}/directory`)).json();
    assert.equal(dir.providers[0].domain_verified, false);
    assert.equal(dir.providers[0].org_domain, "");

    const req402 = await fetch(`${base}/busan-arrival-brief`);
    const pr = JSON.parse(Buffer.from(req402.headers.get("payment-required"), "base64").toString("utf8"));
    const payHdr = Buffer.from(
      JSON.stringify({ x402Version: 2, resource: pr.resource, accepted: pr.accepts[0], payload: { transaction: "AAAA" } }),
    ).toString("base64");

    // 1차 결제: 온체인 정산 성공 후 디스크 쓰기 실패 → 구매자 200 응답은 보존, /ready 503, 2차 결제는 정산 중단!
    const ok1 = await fetch(`${base}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": payHdr } });
    assert.equal(ok1.status, 200);
    assert.equal(settleCalls, 1);
    const readyFail = await fetch(`${base}/ready`);
    assert.equal(readyFail.status, 503);

    nextTx = SIG_2;
    const blocked2 = await fetch(`${base}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": payHdr } });
    assert.notEqual(blocked2.status, 200);
    assert.equal(settleCalls, 1); // 신규 정산 실행 안 됨

    // 디스크 복구 후 /settlements/flush → 정상 복귀 + 1차 거래 영속화 완료
    failWrite = false;
    const flushRes = await fetch(`${base}/settlements/flush`, {
      method: "POST",
      headers: { Authorization: "Bearer secret-admin-token-1234" },
    });
    assert.equal(flushRes.status, 200);
    assert.equal((await fetch(`${base}/ready`)).status, 200);

    // 잘못된 문자열 boolean("false")·모순 옵션 거부
    const badCtrl = await fetch(`${base}/settlements/payout`, {
      method: "POST",
      headers: { Authorization: "Bearer secret-admin-token-1234", "Content-Type": "application/json" },
      body: JSON.stringify({ supplier_id: "partner-brief", execute: "false" }),
    });
    assert.equal(badCtrl.status, 400);

    const execRes = await fetch(`${base}/settlements/payout`, {
      method: "POST",
      headers: { Authorization: "Bearer secret-admin-token-1234", "Content-Type": "application/json" },
      body: JSON.stringify({ supplier_id: "partner-brief", execute: true, batch_id: "http-batch-1" }),
    });
    assert.equal(execRes.status, 200);
    assert.equal((await execRes.json()).items[0].tx, SIG_4);
  } finally {
    await httpInst.beginShutdown(10).catch(() => {});
    srv.close();
  }

  // 16 MiB 쓰기 상한(테스트용 400 B 캡) 초과 시 원장 기록 차단 + 동시 용량 예약 확인
  const tinyFile = path.join(tmpDir, "tiny-ledger.json");
  const tinyLedger = createRevenueLedger({
    filePath: tinyFile,
    registry: reg,
    networkId: net.id,
    gatewayPayTo: GATEWAY_WALLET,
    maxLedgerBytes: 400,
  });
  try {
    const cap1 = tinyLedger.reserveSaleCapacity(300);
    assert.ok(cap1);
    assert.equal(tinyLedger.reserveSaleCapacity(200), null); // 동시 초과 예약 차단
    cap1();
    assert.throws(() => tinyLedger.recordSale({ tx: SIG_1, path: "/partner/ais", grossUnits: parseUsdcUnits("1") }));
    assert.equal(tinyLedger.isHealthy(), false);
  } finally {
    tinyLedger.close();
  }

  // 비과세·요율 불일치 원장 재로드 차단 + 수동 예약 모드 교차 재시도 차단
  const badFeeFile = path.join(tmpDir, "bad-fee.json");
  const badFeeDoc = JSON.parse(fs.readFileSync(ledgerFile, "utf8"));
  badFeeDoc.sales[0].taxable_fee_bps = 9999;
  fs.writeFileSync(badFeeFile, JSON.stringify(badFeeDoc));
  assert.throws(() =>
    createRevenueLedger({ filePath: badFeeFile, registry: reg, networkId: net.id, gatewayPayTo: GATEWAY_WALLET }),
  );

  const modeLedger = createRevenueLedger({ registry: reg, networkId: net.id, gatewayPayTo: GATEWAY_WALLET, nowFn: () => t0 + 86_400_000 });
  modeLedger.recordSale({ tx: SIG_1, path: "/partner/b", grossUnits: parseUsdcUnits("5") });
  modeLedger.reservePayout({
    batchId: "manual-pending-1",
    supplierId: "partner-b",
    payoutWallet: PARTNER2_WALLET,
    amountUnits: 1_000_000n,
    mode: "manual_recorded",
    manualTx: SIG_PAYOUT,
  });
  const modeRunner = createPayoutRunner({
    ledger: modeLedger,
    net,
    gatewayPayTo: GATEWAY_WALLET,
    prepareTransferFn: async () => ({ tx: SIG_PAYOUT2, signedWireBase64: "AA==", lastValidBlockHeight: 100 }),
    broadcastTransferFn: async ({ tx }) => ({ state: "confirmed", tx }),
    verifyManualTxFn: async () => {
      throw new Error("invalid_manual_tx");
    },
  });
  // 수동 예약을 execute 모드로 재시도하면 차단되어야 한다(자동 확정 경로 우회 불가)
  await assert.rejects(() => modeRunner({ supplierId: "partner-b", batchId: "manual-pending-1", amountUnits: 1_000_000n }));

  // 12. 정산 확정·만료·복구 회귀 방지: processed+err 보류 · minimumLedgerSlot 만료 가드 · RPC owner 누락 비확정 · 접두사 정확 일치 · 다중 공급사 복구+잔여 처리
  const { broadcastAndConfirmPayout } = await import("../lib/payout-chain.mjs");
  const processedErrRpc = {
    getGenesisHash: () => ({ send: async () => meta.genesis }),
    getSignatureStatuses: () => ({ send: async () => ({ context: { slot: 200 }, value: [{ err: { InstructionError: [0, "Custom"] }, confirmationStatus: "processed" }] }) }),
  };
  const procRes = await broadcastAndConfirmPayout({
    networkKey: "devnet",
    rpc: processedErrRpc,
    tx: SIG_PAYOUT,
    confirmDeadlineMs: 20,
    pollIntervalMs: 5,
  });
  assert.equal(procRes.state, "pending");

  // RPC 이력 보관 슬롯(minimumLedgerSlot=150)이 signSlot(100)보다 크면 만료로 확정하지 않고 pending 유지
  const prunedRpc = {
    getGenesisHash: () => ({ send: async () => meta.genesis }),
    getSignatureStatuses: () => ({ send: async () => ({ context: { slot: 500 }, value: [null] }) }),
    getBlockHeight: () => ({ send: async () => 999 }),
    getEpochInfo: () => ({ send: async () => ({ blockHeight: 999, absoluteSlot: 490 }) }),
    minimumLedgerSlot: () => ({ send: async () => 150 }),
  };
  const prunedRes = await broadcastAndConfirmPayout({
    networkKey: "devnet",
    rpc: prunedRpc,
    tx: SIG_PAYOUT,
    lastValidBlockHeight: 500,
    signSlot: 100,
    confirmDeadlineMs: 20,
    pollIntervalMs: 5,
  });
  assert.equal(prunedRes.state, "pending");

  // 수동 TX 검증: owner 메타데이터 누락은 비확정(definitive !== true) 오류로 예약 보존
  const noOwnerRpc = {
    getGenesisHash: () => ({ send: async () => meta.genesis }),
    getTransaction: () => ({
      send: async () => ({
        meta: {
          err: null,
          innerInstructions: [],
          preTokenBalances: [{ accountIndex: 2, mint: meta.usdcMint, uiTokenAmount: { amount: "0" } }],
          postTokenBalances: [{ accountIndex: 2, mint: meta.usdcMint, uiTokenAmount: { amount: "5000000" } }],
        },
        transaction: {
          message: {
            accountKeys: [GATEWAY_WALLET, srcAta, dstAta],
            instructions: [
              {
                program: "spl-token",
                parsed: {
                  type: "transferChecked",
                  info: { source: srcAta, destination: dstAta, mint: meta.usdcMint, authority: GATEWAY_WALLET, tokenAmount: { amount: "5000000" } },
                },
              },
            ],
          },
        },
      }),
    }),
  };
  await assert.rejects(
    () =>
      verifyOnChainUsdcTransfer({
        networkKey: "devnet",
        rpc: noOwnerRpc,
        tx: SIG_PAYOUT,
        expectedGatewayAddress: GATEWAY_WALLET,
        recipientAddress: PARTNER_WALLET,
        amountUnits: 5_000_000n,
      }),
    (err) => err?.definitive !== true,
  );

  // 배치 접두사 정확 일치(settle != settle:daily:partner-b) 및 다중 공급사 재시도 금액 검증 + 잔여 공급사 완료
  const multiLedger = createRevenueLedger({ registry: reg, networkId: net.id, gatewayPayTo: GATEWAY_WALLET, nowFn: () => t0 + 86_400_000 });
  multiLedger.recordSale({ tx: SIG_1, path: "/partner/ais", grossUnits: parseUsdcUnits("3") });
  multiLedger.recordSale({ tx: SIG_2, path: "/partner/b", grossUnits: parseUsdcUnits("3") });
  multiLedger.reservePayout({
    batchId: "settle:daily:partner-b",
    supplierId: "partner-b",
    payoutWallet: PARTNER2_WALLET,
    amountUnits: 500_000n,
  });
  assert.equal(multiLedger.getPendingByBatchPrefix("settle").length, 0);
  assert.equal(multiLedger.getPendingByBatchPrefix("settle:daily").length, 1);
  multiLedger.releasePendingPayout({ batchId: "settle:daily:partner-b" });

  let firstPending = true;
  const multiRetryRunner = createPayoutRunner({
    ledger: multiLedger,
    net,
    gatewayPayTo: GATEWAY_WALLET,
    prepareTransferFn: async ({ supplierId }) => ({
      tx: supplierId === "partner-ais" ? SIG_PAYOUT : SIG_PAYOUT2,
      signedWireBase64: "AA==",
      lastValidBlockHeight: 500,
      signSlot: 100,
    }),
    broadcastTransferFn: async ({ supplierId, tx }) => {
      if (supplierId === "partner-ais" && firstPending) {
        firstPending = false;
        return { state: "pending", tx };
      }
      return { state: "confirmed", tx };
    },
  });
  await assert.rejects(() => multiRetryRunner({ batchId: "batch-both", amountUnits: 2_000_000n, force: true }));
  // 재시도 시 요청 금액 불일치는 송금 전 거부
  await assert.rejects(() => multiRetryRunner({ batchId: "batch-both", amountUnits: 1_000_000n, force: true }));
  // 일치 금액으로 재시도하면 pending 공급사 복구 + 남은 공급사까지 모두 처리
  const bothRes = await multiRetryRunner({ batchId: "batch-both", amountUnits: 2_000_000n, force: true });
  assert.equal(bothRes.count, 2);
  assert.deepEqual(bothRes.items.map((x) => x.supplier_id).sort(), ["partner-ais", "partner-b"]);

  // 13. RPC 불완전 응답 및 형제 배치 검증: value:[] / minimumLedgerSlot:null 만료 금지 · preTokenBalances 누락 보류 · 완료된 형제 배치 금액 충돌 거부
  const emptyValsRpc = {
    getGenesisHash: () => ({ send: async () => meta.genesis }),
    getSignatureStatuses: () => ({ send: async () => ({ context: { slot: 500 }, value: [] }) }),
    getBlockHeight: () => ({ send: async () => 999 }),
    getEpochInfo: () => ({ send: async () => ({ blockHeight: 999, absoluteSlot: 490 }) }),
    minimumLedgerSlot: () => ({ send: async () => 50 }),
  };
  assert.equal(
    (await broadcastAndConfirmPayout({ networkKey: "devnet", rpc: emptyValsRpc, tx: SIG_PAYOUT, lastValidBlockHeight: 500, signSlot: 100, confirmDeadlineMs: 20, pollIntervalMs: 5 })).state,
    "pending",
  );
  const nullMinLedgerRpc = {
    ...emptyValsRpc,
    getSignatureStatuses: () => ({ send: async () => ({ context: { slot: 500 }, value: [null] }) }),
    minimumLedgerSlot: () => ({ send: async () => null }),
  };
  assert.equal(
    (await broadcastAndConfirmPayout({ networkKey: "devnet", rpc: nullMinLedgerRpc, tx: SIG_PAYOUT, lastValidBlockHeight: 500, signSlot: 100, confirmDeadlineMs: 20, pollIntervalMs: 5 })).state,
    "pending",
  );
  const noPreBalRpc = {
    getGenesisHash: () => ({ send: async () => meta.genesis }),
    getTransaction: () => ({
      send: async () => ({
        meta: {
          err: null,
          innerInstructions: [],
          postTokenBalances: [{ accountIndex: 2, mint: meta.usdcMint, owner: PARTNER_WALLET, uiTokenAmount: { amount: "4000000" } }],
        },
        transaction: {
          message: {
            accountKeys: [GATEWAY_WALLET, srcAta, dstAta],
            instructions: [{ program: "spl-token", parsed: { type: "transferChecked", info: { source: srcAta, destination: dstAta, mint: meta.usdcMint, authority: GATEWAY_WALLET, tokenAmount: { amount: "1000000" } } } }],
          },
        },
      }),
    }),
  };
  await assert.rejects(
    () => verifyOnChainUsdcTransfer({ networkKey: "devnet", rpc: noPreBalRpc, tx: SIG_PAYOUT, expectedGatewayAddress: GATEWAY_WALLET, recipientAddress: PARTNER_WALLET, amountUnits: 1_000_000n }),
    (err) => err?.definitive !== true,
  );
  // 완료된 형제 배치(partner-ais: 1 USDC)가 있는 상태에서 같은 batch_id로 다른 금액(2 USDC) 재시도 시 거부
  const siblingLedger = createRevenueLedger({ registry: reg, networkId: net.id, gatewayPayTo: GATEWAY_WALLET, nowFn: () => t0 + 86_400_000 });
  siblingLedger.recordSale({ tx: SIG_1, path: "/partner/ais", grossUnits: parseUsdcUnits("3") });
  siblingLedger.recordSale({ tx: SIG_2, path: "/partner/b", grossUnits: parseUsdcUnits("3") });
  let failB = true;
  const siblingRunner = createPayoutRunner({
    ledger: siblingLedger,
    net,
    gatewayPayTo: GATEWAY_WALLET,
    prepareTransferFn: async ({ supplierId }) => {
      if (supplierId === "partner-b" && failB) { failB = false; throw new Error("prep fail"); }
      return { tx: supplierId === "partner-ais" ? SIG_PAYOUT : SIG_PAYOUT2, signedWireBase64: "AA==", lastValidBlockHeight: 500, signSlot: 100 };
    },
    broadcastTransferFn: async ({ tx }) => ({ state: "confirmed", tx }),
  });
  await assert.rejects(() => siblingRunner({ batchId: "sib-batch", amountUnits: 1_000_000n, force: true }));
  await assert.rejects(() => siblingRunner({ batchId: "sib-batch", amountUnits: 2_000_000n, force: true }));

  console.log("fee-ledger & supplier-payout ok");
} finally {
  fs.rmSync(tmpDir, { recursive: true, force: true });
}
