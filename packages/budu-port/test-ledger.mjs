// budu-port x402 수수료(10% · 도메인 인증 프로모션 0%) 원장 및 공급사 정산 단위·통합 확인.
import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

process.env.BUDU_PORT_NO_LISTEN = "1";
const {
  calculateFeeSplit,
  createApp,
  createPayoutRunner,
  createRevenueLedger,
  createSupplierRegistry,
  formatUsdcUnits,
  normalizeSupplier,
  parseUsdcUnits,
  planSupplierPayouts,
  resolveNetwork,
  verifySupplierDomain,
} = await import("./server.mjs");

const GATEWAY_WALLET = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk";
const PARTNER_WALLET = "FTJv216m3TxgSpVJK5sr7JfoXCuUB8Wsnmyb4D7Bciww";
const PARTNER2_WALLET = "Fu3EW25qJEQPpmCt97UqjBuEYdkkkfmxqVN8RXJxq6ei";

const SIG_1 = "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";
const SIG_2 = "3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu";
const SIG_3 = "5uBETEMXneBiEx5Qj29Cg8zoR7cMpVg7WAK3Lag3aApygmCrsV7dGmMWWnwxZirp6jVUKcikt21j3Z2qTSNKGdPW";
const SIG_4 = "2AeZpThyMu74ryLdB8c2ydEkbHyUvDSnKm1BSEw7gsw7FjqyVqN69CZa13a8SXg9uhta7xWC8nsbfcz3p57PRop";
const SIG_PAYOUT = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";

// 1. USDC 정수 마이크로단위 파싱·포맷
assert.equal(parseUsdcUnits("$0.06"), 60_000n);
assert.equal(parseUsdcUnits("100 USDC"), 100_000_000n);
assert.equal(parseUsdcUnits("0.000001"), 1n);
assert.equal(formatUsdcUnits(60_000n), "0.06");
assert.equal(formatUsdcUnits(100_000_000n), "100");
assert.equal(formatUsdcUnits(0n), "0");
assert.throws(() => parseUsdcUnits("-1"));
assert.throws(() => parseUsdcUnits("0.1234567"));
assert.throws(() => parseUsdcUnits("1e6"));

// 2. 수수료·프로모션 순수 계산기 검증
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
assert.equal(pubSplit.supplier_net_units, 0n);
assert.equal(pubSplit.reason, "public_raw_free");

const ownBrief = normalizeSupplier({
  id: "brief",
  name: "부두 자체 브리핑",
  billing_mode: "processed_brief",
  gateway_owned: true,
  payout_wallet: GATEWAY_WALLET,
  routes: ["/busan-arrival-brief"],
});
const ownSplit = calculateFeeSplit({ supplier: ownBrief, grossUnits: 60_000n, nowMs: t0 });
assert.equal(ownSplit.fee_units, 0n);
assert.equal(ownSplit.gateway_direct_units, 60_000n);
assert.equal(ownSplit.supplier_net_units, 0n);
assert.equal(ownSplit.reason, "gateway_direct_revenue");

// 도메인 인증 파트너: 첫 100 USDC · 90일 이내 0% → 경계(99.98 + 0.06) 분할 → 90일 경과 후 10%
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
assert.equal(p1.supplier_net_units, parseUsdcUnits("99.98"));
assert.equal(p1.promo_applied_units, parseUsdcUnits("99.98"));
assert.equal(p1.reason, "promo_domain_verified");

const p2 = calculateFeeSplit({
  supplier: verifiedPartner,
  grossUnits: parseUsdcUnits("0.06"),
  cumulativePromoUnits: p1.promo_applied_units,
  nowMs: t0 + 10 * 86_400_000,
});
assert.equal(p2.promo_applied_units, parseUsdcUnits("0.02"));
assert.equal(p2.taxable_units, parseUsdcUnits("0.04"));
assert.equal(p2.fee_units, 4_000n); // 0.04 * 10% = 0.004 USDC
assert.equal(p2.supplier_net_units, 56_000n);
assert.equal(p2.reason, "promo_cap_split");

