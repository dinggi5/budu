// budu-port 성공 후 정산(Pay-on-Success) 스키마·타임아웃·0원 미정산 보장 단위/통합 확인.
import assert from "node:assert/strict";
import http from "node:http";

process.env.BUDU_PORT_NO_LISTEN = "1";
const {
  createApp,
  hasExplicitErrorField,
  parseTideFcst,
  PAY_ON_SUCCESS_HEADER,
  PAY_ON_SUCCESS_POLICY,
  resolveNetwork,
  UpstreamTimeoutError,
  validatePaidResponse,
  withUpstreamDeadline,
} = await import("../server.mjs");

// 1. 스키마 판정 & 무료 우회 방지 (단순 "error" 문자열은 통과, 명시적 오류/빈 관측값은 차단)
const dataWithErrorWord = {
  source: "kma",
  stations: [
    { id: "22104", name: "Error Buoy", wave_height_m: 1.1, wind_speed_ms: 5.1, note: "no error reported in sensor" },
  ],
};
assert.equal(hasExplicitErrorField(dataWithErrorWord), false);
assert.equal(
  validatePaidResponse("/wave", 200, "application/json; charset=utf-8", JSON.stringify(dataWithErrorWord)).ok,
  true,
);

// 관측값이 하나도 없는 /wave 응답은 정산 차단
assert.equal(
  validatePaidResponse("/wave", 200, "application/json", {
    source: "kma",
    stations: [{ id: "22104", name: "Empty Buoy", note: "no metrics" }],
  }).ok,
  false,
);
assert.equal(
  validatePaidResponse("/wave", 200, "application/json", {
    source: "kma",
    stations: [{ id: "22104", name: "Null Buoy", wave_height_m: null, wind_speed_ms: null }],
  }).ok,
  false,
);

