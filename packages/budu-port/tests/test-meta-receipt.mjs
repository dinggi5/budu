// budu-port 응답 메타 영수증(verify_url · source_hash · 확장 훅 · writeHead 경계) 단위/통합 확인.
import assert from "node:assert/strict";
import { AsyncLocalStorage } from "node:async_hooks";
import crypto from "node:crypto";
import http from "node:http";
import express from "express";

process.env.BUDU_PORT_NO_LISTEN = "1";
const {
  ALL_DATA_PATHS,
  arrivalBrief,
  buildSourceAudit,
  buildVerifyUrl,
  createApp,
  parseKstMs,
  resolveNetwork,
  runAttestationHooks,
  SOURCE_HASH_HEADER,
  SUPPORTED_PROOF_HOOKS,
  VERIFY_URL_HEADER,
} = await import("../server.mjs");
const { createPaidGuardMiddleware } = await import("../lib/x402.mjs");

const validSig = "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";

// 1. 메인넷·데브넷 공식 verify_url 형식
assert.equal(buildVerifyUrl(validSig, "mainnet"), `https://dinggi5.github.io/budu/#tx=${validSig}`);
assert.equal(buildVerifyUrl(validSig, "devnet"), `https://dinggi5.github.io/budu/#tx=${validSig}&net=devnet`);

// 2. 비 UTF-8 원문 바이트가 디코딩·재인코딩으로 손상되지 않고 실제 수신 바이트 그대로 해시돼야 한다
{
  const rawBytes = Buffer.from([0x23, 0x20, 0x80, 0xff, 0x0a, 0x31, 0x32, 0x33]);
  const expectedSha = crypto.createHash("sha256").update(rawBytes).digest("hex");
  const decodedSha = crypto.createHash("sha256").update(Buffer.from(rawBytes.toString("utf8"), "utf8")).digest("hex");
  assert.notEqual(expectedSha, decodedSha, "비 UTF-8 바이트는 UTF-8 왕복 시 해시가 달라져야 한다");
  const audit = buildSourceAudit({
    source: "kma",
    provider: "KMA",
    collectedAt: "2026-12-08T06:00:00.000Z",
    parts: [{ id: "kma:22104", raw: rawBytes }],
  });
  assert.equal(audit.source_hash, expectedSha);
  assert.equal(audit.sources[0].bytes, rawBytes.byteLength);
  assert.equal(audit.raw_captured, true);
}

// 3. 혼합 실데이터+샘플 브리핑에서 has_sample=true, 감사 객체 없는 공급자는 raw_captured=false 대체 해시 포함
{
  const liveWave = {
    source: "kma",
    provider: "KMA",
    stations: [{ id: "22104", name: "거제도 부이", wave_height_m: 1.2 }],
  };
  const sampleTide = {
    source: "sample",
    provider: "sample-tide",
    date: "2026-12-08",
    events: [{ type: "high", time: "04:00", height_cm: 100 }],
  };
  const liveCongestion = {
    source: "mof",
    provider: "MOF",
    summary: { fetched_vessels: 1 },
    anchorages: [],
    terminals: [],
  };
  const briefA = await arrivalBrief(
    async () => liveWave,
    async () => sampleTide,
    async () => liveCongestion,
  );
  const briefB = await arrivalBrief(
    async () => ({ ...liveWave, stations: [{ id: "22104", name: "거제도 부이", wave_height_m: 9.9 }] }),
    async () => sampleTide,
    async () => liveCongestion,
  );
  const sym = Symbol.for("budu.sourceAudit");
  assert.equal(briefA[sym].has_sample, true, "하위 출처 중 하나라도 sample 이면 has_sample=true");
  assert.equal(briefA[sym].raw_captured, false, "감사 객체 없는 공급자가 있으면 raw_captured=false");
  assert.equal(briefA[sym].sources.length, 3, "감사 객체 없는 하위 출처도 누락되지 않아야 한다");
  assert.notEqual(briefA[sym].source_hash, briefB[sym].source_hash, "하위 출처 변경이 복합 해시에 반영돼야 한다");
}

// 4. 증명 훅은 병렬 실행되며 남은 마감 시간과 취소 신호를 공유한다
{
  const started = performance.now();
  let abortedCount = 0;
  const slowHooks = Array.from({ length: 4 }, (_, i) => ({
    kind: `zktls-${i}`,
    attest: async ({ signal }) =>
      await new Promise((resolve) => {
        signal.addEventListener(
          "abort",
          () => {
            abortedCount += 1;
            resolve(null);
          },
          { once: true },
        );
      }),
  }));
  const res = await runAttestationHooks(slowHooks, {}, { deadlineMs: 40 });
  const elapsed = performance.now() - started;
  assert.deepEqual(res, []);
  assert.equal(abortedCount, 4, "마감 초과 시 실행 중인 모든 훅에 abort 신호가 전달돼야 한다");
  assert.ok(elapsed < 300, `병렬 훅이 순차 대기하면 안 된다 (${elapsed}ms)`);
}