// 90일 만료 시 프로모션 한도가 남아 있어도 즉시 10%
const pExpired = calculateFeeSplit({
  supplier: verifiedPartner,
  grossUnits: parseUsdcUnits("1.00"),
  cumulativePromoUnits: 0n,
  nowMs: t0 + 91 * 86_400_000,
});
assert.equal(pExpired.promo_applied_units, 0n);
assert.equal(pExpired.fee_units, 100_000n);
assert.equal(pExpired.supplier_net_units, 900_000n);
assert.equal(pExpired.reason, "standard_10pct");

// 핵심 파트너 개별 예외율(5%, 프로모션 한도 250 USDC)
const vipPartner = normalizeSupplier({
  id: "vip-carbon",
  name: "핵심 탄소 파트너",
  billing_mode: "partner_api",
  payout_wallet: PARTNER2_WALLET,
  fee_bps: 500,
  promo_cap_usdc: "250",
  promo_days: 180,
  routes: ["/partner/carbon"],
});
const vipSplit = calculateFeeSplit({ supplier: vipPartner, grossUnits: parseUsdcUnits("10"), nowMs: t0 });
assert.equal(vipSplit.fee_units, 500_000n); // 5%
assert.equal(vipSplit.supplier_net_units, 9_500_000n);
assert.equal(vipSplit.reason, "custom_override");

// 3. 공급사 도메인 검증(`/.well-known/budu.json`, 리다이렉트·지갑 불일치 차단)
const okDomain = await verifySupplierDomain({
  domain: "https://ais.example.com/",
  payoutWallet: PARTNER_WALLET,
  fetchImpl: async () =>
    new Response(JSON.stringify({ v: 1, name: "AIS Co", wallets: [PARTNER_WALLET] }), { status: 200 }),
});
assert.equal(okDomain.ok, true);
assert.equal(okDomain.name, "AIS Co");

const redirectDomain = await verifySupplierDomain({
  domain: "ais.example.com",
  payoutWallet: PARTNER_WALLET,
  fetchImpl: async () => new Response("", { status: 302 }),
});
assert.equal(redirectDomain.ok, false);
assert.equal(redirectDomain.state, "redirect");

const ipDomain = await verifySupplierDomain({
  domain: "10.0.0.1",
  payoutWallet: PARTNER_WALLET,
  fetchImpl: async () => {
    throw new Error("should not fetch IP");
  },
});
assert.equal(ipDomain.state, "invalid_domain");