// 명시적 최상위 에러 필드·비정상 상태·빈 스키마 차단
assert.equal(validatePaidResponse("/wave", 200, "application/json", { ...dataWithErrorWord, error: "fail" }).ok, false);
assert.equal(validatePaidResponse("/wave", 200, "application/json", { ...dataWithErrorWord, ok: false }).ok, false);
assert.equal(validatePaidResponse("/wave", 200, "application/json", { ...dataWithErrorWord, status: "error" }).ok, false);
assert.equal(validatePaidResponse("/wave", 200, "application/json", { source: "kma", stations: [] }).ok, false);
assert.equal(validatePaidResponse("/wave", 502, "application/json", dataWithErrorWord).ok, false);
assert.equal(validatePaidResponse("/wave", 200, "text/plain", JSON.stringify(dataWithErrorWord)).ok, false);
assert.equal(
  validatePaidResponse("/tide", 200, "application/json", {
    source: "khoa",
    date: "bad-date",
    events: [{ type: "high", time: "04:00", height_cm: 100 }],
  }).ok,
  false,
);
assert.equal(
  validatePaidResponse("/tide", 200, "application/json", {
    source: "khoa",
    date: "2026-02-31",
    events: [{ type: "high", time: "04:00", height_cm: 100 }],
  }).ok,
  false,
);
assert.equal(
  validatePaidResponse("/tide", 200, "application/json", {
    source: "khoa",
    date: "2026-12-06",
    events: [{ type: "high", time: "24:90", height_cm: 100 }],
  }).ok,
  false,
);
assert.equal(
  validatePaidResponse("/congestion", 200, "application/json", {
    source: "sample",
    terminals: [null],
  }).ok,
  false,
);
const sampleValidBrief = {
  port: "부산항",
  wave: dataWithErrorWord,
  tide: { source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "04:00", height_cm: 100 }] },
  congestion: { source: "sample", terminals: [{ name: "신항" }] },
  advisory: {
    has_sample: true,
    overall_summary: "[시연 샘플 포함] 요약",
    weather_risk: { level: "low", summary: "기상 양호" },
    next_tide: { next_event: null, next_high: null, next_low: null, summary: "당일 조석 종료" },
    congestion_assessment: { level: "low", summary: "시연 샘플" },
    demurrage_risk: { level: "low", is_sample: true, factors: [], recommendation: "시연 샘플 안내", summary: "시연 샘플 요약" },
  },
  attribution: [
    { id: "kma", agency: "기상청", source_url: "https://apihub.kma.go.kr/", notice: "기상청 출처" },
    { id: "khoa", agency: "국립해양조사원", source_url: "https://www.data.go.kr/data/15156018/openapi.do", notice: "공공누리 제1유형" },
    { id: "sample:congestion", agency: "Budu Port (시연 샘플)", notice: "샘플" },
  ],
};
assert.equal(validatePaidResponse("/busan-arrival-brief", 200, "application/json", sampleValidBrief).ok, true);
assert.equal(
  validatePaidResponse("/busan-arrival-brief", 200, "application/json", {
    ...sampleValidBrief,
    advisory: {
      ...sampleValidBrief.advisory,
      next_tide: {
        next_event: { type: "low", date_kst: "2026-12-08", time_kst: "invalid", minutes_until: 10 },
        next_high: null,
        next_low: null,
        summary: "invalid",
      },
    },
  }).ok,
  false,
  "잘못된 time_kst · time_iso 누락 조석 이벤트는 정산 차단돼야 한다",
);
assert.equal(
  validatePaidResponse("/busan-arrival-brief", 200, "application/json", {
    ...sampleValidBrief,
    congestion: { source: "mof", summary: { fetched_vessels: 5, anchorage_vessels: 1, in_port_vessels: 4 }, anchorages: [], terminals: [] },
    attribution: [
      sampleValidBrief.attribution[0],
      sampleValidBrief.attribution[1],
      { id: "mof", agency: "해양수산부", source_url: "https://www.data.go.kr/data/15006353/openapi.do", notice: "MOF" },
    ],
  }).ok,
  false,
  "3종 모두 실데이터인데 has_sample=true 모순이면 정산 차단돼야 한다",
);
assert.equal(
  validatePaidResponse("/busan-arrival-brief", 200, "application/json", {
    ...sampleValidBrief,
    tide: { source: "kma", date: "2026-12-08", events: [{ type: "high", time: "04:00", height_cm: 100 }] },
    attribution: [
      sampleValidBrief.attribution[0],
      sampleValidBrief.attribution[2],
    ],
  }).ok,
  false,
  "기관 오표기(tide.source=kma)로 단일 attribution ID 를 재사용하면 정산 차단돼야 한다",
);
assert.equal(
  validatePaidResponse("/busan-arrival-brief", 200, "application/json", {
    port: "부산항",
    wave: dataWithErrorWord,
    tide: sampleValidBrief.tide,
    congestion: sampleValidBrief.congestion,
  }).ok,
  false,
  "advisory·attribution 없는 브리핑 응답은 스키마 거부돼야 한다",
);
assert.equal(
  validatePaidResponse("/busan-arrival-brief", 200, "application/json", {
    ...sampleValidBrief,
    advisory: { ...sampleValidBrief.advisory, next_tide: undefined },
  }).ok,
  false,
  "next_tide 누락 브리핑은 정산 차단돼야 한다",
);
assert.equal(
  validatePaidResponse("/busan-arrival-brief", 200, "application/json", {
    ...sampleValidBrief,
    advisory: { ...sampleValidBrief.advisory, congestion_assessment: undefined },
  }).ok,
  false,
  "congestion_assessment 누락 브리핑은 정산 차단돼야 한다",
);
assert.equal(
  validatePaidResponse("/busan-arrival-brief", 200, "application/json", {
    ...sampleValidBrief,
    advisory: { ...sampleValidBrief.advisory, has_sample: false },
  }).ok,
  false,
  "샘플 원천이 섞였는데 has_sample=false 면 정산 차단돼야 한다",
);
assert.equal(
  validatePaidResponse("/busan-arrival-brief", 200, "application/json", {
    ...sampleValidBrief,
    attribution: [sampleValidBrief.attribution[0]],
  }).ok,
  false,
  "3종 원천을 모두 덮지 못하는 부분 attribution 은 정산 차단돼야 한다",
);
assert.equal(
  validatePaidResponse("/busan-arrival-brief", 200, "application/json", {
    ...sampleValidBrief,
    attribution: [
      { id: "kma", agency: "기상청", notice: "source_url 누락" },
      sampleValidBrief.attribution[1],
      sampleValidBrief.attribution[2],
    ],
  }).ok,
  false,
  "공식 기관 출처에 source_url 이 없으면 정산 차단돼야 한다",
);