// 5. writeHead() 명시 호출 경계: (a) 배열 헤더 Content-Length 갱신 (b) 502 writeHead 뒤 end() ERR_HTTP_HEADERS_SENT 없음
{
  const reqStore = new AsyncLocalStorage();
  const sold = { "/wave": 0, "/tide": 0, "/congestion": 0, "/busan-arrival-brief": 0 };
  const net = resolveNetwork("devnet");
  const app = express();
  app.use(
    createPaidGuardMiddleware({
      reqStore,
      sold,
      net,
      paidPaths: ALL_DATA_PATHS,
      isShuttingDown: () => false,
      onPaidStart: () => {},
      onPaidEnd: () => {},
    }),
  );
  app.get("/wave", (_req, res) => {
    const ctx = reqStore.getStore();
    ctx.settlementTx = validSig;
    ctx.sourceAudit = buildSourceAudit({
      source: "kma",
      provider: "KMA",
      collectedAt: "2026-12-08T06:00:00.000Z",
      parts: [{ id: "kma:1", raw: "raw" }],
    });
    const body = JSON.stringify({ source: "kma", stations: [{ id: "1", name: "b", wave_height_m: 1.0 }] });
    res.writeHead(200, ["Content-Type", "application/json", "Content-Length", String(Buffer.byteLength(body))]);
    res.end(body);
  });
  app.get("/congestion", (_req, res) => {
    const ctx = reqStore.getStore();
    ctx.settlementTx = validSig;
    ctx.sourceAudit = buildSourceAudit({
      source: "mof",
      provider: "MOF",
      collectedAt: "2026-12-08T06:00:00.000Z",
      parts: [{ id: "mof:1", raw: "raw" }],
    });
    const body = JSON.stringify({ source: "mof", summary: { fetched_vessels: 0 }, anchorages: [], terminals: [] });
    res.writeHead(200, { "Content-Type": "application/json", "Transfer-Encoding": "chunked" });
    res.end(body);
  });
  app.get("/tide", (_req, res) => {
    const body = JSON.stringify({ error: "upstream down", settled: false, charged_usdc: "0" });
    res.writeHead(502, { "Content-Type": "application/json" });
    res.end(body);
  });
  const s = http.createServer(app);
  await new Promise((r) => s.listen(0, "127.0.0.1", r));
  const u = `http://127.0.0.1:${s.address().port}`;
  try {
    const okRes = await fetch(`${u}/wave`);
    assert.equal(okRes.status, 200);
    const okJson = await okRes.json();
    assert.equal(okJson.meta_receipt.verify_url, buildVerifyUrl(validSig, "devnet"));
    assert.equal(okRes.headers.get(SOURCE_HASH_HEADER.toLowerCase()), okJson.meta_receipt.source_hash);

    const chunkRes = await fetch(`${u}/congestion`);
    assert.equal(chunkRes.status, 200);
    assert.equal(chunkRes.headers.get("transfer-encoding"), null, "Content-Length 와 Transfer-Encoding 을 동시에 보내면 안 된다");
    const chunkJson = await chunkRes.json();
    assert.equal(chunkJson.meta_receipt.verify_url, buildVerifyUrl(validSig, "devnet"));

    const errRes = await fetch(`${u}/tide`);
    assert.equal(errRes.status, 502);
    const errJson = await errRes.json();
    assert.equal(errJson.settled, false);
  } finally {
    s.close();
  }
}

// 6. 전체 HTTP x402 통합: 정산 완료 시 meta_receipt · 헤더 · 확장 훅(zkTLS/실패 격리) 부착
{
  const hookProof = "c".repeat(64);
  const net = resolveNetwork("mainnet");
  const hookInst = createApp({
    net,
    payTo: "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk",
    facilitatorClient: {
      getSupported: async () => ({
        kinds: [
          {
            x402Version: 2,
            scheme: "exact",
            network: net.id,
            extra: { feePayer: "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5" },
          },
        ],
        extensions: [],
        signers: {},
      }),
      verify: async () => ({ isValid: true, payer: "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk" }),
      settle: async () => ({ success: true, network: net.id, transaction: validSig }),
    },
    syncFacilitatorOnStart: true,
    nowFn: () => parseKstMs("2026-12-08T10:00:00+09:00"),
    attestationHooks: [
      {
        kind: "zktls",
        attest: async ({ sourceAudit }) => ({
          verifier: "tlsn-demo",
          proof_hash: sourceAudit.source_hash ? hookProof : "",
        }),
      },
      {
        kind: "official-signature",
        attest: async () => {
          throw new Error("simulated hook failure must not break response");
        },
      },
    ],
  });
  const hookServer = http.createServer(hookInst.app);
  await new Promise((resolve) => hookServer.listen(0, "127.0.0.1", resolve));
  const hookBase = `http://127.0.0.1:${hookServer.address().port}`;
  try {
    const r402 = await fetch(`${hookBase}/busan-arrival-brief`);
    const pr = JSON.parse(Buffer.from(r402.headers.get("payment-required"), "base64").toString("utf8"));
    const payHdr = Buffer.from(
      JSON.stringify({ x402Version: 2, resource: pr.resource, accepted: pr.accepts[0], payload: { transaction: "AAAA" } }),
    ).toString("base64");
    const res = await fetch(`${hookBase}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": payHdr } });
    assert.equal(res.status, 200);
    const json = await res.json();
    assert.equal(json.meta_receipt.v, 1);
    assert.equal(json.meta_receipt.verify_url, `https://dinggi5.github.io/budu/#tx=${validSig}`);
    assert.match(json.meta_receipt.source_hash, /^[0-9a-f]{64}$/);
    assert.equal(json.meta_receipt.has_sample, true);
    assert.equal(json.meta_receipt.raw_captured, false);
    assert.equal(json.meta_receipt.sources.length, 3);
    assert.equal(json.meta_receipt.attestations.length, 1);
    assert.equal(json.meta_receipt.attestations[0].kind, "zktls");
    assert.equal(json.meta_receipt.attestations[0].proof_hash, hookProof);
    assert.deepEqual(json.meta_receipt.proof_hooks.supported, [...SUPPORTED_PROOF_HOOKS]);
    assert.equal(res.headers.get(SOURCE_HASH_HEADER.toLowerCase()), json.meta_receipt.source_hash);
    assert.equal(res.headers.get(VERIFY_URL_HEADER.toLowerCase()), json.meta_receipt.verify_url);
    console.log("meta-receipt ok");
  } finally {
    hookServer.close();
  }
}