// 4. 영속 원장 저장·재로드·멱등성·손상 fail-closed·정산 배치
const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "budu-port-ledger-"));
try {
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
    ],
  });

  const ledger = createRevenueLedger({
    filePath: ledgerFile,
    registry: reg,
    networkId: net.id,
    gatewayPayTo: GATEWAY_WALLET,
    nowFn: () => t0 + 86_400_000,
  });

  const r1 = ledger.recordSale({ tx: SIG_1, path: "/partner/ais", grossUnits: parseUsdcUnits("8") });
  assert.equal(r1.recorded, true);
  assert.equal(r1.entry.fee_units, "0"); // 프로모션 0%
  // 동일 TX 중복 기록 방지
  const r1Dup = ledger.recordSale({ tx: SIG_1, path: "/partner/ais", grossUnits: parseUsdcUnits("8") });
  assert.equal(r1Dup.recorded, false);
  assert.equal(r1Dup.duplicate, true);

  // 경계 돌파: 남은 2 USDC 0% + 초과 4 USDC 10% = 0.4 USDC 수수료, 5.6 USDC 공급사 몫
  const r2 = ledger.recordSale({ tx: SIG_2, path: "/partner/ais", grossUnits: parseUsdcUnits("6") });
  assert.equal(r2.entry.fee_units, "400000");
  assert.equal(r2.entry.supplier_net_units, "5600000");
  await ledger.flush();

  // 재시작 복원 검증
  const reloaded = createRevenueLedger({
    filePath: ledgerFile,
    registry: reg,
    networkId: net.id,
    gatewayPayTo: GATEWAY_WALLET,
    nowFn: () => t0 + 86_400_000,
  });
  const sup = reloaded.getSupplier("partner-ais");
  assert.equal(sup.sale_count, 2);
  assert.equal(sup.gross_usdc, "14");
  assert.equal(sup.fee_usdc, "0.4");
  assert.equal(sup.supplier_net_usdc, "13.6");
  assert.equal(sup.unsettled_usdc, "13.6");
  assert.equal(sup.eligible_for_payout, true);

  // 정산 계획 & 온체인 전송 실행(모의) & 초과 지급 차단
  const plan = planSupplierPayouts({ ledger: reloaded, gatewayPayTo: GATEWAY_WALLET });
  assert.equal(plan.length, 1);
  assert.equal(plan[0].amount_usdc, "13.6");

  const runPayout = createPayoutRunner({
    ledger: reloaded,
    net,
    gatewayPayTo: GATEWAY_WALLET,
    transferFn: async ({ recipientAddress, amountUnits }) => {
      assert.equal(recipientAddress, PARTNER_WALLET);
      assert.equal(amountUnits, 13_600_000n);
      return { tx: SIG_PAYOUT };
    },
  });
  const paid = await runPayout({ supplierId: "partner-ais", batchId: "batch-2026-12-01" });
  assert.equal(paid.dry_run, false);
  assert.equal(paid.count, 1);
  assert.equal(paid.items[0].tx, SIG_PAYOUT);
  assert.equal(reloaded.getSupplier("partner-ais").unsettled_usdc, "0");

  // 동일 batchId 재기록은 멱등 반환, 다른 금액은 충돌 오류
  const dupPayout = reloaded.recordPayout({
    batchId: "batch-2026-12-01",
    supplierId: "partner-ais",
    payoutWallet: PARTNER_WALLET,
    amountUnits: 13_600_000n,
    tx: SIG_PAYOUT,
  });
  assert.equal(dupPayout.duplicate, true);
  assert.throws(() =>
    reloaded.recordPayout({
      batchId: "batch-2026-12-01",
      supplierId: "partner-ais",
      payoutWallet: PARTNER_WALLET,
      amountUnits: 1_000_000n,
      tx: SIG_PAYOUT,
    }),
  );

  // 네트워크 불일치 및 손상된 원장 파일 fail-closed
  assert.throws(() =>
    createRevenueLedger({
      filePath: ledgerFile,
      registry: reg,
      networkId: resolveNetwork("mainnet").id,
      gatewayPayTo: GATEWAY_WALLET,
    }),
  );
  const brokenFile = path.join(tmpDir, "broken.json");
  fs.writeFileSync(brokenFile, "{bad json");
  assert.throws(() => createRevenueLedger({ filePath: brokenFile, registry: reg, networkId: net.id }));

  // 5. HTTP 통합: Pay-on-Success 미정산은 원장 0건, 정산 완료 시 /stats·/directory·/settlements 반영
  let briefFail = true;
  let nextTx = SIG_3;
  const mockFac = {
    getSupported: async () => ({
      kinds: [{ x402Version: 2, scheme: "exact", network: net.id, extra: { feePayer: "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5" } }],
      extensions: [],
      signers: {},
    }),
    verify: async () => ({ isValid: true, payer: PARTNER2_WALLET }),
    settle: async () => ({ success: true, network: net.id, transaction: nextTx, payer: PARTNER2_WALLET }),
  };

  const httpInst = createApp({
    net,
    payTo: GATEWAY_WALLET,
    facilitatorClient: mockFac,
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
    waveData: async () => {
      if (briefFail) throw new Error("upstream down");
      return { source: "kma", stations: [{ id: "22104", name: "거제도", wave_height_m: 1.0 }] };
    },
    tideData: async () => ({ source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "06:00", height_cm: 120 }] }),
    congestionData: async () => ({
      source: "mof",
      summary: { fetched_vessels: 5 },
      anchorages: [],
      terminals: [{ name: "신항" }],
    }),
    payoutTransfer: async () => ({ tx: SIG_4 }),
  });

  const srv = http.createServer(httpInst.app);
  await new Promise((resolve) => srv.listen(0, "127.0.0.1", resolve));
  const base = `http://127.0.0.1:${srv.address().port}`;
  try {
    const req402 = await fetch(`${base}/busan-arrival-brief`);
    const pr = JSON.parse(Buffer.from(req402.headers.get("payment-required"), "base64").toString("utf8"));
    const payHdr = Buffer.from(
      JSON.stringify({ x402Version: 2, resource: pr.resource, accepted: pr.accepts[0], payload: { transaction: "AAAA" } }),
    ).toString("base64");

    // 업스트림 실패(502) -> 미정산 -> 원장 sale_count = 0
    const failRes = await fetch(`${base}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": payHdr } });
    assert.equal(failRes.status, 502);
    let stats = await (await fetch(`${base}/stats`)).json();
    assert.equal(stats.revenue.sale_count, 0);

    // 업스트림 정상 -> 200 정산 -> 원장 0.06 USDC 중 수수료 0.006 / 공급사 0.054
    briefFail = false;
    const okRes = await fetch(`${base}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": payHdr } });
    assert.equal(okRes.status, 200);

    stats = await (await fetch(`${base}/stats`)).json();
    assert.equal(stats.revenue.sale_count, 1);
    assert.equal(stats.revenue.total_gross_usdc, "0.06");
    assert.equal(stats.revenue.total_fee_usdc, "0.006");
    assert.equal(stats.revenue.total_supplier_net_usdc, "0.054");
    assert.equal(stats.revenue.total_unsettled_usdc, "0.054");

    // /directory 스키마 확인
    const dir = await (await fetch(`${base}/directory`)).json();
    assert.equal(dir.v, 1);
    assert.equal(dir.fee_policy.default_fee_bps, 1000);
    assert.equal(dir.providers[0].port_code, "KRPUS");

    // /settlements 인증 차단(401) 및 통과(200) -> 정산 실행
    assert.equal((await fetch(`${base}/settlements`)).status, 401);
    assert.equal((await fetch(`${base}/settlements`, { headers: { Authorization: "Bearer wrong" } })).status, 401);
    const settleRes = await fetch(`${base}/settlements`, {
      headers: { Authorization: "Bearer secret-admin-token-1234" },
    });
    assert.equal(settleRes.status, 200);
    const settleJson = await settleRes.json();
    assert.equal(settleJson.recent_sales.length, 1);

    const execRes = await fetch(`${base}/settlements/payout`, {
      method: "POST",
      headers: {
        Authorization: "Bearer secret-admin-token-1234",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ supplier_id: "partner-brief", execute: true, batch_id: "http-batch-1" }),
    });
    assert.equal(execRes.status, 200);
    const execJson = await execRes.json();
    assert.equal(execJson.dry_run, false);
    assert.equal(execJson.items[0].tx, SIG_4);

    const afterStats = await (await fetch(`${base}/stats`)).json();
    assert.equal(afterStats.revenue.total_unsettled_usdc, "0");
    assert.equal(afterStats.revenue.total_settled_payout_usdc, "0.054");
  } finally {
    srv.close();
  }

  // ADMIN_API_TOKEN 미설정 시 /settlements 403 fail-closed
  const lockedInst = createApp({ net, payTo: GATEWAY_WALLET, facilitatorClient: mockFac });
  const lockedSrv = http.createServer(lockedInst.app);
  await new Promise((resolve) => lockedSrv.listen(0, "127.0.0.1", resolve));
  try {
    const r = await fetch(`http://127.0.0.1:${lockedSrv.address().port}/settlements`);
    assert.equal(r.status, 403);
  } finally {
    lockedSrv.close();
  }

  console.log("fee-ledger & supplier-payout ok");
} finally {
  fs.rmSync(tmpDir, { recursive: true, force: true });
}