// 2. KHOA 최상위 error + 유효 response 동시 포함 시 파서에서 즉시 거부
assert.throws(
  () =>
    parseTideFcst(
      {
        error: "partial upstream failure",
        response: {
          header: { resultCode: "00", resultMsg: "NORMAL_SERVICE" },
          body: {
            items: {
              item: [{ extrSe: "1", predcDt: "2026-12-06 04:12:00", predcTdlvVl: "118" }],
            },
          },
        },
      },
      "20261206",
    ),
  /명시적 오류/,
);

// 3. 단조 시계 기반 마감 초과(동기 CPU 블로킹 포함) 및 오류 시 형제 AbortSignal 전파
await assert.rejects(
  () =>
    withUpstreamDeadline(() => {
      const start = performance.now();
      while (performance.now() - start < 35) {
        // 동기 작업으로 이벤트 루프를 점유해도 단조 시계 마감 초과를 잡아야 한다.
      }
      return "too-late";
    }, null, 10),
  (err) => err instanceof UpstreamTimeoutError,
);
await assert.rejects(
  () =>
    withUpstreamDeadline(() => {
      const start = performance.now();
      while (performance.now() - start < 25) {}
      throw new Error("late-parse-error");
    }, null, 10),
  (err) => err instanceof UpstreamTimeoutError,
);

let childAbortedOnError = false;
await assert.rejects(
  () =>
    withUpstreamDeadline(async (sig) => {
      sig.addEventListener("abort", () => {
        childAbortedOnError = true;
      });
      throw new Error("first-page-failed");
    }, null, 500),
  /first-page-failed/,
);
assert.equal(childAbortedOnError, true, "실패 시 진행 중인 형제 요청에도 abort 가 전파돼야 한다");

// 4. HTTP x402 통합: 업스트림 실패·타임아웃·개별 fetch TimeoutError·스키마 오류 시 0원 미정산 보장
const net = resolveNetwork("devnet");
const validSig = "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";
let posVerifyCalls = 0;
let posSettleCalls = 0;
let waveMode = "ok-with-error-word";

const posFacilitator = {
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
  verify: async () => {
    posVerifyCalls += 1;
    return { isValid: true, payer: "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk" };
  },
  settle: async () => {
    posSettleCalls += 1;
    return { success: true, network: net.id, transaction: validSig };
  },
};

const posInst = createApp({
  net,
  payTo: "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk",
  facilitatorClient: posFacilitator,
  routeDeadlineMs: 80,
  syncFacilitatorOnStart: true,
  waveData: async (sig) => {
    if (waveMode === "ok-with-error-word") return dataWithErrorWord;
    if (waveMode === "upstream-fail") throw new Error("KMA 503");
    if (waveMode === "invalid-schema") return { source: "kma", stations: [{ id: "22104", name: "NoMetrics" }] };
    if (waveMode === "fetch-timeout") {
      const err = new DOMException("The operation was aborted due to timeout", "TimeoutError");
      throw err;
    }
    if (waveMode === "timeout") {
      return await new Promise((_res, rej) => {
        sig?.addEventListener("abort", () => rej(sig.reason ?? new Error("aborted")), { once: true });
      });
    }
    throw new Error("unexpected mode");
  },
});

const posServer = http.createServer(posInst.app);
await new Promise((resolve) => posServer.listen(0, "127.0.0.1", resolve));
const posBase = `http://127.0.0.1:${posServer.address().port}`;
try {
  const cat = await (await fetch(`${posBase}/`)).json();
  assert.equal(cat.pay_on_success.enabled, true);
  assert.equal(cat.pay_on_success.policy, PAY_ON_SUCCESS_POLICY);

  const req402 = await fetch(`${posBase}/busan-arrival-brief`);
  const pr = JSON.parse(Buffer.from(req402.headers.get("payment-required"), "base64").toString("utf8"));
  const sigHdr = Buffer.from(
    JSON.stringify({ x402Version: 2, resource: pr.resource, accepted: pr.accepts[0], payload: { transaction: "AAAA" } }),
  ).toString("base64");

  // (a) 업스트림 실패 -> 502 + 0원
  waveMode = "upstream-fail";
  const failRes = await fetch(`${posBase}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": sigHdr } });
  assert.equal(failRes.status, 502);
  assert.equal(failRes.headers.get(PAY_ON_SUCCESS_HEADER.toLowerCase()), "not-settled");
  const failJson = await failRes.json();
  assert.equal(failJson.settled, false);
  assert.equal(failJson.charged_usdc, "0");
  assert.equal(failJson.code, "UPSTREAM_UNAVAILABLE");
  assert.equal(posVerifyCalls, 1);
  assert.equal(posSettleCalls, 0);

  // (b) 업스트림 마감 시간 초과 -> 504 + UPSTREAM_TIMEOUT + 0원
  waveMode = "timeout";
  const toRes = await fetch(`${posBase}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": sigHdr } });
  assert.equal(toRes.status, 504);
  assert.equal(toRes.headers.get(PAY_ON_SUCCESS_HEADER.toLowerCase()), "not-settled");
  const toJson = await toRes.json();
  assert.equal(toJson.settled, false);
  assert.equal(toJson.charged_usdc, "0");
  assert.equal(toJson.code, "UPSTREAM_TIMEOUT");
  assert.equal(posVerifyCalls, 2);
  assert.equal(posSettleCalls, 0);

  // (c) 개별 fetch AbortSignal.timeout -> 504 + UPSTREAM_TIMEOUT + 0원
  waveMode = "fetch-timeout";
  const ftRes = await fetch(`${posBase}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": sigHdr } });
  assert.equal(ftRes.status, 504);
  assert.equal(ftRes.headers.get(PAY_ON_SUCCESS_HEADER.toLowerCase()), "not-settled");
  const ftJson = await ftRes.json();
  assert.equal(ftJson.code, "UPSTREAM_TIMEOUT");
  assert.equal(ftJson.charged_usdc, "0");
  assert.equal(posVerifyCalls, 3);
  assert.equal(posSettleCalls, 0);

  // (d) 관측값 없는 하위 wave 스키마 위반 -> 502 + UPSTREAM_INVALID_SCHEMA + 0원
  waveMode = "invalid-schema";
  const badSchemaRes = await fetch(`${posBase}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": sigHdr } });
  assert.equal(badSchemaRes.status, 502);
  const badSchemaJson = await badSchemaRes.json();
  assert.equal(badSchemaJson.code, "UPSTREAM_INVALID_SCHEMA");
  assert.equal(badSchemaJson.charged_usdc, "0");
  assert.equal(posVerifyCalls, 4);
  assert.equal(posSettleCalls, 0);

  // (e) 본문에 "error" 텍스트가 포함된 정상 데이터 -> 무료 우회 차단, settle 1회 정상 정산
  waveMode = "ok-with-error-word";
  const okRes = await fetch(`${posBase}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": sigHdr } });
  assert.equal(okRes.status, 200);
  assert.equal(okRes.headers.get(PAY_ON_SUCCESS_HEADER.toLowerCase()), "settled");
  assert.equal(posVerifyCalls, 5);
  assert.equal(posSettleCalls, 1);
  console.log("pay-on-success ok");
} finally {
  posServer.close();
}
