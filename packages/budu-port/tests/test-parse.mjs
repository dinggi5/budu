// budu-port 파서·집계·신선도·HTTP 정산 경계 단위 확인 — `node tests/test-parse.mjs`.
import assert from "node:assert/strict";
import crypto from "node:crypto";
import http from "node:http";

// import 시 외부 페이실리테이터(`/supported`) 호출이 절대 발생하지 않는지 감시한다.
let importFetchCount = 0;
const origFetch = globalThis.fetch;
globalThis.fetch = async (...args) => {
  importFetchCount += 1;
  return origFetch(...args);
};

process.env.BUDU_PORT_NO_LISTEN = "1";
const {
  parseSeaObs,
  selectWaveStationObservation,
  parseKmaTmMs,
  num,
  FRESH_SECS,
  PRICES,
  LEGACY_PAID_PRICES,
  PUBLIC_RAW_PATHS,
  resolvePricingPolicy,
  parseShutdownGraceMs,
  SHUTDOWN_GRACE_MS,
  arrivalBrief,
  buildAttributions,
  computeArrivalAdvisory,
  OFFICIAL_ATTRIBUTIONS,
  secondsUntilNextTide,
  createUpstreamCache,
  kstNextDate,
  resolveNetwork,
  isValidSolanaAddress,
  isValidSolanaSignature,
  validateFacilitatorUrl,
  validatePublicUrl,
  parseListenConfig,
  createPayAiJwt,
  loadPayAiPrivateKey,
  buildFacilitatorAuthHeaders,
  decodeServiceKey,
  safeErrorDetail,
  parseQueryDate,
  extractTideDateQuery,
  secondsUntilKstMidnight,
  secondsUntilEndOfKstDay,
  parseTideFcst,
  parseKstMs,
  parseVsslXml,
  facilityGroup,
  summarizeCongestion,
  wrapFacilitatorClient,
  createApp,
} = await import("../server.mjs");

globalThis.fetch = origFetch;
assert.equal(importFetchCount, 0, "server.mjs import 는 외부 네트워크 호출을 하지 않아야 한다");

// 1. 기상청 parseSeaObs · num · 물리 범위 · 관측시각
const csv = "#START7777\n# TP, TM, STN_ID, STN_KO, LON, LAT, WH, WD, WS, WS_GST, TW, TA, PA, HM\nB,202611211300,22104,거제도,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,63\n#7777END\n";
const r = parseSeaObs(csv);
assert.equal(r.length, 1);
assert.equal(r[0].STN_ID, "22104");
assert.equal(r[0].WH, "1.3");
const ws = "N 202611211300 158650 부산 129.03 35.09 -99.0 210 5.1 6.0 16.2 13.0 1020.1 70\n";
const w = parseSeaObs(ws);
assert.equal(w[0].WH, "-99.0");
assert.equal(w[0].WS, "5.1");
assert.equal(parseSeaObs("N 2026 158650 부산 항 129\n").length, 0);
assert.equal(parseSeaObs("N 202611211300 22104 거제 부이 128.9 34.77 1.3 40 7.2 9.1 17.8 14.2 1021.3 63\n").length, 0);
assert.equal(parseSeaObs("B,202611211300,22104,거제도,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,63,=\n")[0].WH, "1.3");
assert.equal(parseSeaObs("B,202611211300,22104,거제도,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,63,\n")[0].HM, "63");
// 실제 기상청 sea_obs.php 응답: N 지점 15번째 QC 플래그(`000000000`), B 부이 끝 `, ,=` 모두 정상 파싱
const liveN = parseSeaObs(
  "#START7777\nN, 202612082339,   158650,                 부산, 129.03750000,  35.09305556, -99.0, 316,   2.7,   4.1,  16.0,  11.5, 1016.0, -99.0, 000000000\n#7777END\n",
);
assert.equal(liveN.length, 1);
assert.equal(liveN[0].STN_ID, "158650");
assert.equal(liveN[0].WS, "2.7");
assert.equal(liveN[0].PA, "1016.0");
const liveB = parseSeaObs(
  "B, 202612082330,    22184,               추자도, 126.14110000,  33.79361000,   1.4, 326,   8.1,  11.2,  19.0,  11.7, 1018.6,  78.0, ,=\n",
);
assert.equal(liveB.length, 1);
assert.equal(liveB[0].WH, "1.4");
assert.equal(liveB[0].WS, "8.1");
// 쉼표가 지점명 등에 잘못 끼어 칸이 밀린 CSV 행은 유효 STN_ID 여도 거부(위도가 파고로 오염되는 사고 방지)
assert.equal(
  parseSeaObs("B,202611211300,거제도,부이,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,63,000000000\n").length,
  0,
);
assert.equal(
  parseSeaObs("B,202611211300,22104,거제도,부이,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,63\n").length,
  0,
);
assert.equal(
  parseSeaObs("B,202611211300,22104,거제도,부이,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,000000000\n").length,
  0,
);
const emptyLast = parseSeaObs("B,202611211300,22104,거제도,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,\n");
assert.equal(emptyLast.length, 1);
assert.equal(emptyLast[0].HM, "");
assert.equal(num(""), null);
assert.equal(num("  "), null);
assert.equal(num(undefined), null);
assert.equal(num("-99.0"), null);
assert.equal(num("0"), 0);
assert.equal(num("1.3"), 1.3);
assert.equal(num("-1", 0, 35), null); // 음수 파고 거부

assert.equal(parseKmaTmMs("202602301200"), null);
assert.equal(parseKmaTmMs("202612062500"), null);
const kmaNow = Date.parse("2026-11-21T13:15:00+09:00");
// 모든 측정값이 결측(-99)이면 200으로 팔지 않고 예외
assert.throws(
  () =>
    selectWaveStationObservation(
      parseSeaObs("B,202611211300,22104,거제도,128.9,34.77,-99,-99,-99,-99,-99,-99,-99,-99\n"),
      { id: "22104", name: "거제도 부이" },
      kmaNow,
    ),
  /유효한 지점/,
);
// 음수 파고(-1)는 null 처리되고 최신 유효 관측을 선택
const pickedObs = selectWaveStationObservation(
  parseSeaObs(
    "B,202611211200,22104,거제도,128.9,34.77,0.9,40,5.0,6.0,17.0,14.0,1020.0,60\n" +
      "B,202611211300,22104,거제도,128.9,34.77,-1.0,40,7.2,9.1,17.8,14.2,1021.3,63\n",
  ),
  { id: "22104", name: "거제도 부이" },
  kmaNow,
);
assert.equal(pickedObs.observed_at_kst, "202611211300");
assert.equal(pickedObs.wave_height_m, null);
assert.equal(pickedObs.wind_speed_ms, 7.2);

// fetchLiveWave 부분 성공·주 파고 지점 필수·부모 취소 우선 검증
{
  const { fetchLiveWave } = await import("../lib/kma.mjs");
  const { kstStamp } = await import("../lib/time.mjs");
  const stampNow = kstStamp(new Date());
  const mkResp = (body) =>
    new Response(body, { status: 200, headers: { "content-type": "text/plain" } });
  const row22104 = `B, ${stampNow}, 22104, 거제도, 128.9, 34.77, 1.2, 40, 6.5, 8.1, 17.0, 14.0, 1020.0, 65, ,=\n`;
  const row158650 = `N, ${stampNow}, 158650, 부산, 129.03, 35.09, -99.0, 316, 2.7, 4.1, 16.0, 11.5, 1016.0, -99.0, 000000000\n`;
  const savedFetch = globalThis.fetch;
  try {
    // 1) 두 지점 모두 정상 응답(15번째 QC 칸 포함)
    globalThis.fetch = async (u) => {
      const s = String(u);
      if (s.includes("stn=22104")) return mkResp(row22104);
      if (s.includes("stn=158650")) return mkResp(row158650);
      throw new Error("unexpected url");
    };
    const both = await fetchLiveWave("dummy-kma-key");
    assert.deepEqual(both.map((x) => x.id), ["22104", "158650"]);
    assert.equal(both[0].wave_height_m, 1.2);
    assert.equal(both[1].wind_speed_ms, 2.7);

    // 2) 주 파고 부이(22104) 성공 + 보조 지점(158650) 타임아웃 -> 22104 만으로 정상 응답
    globalThis.fetch = async (u) => {
      const s = String(u);
      if (s.includes("stn=22104")) return mkResp(row22104);
      throw new Error("158650 timeout");
    };
    const primaryOnly = await fetchLiveWave("dummy-kma-key");
    assert.deepEqual(primaryOnly.map((x) => x.id), ["22104"]);

    // 3) 주 파고 부이(22104) 실패 또는 파고 결측(-99.0) -> 파고 누락 과금 방지를 위해 거부
    globalThis.fetch = async (u) => {
      const s = String(u);
      if (s.includes("stn=22104")) throw new Error("22104 down");
      return mkResp(row158650);
    };
    await assert.rejects(fetchLiveWave("dummy-kma-key"), /22104 down/);

    const row22104NoWave = `B, ${stampNow}, 22104, 거제도, 128.9, 34.77, -99.0, 40, 6.5, 8.1, 17.0, 14.0, 1020.0, 65, ,=\n`;
    globalThis.fetch = async (u) => {
      const s = String(u);
      if (s.includes("stn=22104")) return mkResp(row22104NoWave);
      return mkResp(row158650);
    };
    await assert.rejects(fetchLiveWave("dummy-kma-key"), /유효한 파고 값/);

    // 4) 부모 신호 취소 시 부분 성공보다 취소가 우선
    const parentAc = new AbortController();
    globalThis.fetch = async (u) => {
      const s = String(u);
      if (s.includes("stn=22104")) {
        parentAc.abort(new Error("parent_cancelled"));
        return mkResp(row22104);
      }
      return mkResp(row158650);
    };
    await assert.rejects(fetchLiveWave("dummy-kma-key", parentAc.signal), /parent_cancelled/);
  } finally {
    globalThis.fetch = savedFetch;
  }
}
console.log("parseSeaObs ok");

// 2. 네트워크·URL·포트·PayAI Ed25519 JWT 인증
assert.equal(resolveNetwork().key, "devnet");
assert.equal(resolveNetwork("").key, "devnet");
assert.equal(resolveNetwork("devnet").defaultFacilitator, "https://x402.org/facilitator");
assert.equal(resolveNetwork("solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1").key, "devnet");
assert.equal(resolveNetwork("mainnet").key, "mainnet");
assert.equal(resolveNetwork("mainnet-beta").id, "solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp");
assert.equal(resolveNetwork("mainnet").defaultFacilitator, "https://facilitator.payai.network");
assert.equal(resolveNetwork("solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp").key, "mainnet");
assert.throws(() => resolveNetwork("testnet"), /알 수 없는 NETWORK/);

assert.equal(isValidSolanaAddress("HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk"), true);
assert.equal(isValidSolanaAddress("0x036CbD53842c5426634e7929541eC2318f3dCF7e"), false);
assert.equal(isValidSolanaAddress("short"), false);
assert.equal(isValidSolanaAddress("2".repeat(32)), false);
assert.equal(isValidSolanaAddress("z".repeat(44)), false);

assert.equal(validateFacilitatorUrl(undefined, resolveNetwork("mainnet")), "https://facilitator.payai.network");
assert.throws(() => validateFacilitatorUrl("   ", resolveNetwork("mainnet")), /공백/);
assert.throws(() => validateFacilitatorUrl("http://facilitator.payai.network", resolveNetwork("mainnet")), /HTTPS/);
assert.throws(() => validateFacilitatorUrl("https://user:pass@facilitator.payai.network", resolveNetwork("mainnet")), /사용자 정보/);
assert.throws(() => validateFacilitatorUrl("https://facilitator.payai.network?x=1", resolveNetwork("mainnet")), /쿼리/);
assert.equal(validateFacilitatorUrl("http://127.0.0.1:9999/", resolveNetwork("devnet")), "http://127.0.0.1:9999");
assert.equal(validatePublicUrl("https://port.budu.app/", resolveNetwork("mainnet")), "https://port.budu.app");
assert.throws(() => validatePublicUrl("http://port.budu.app", resolveNetwork("mainnet")), /HTTPS/);

assert.deepEqual(parseListenConfig(undefined, undefined), { host: "0.0.0.0", port: 4021 });
assert.deepEqual(parseListenConfig("8080", "127.0.0.1"), { host: "127.0.0.1", port: 8080 });
assert.throws(() => parseListenConfig("   ", "0.0.0.0"), /정수가 아닙니다/);
assert.throws(() => parseListenConfig("70000", "0.0.0.0"), /범위/);
assert.throws(() => parseListenConfig("4021", "   "), /HOST/);

// 일반 페이실리테이터 고정 Bearer
assert.equal(buildFacilitatorAuthHeaders("", ""), undefined);
const genericAuth = buildFacilitatorAuthHeaders("custom-key", "", { facilitatorUrl: "https://custom.facilitator.example" });
assert.deepEqual(await genericAuth(), {
  verify: { Authorization: "Bearer custom-key" },
  settle: { Authorization: "Bearer custom-key" },
  supported: { Authorization: "Bearer custom-key" },
});
// PayAI 호스트에 고정 Bearer 키 전달 시 거부
assert.throws(
  () => buildFacilitatorAuthHeaders("raw-secret", "", { facilitatorUrl: "https://facilitator.payai.network" }),
  /Ed25519 JWT/,
);
// PayAI Ed25519 JWT 발급 및 서명 검증
const { privateKey, publicKey } = crypto.generateKeyPairSync("ed25519");
const pkcs8B64 = privateKey.export({ format: "der", type: "pkcs8" }).toString("base64");
const loadedKey = loadPayAiPrivateKey(`payai_sk_${pkcs8B64}`);
const jwt = createPayAiJwt("key_test_1", loadedKey, 1700000000, 120);
const [hB64, pB64, sB64] = jwt.split(".");
const header = JSON.parse(Buffer.from(hB64, "base64url").toString("utf8"));
const payload = JSON.parse(Buffer.from(pB64, "base64url").toString("utf8"));
assert.deepEqual(header, { alg: "EdDSA", typ: "JWT", kid: "key_test_1" });
assert.equal(payload.sub, "key_test_1");
assert.equal(payload.iss, "payai-merchant");
assert.equal(payload.iat, 1700000000);
assert.equal(payload.exp, 1700000120);
assert.ok(crypto.verify(null, Buffer.from(`${hB64}.${pB64}`), publicKey, Buffer.from(sB64, "base64url")));
const payAiAuth = buildFacilitatorAuthHeaders("", "", {
  payAiKeyId: "key_test_1",
  payAiKeySecret: `payai_sk_${pkcs8B64}`,
  facilitatorUrl: "https://facilitator.payai.network",
});
const payAiHeaders = await payAiAuth();
assert.match(payAiHeaders.settle.Authorization, /^Bearer [A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+$/);
// 일반 호스트에 PayAI 키가 환경에 남아 있어도 PayAI JWT 를 보내지 않고 일반 API 키를 사용한다
const nonPayAiWithLeftover = buildFacilitatorAuthHeaders("custom-key", "", {
  payAiKeyId: "key_test_1",
  payAiKeySecret: `payai_sk_${pkcs8B64}`,
  facilitatorUrl: "https://custom.facilitator.example",
});
assert.deepEqual(await nonPayAiWithLeftover(), {
  verify: { Authorization: "Bearer custom-key" },
  settle: { Authorization: "Bearer custom-key" },
  supported: { Authorization: "Bearer custom-key" },
});
console.log("network & auth ok");

// 3. decodeServiceKey · safeErrorDetail
assert.equal(decodeServiceKey("2f0a4c8c0b0f"), "2f0a4c8c0b0f");
assert.equal(decodeServiceKey("abc%2Bdef%3D"), "abc+def=");
assert.equal(decodeServiceKey("bad%ZZkey"), "bad%ZZkey");
assert.equal(
  safeErrorDetail(new Error("GET https://example.com?serviceKey=s3cr3t+key&x=1"), ["s3cr3t+key"]),
  "GET https://example.com?serviceKey=[REDACTED]&x=1",
);
assert.equal(
  safeErrorDetail(new Error("fail authKey=kma123 Bearer tok_abc.def"), ["kma123"]),
  "fail authKey=[REDACTED] Bearer [REDACTED]",
);
assert.equal(
  safeErrorDetail(new Error("raw abc%2Bdef%3D leaked"), ["abc%2Bdef%3D"]),
  "raw [REDACTED] leaked",
);

// 4. parseQueryDate · extractTideDateQuery · secondsUntilKstMidnight
assert.match(parseQueryDate(""), /^\d{8}$/);
assert.match(parseQueryDate(undefined), /^\d{8}$/);
assert.equal(parseQueryDate("2026-12-06"), "20261206");
assert.equal(parseQueryDate("20261206"), "20261206");
assert.equal(parseQueryDate("2026-02-30"), null);
assert.equal(parseQueryDate("2026-1206"), null);
assert.equal(parseQueryDate("2026/12/06"), null);
assert.equal(parseQueryDate({ toString: "boom" }), null);
assert.equal(parseQueryDate(["2026-12-06"]), null);
assert.equal(extractTideDateQuery({ "date[]": "2026-12-06" }).dateYmd, null);
assert.equal(extractTideDateQuery({ date: "2026-12-06" }).explicit, true);
assert.equal(extractTideDateQuery({}).explicit, false);
assert.equal(secondsUntilKstMidnight(new Date("2026-12-06T23:59:00+09:00")), 60);
assert.equal(secondsUntilKstMidnight(new Date("2026-12-06T00:00:00+09:00")), 24 * 3600);
assert.equal(secondsUntilEndOfKstDay("20261206", Date.parse("2026-12-06T23:59:00+09:00")), 60);
assert.equal(secondsUntilEndOfKstDay("20261206", Date.parse("2026-12-07T00:00:01+09:00")), 0);

// 5. parseTideFcst — 요청일 불일치·99:65 시각 거부
const tideSample = {
  header: { resultCode: "00", resultMsg: "NORMAL_SERVICE" },
  body: {
    items: {
      item: [
        { obsvtrNm: "부산", predcDt: "2026-12-06 18:40", predcTdlvVl: 97.4, extrSe: "3" },
        { obsvtrNm: "부산", predcDt: "2026-12-06 00:01", predcTdlvVl: 26.0, extrSe: "2" },
        { obsvtrNm: "부산", predcDt: "2026-12-06 06:46", predcTdlvVl: 105.0, extrSe: "1" },
        { obsvtrNm: "부산", predcDt: "2026-12-06 12:39", predcTdlvVl: 27.0, extrSe: "4" },
        { obsvtrNm: "부산", predcDt: "2026-12-06 15:00", predcTdlvVl: "", extrSe: "4" },
        { obsvtrNm: "부산", predcDt: "2026-12-07 01:00", predcTdlvVl: 50.0, extrSe: "1" }, // 다른 날
        { obsvtrNm: "부산", predcDt: "2026-12-06 99:65", predcTdlvVl: 50.0, extrSe: "1" }, // 잘못된 시각
      ],
    },
  },
};
const parsedTide = parseTideFcst(tideSample, "20261206");
assert.equal(parsedTide.date, "2026-12-06");
assert.equal(parsedTide.skipped_rows, 3);
assert.deepEqual(parsedTide.events, [
  { type: "low", time: "00:01", height_cm: 26 },
  { type: "high", time: "06:46", height_cm: 105 },
  { type: "low", time: "12:39", height_cm: 27 },
  { type: "high", time: "18:40", height_cm: 97 },
]);
assert.throws(
  () =>
    parseTideFcst(
      {
        header: { resultCode: "00" },
        body: { items: { item: [{ predcDt: "2026-12-07 06:46", predcTdlvVl: 105, extrSe: "1" }] } },
      },
      "20261206",
    ),
  /유효한 조석 예보가 없음/,
);
assert.throws(() => parseTideFcst({ header: { resultCode: "99", resultMsg: "ERR" } }), /API 오류/);
assert.throws(() => parseTideFcst({ header: { resultCode: "00" }, body: { items: { item: [] } } }), /조석 예보가 없음/);
console.log("parseTideFcst ok");

// 6. parseKstMs · parseVsslXml · summarizeCongestion (달력 검증·XML 엄격 파싱·순서 무관 병합)
assert.equal(facilityGroup("신항 3부두 4선석"), "신항 3부두");
assert.equal(facilityGroup("북항 1-2선석"), "북항");
assert.equal(facilityGroup("감만부두 2선석(신선대감만터미널)"), "감만부두");
assert.equal(facilityGroup("남외항 N-3박지"), "남외항 N-3박지");
assert.equal(facilityGroup(""), "기타");
assert.equal(parseKstMs("2026-12-06 03:00:00"), Date.parse("2026-12-06T03:00:00+09:00"));
assert.equal(parseKstMs("2026-12-06T03:00:00"), Date.parse("2026-12-06T03:00:00+09:00"));
assert.equal(parseKstMs("2026-12-06 03:00:00+09:00"), Date.parse("2026-12-06T03:00:00+09:00"));
assert.equal(parseKstMs("2026-02-30 06:00"), null); // 잘못된 달력 거부
assert.equal(parseKstMs("2026-12-06"), null); // 시각 없는 날짜 거부

const vsslXml = `<?xml version="1.0" encoding="UTF-8"?>
<response>
  <header><resultCode>00</resultCode><resultMsg>NORMAL_SERVICE</resultMsg></header>
  <body>
    <totalCount><![CDATA[4]]></totalCount>
    <items>
      <item>
        <clsgn>D8PH</clsgn><vsslNm>에스엠 뭄바이</vsslNm><vsslKndNm>풀컨테이너선</vsslKndNm>
        <details>
          <detail><reqstSeNm>변경</reqstSeNm><etryndNm>입항</etryndNm><etryptDt>2026-12-06T00:01:00+09:00</etryptDt><laidupFcltyNm>신항 3부두 4선석</laidupFcltyNm></detail>
          <detail><reqstSeNm>변경</reqstSeNm><etryndNm>출항</etryndNm><tkoffDt>2026-12-06T16:00:00+09:00</tkoffDt><laidupFcltyNm>신항 3부두 4선석</laidupFcltyNm></detail>
        </details>
      </item>
      <item>
        <clsgn>V3QL7</clsgn><vsslNm>PERFECT &amp;lt;CO&amp;gt; &#35;1</vsslNm><vsslKndNm>일반화물선</vsslKndNm>
        <details>
          <detail><reqstSeNm>최초</reqstSeNm><etryndNm>입항</etryndNm><etryptDt>2026-12-06T01:00:00+09:00</etryptDt><laidupFcltyNm>남외항 N-3박지</laidupFcltyNm></detail>
        </details>
      </item>
      <item>
        <clsgn>OLD1</clsgn><vsslNm>이미출항호</vsslNm><vsslKndNm>부선</vsslKndNm>
        <details>
          <detail><reqstSeNm>최종</reqstSeNm><etryndNm>입항</etryndNm><etryptDt>2026-12-05T10:00:00+09:00</etryptDt><laidupFcltyNm>감천 4부두 1선석</laidupFcltyNm></detail>
          <detail><reqstSeNm>최종</reqstSeNm><etryndNm>출항</etryndNm><tkoffDt>2026-12-06T02:00:00+09:00</tkoffDt><laidupFcltyNm>감천 4부두 1선석</laidupFcltyNm></detail>
        </details>
      </item>
      <item>
        <clsgn>FUT1</clsgn><vsslNm>입항예정호</vsslNm><vsslKndNm>풀컨테이너선</vsslKndNm>
        <details>
          <detail><reqstSeNm>최초</reqstSeNm><etryndNm>입항</etryndNm><etryptDt>2026-12-06T09:00:00+09:00</etryptDt><laidupFcltyNm>신항 3부두 2선석</laidupFcltyNm></detail>
        </details>
      </item>
    </items>
  </body>
</response>`;

const parsedVssl = parseVsslXml(vsslXml);
assert.equal(parsedVssl.totalCount, 4);
assert.equal(parsedVssl.vessels.length, 4);
assert.equal(parsedVssl.vessels[1].name, "PERFECT &lt;CO&gt; #1");
// 잘못된 totalCount·DTD 거부
assert.throws(
  () => parseVsslXml("<response><header><resultCode>00</resultCode></header><body><totalCount>-1</totalCount><items/></body></response>"),
  /totalCount/,
);
assert.throws(
  () => parseVsslXml("<response><header><resultCode>00</resultCode></header><body><items/></body></response>"),
  /totalCount/,
);

const nowMs = Date.parse("2026-12-06T03:30:00+09:00");
const cong = summarizeCongestion(parsedVssl.vessels, nowMs, { total_reported: 10 });
assert.equal(cong.source, "mof");
assert.equal(cong.summary.truncated, true);
assert.equal(cong.summary.in_port_vessels, 2);
assert.equal(cong.summary.confirmed_in_port_vessels, 0);
assert.equal(cong.summary.anchorage_vessels, 1);
assert.equal(cong.summary.scheduled_arrivals, 1);
assert.equal(cong.summary.unconfirmed_departures, 0);

// 동일 선박의 입항 신고와 최종 출항 신고가 어떤 순서로 들어와도 결과가 같아야 한다
const dupA = { clsgn: "SAME1", name: "동일호", etryptYear: "2026", etryptCo: "1", facility: "신항 1부두", etryptMs: Date.parse("2026-12-06T00:00:00+09:00"), tkoffMs: null, arrStatus: "최종", depStatus: "" };
const dupB = { clsgn: "SAME1", name: "동일호", etryptYear: "2026", etryptCo: "1", facility: "신항 1부두", etryptMs: Date.parse("2026-12-06T00:00:00+09:00"), tkoffMs: Date.parse("2026-12-06T02:00:00+09:00"), arrStatus: "최종", depStatus: "최종" };
const dupSum1 = summarizeCongestion([dupA, dupB], nowMs, { total_reported: 2 });
const dupSum2 = summarizeCongestion([dupB, dupA], nowMs, { total_reported: 2 });
assert.equal(dupSum1.summary.in_port_vessels, 0);
assert.equal(dupSum2.summary.in_port_vessels, 0);
assert.equal(dupSum1.summary.truncated, false); // 원본 2건 수신 후 1항차 병합은 누락이 아니다

assert.throws(
  () => summarizeCongestion([{ clsgn: "X", name: "NO_DETAIL", facility: "", etryptMs: null, tkoffMs: null, arrStatus: "", depStatus: "" }], nowMs),
  /분류하지 못함/,
);
assert.throws(
  () => parseVsslXml("<response><header><resultCode>00</resultCode></header><body><totalCount>5</totalCount><items/></body></response>"),
  /파싱하지 못함/,
);
assert.throws(
  () => parseVsslXml("<OpenAPI_ServiceResponse><cmmMsgHeader><returnReasonCode>30</returnReasonCode><errMsg>SERVICE_KEY_IS_NOT_REGISTERED_ERROR</errMsg></cmmMsgHeader></OpenAPI_ServiceResponse>"),
  /API 오류\(30\)/,
);
console.log("parseVsslXml ok");

// 7. wrapFacilitatorClient — 네트워크 불일치·빈 거래 서명 거부 및 오류 마스킹
const net = resolveNetwork("devnet");
const validSig = "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";
assert.equal(isValidSolanaSignature(validSig), true);
assert.equal(isValidSolanaSignature("not-a-sig"), false);
const wrappedBadNet = wrapFacilitatorClient(
  {
    getSupported: async () => { throw new Error("raw secret-xyz leak"); },
    verify: async () => ({ isValid: true }),
    settle: async () => ({ success: true, network: "solana:wrong", transaction: validSig }),
  },
  net,
  ["secret-xyz"],
);
await assert.rejects(() => wrappedBadNet.getSupported(), /지원 정보를 확인하지 못했습니다/);
const badNetRes = await wrappedBadNet.settle({}, {});
assert.equal(badNetRes.success, false);
assert.equal(badNetRes.errorReason, "settlement_network_mismatch");
const wrappedBadSig = wrapFacilitatorClient(
  {
    getSupported: async () => ({ kinds: [] }),
    verify: async () => ({ isValid: true }),
    settle: async () => ({ success: true, network: net.id, transaction: "" }),
  },
  net,
);
const badSigRes = await wrappedBadSig.settle({}, {});
assert.equal(badSigRes.success, false);
assert.equal(badSigRes.errorReason, "settlement_invalid_signature");
assert.equal(isValidSolanaSignature("0OIl!invalid-base58"), false);
// SettleError(settlement_pending) 는 타입·사유·검증 서명을 유지하고 진단 문구만 제거한다
const pendingErr = Object.assign(new Error("settlement_pending: internal db detail"), {
  name: "SettleError",
  statusCode: 400,
  errorReason: "settlement_pending",
  errorMessage: "internal db detail",
  transaction: validSig,
  network: net.id,
});
const wrappedPending = wrapFacilitatorClient(
  {
    getSupported: async () => ({ kinds: [] }),
    verify: async () => ({ isValid: true }),
    settle: async () => { throw pendingErr; },
  },
  net,
);
await assert.rejects(
  () => wrappedPending.settle({}, {}),
  (e) => e.name === "SettleError" && e.errorReason === "settlement_pending" && e.transaction === validSig && e.errorMessage === undefined,
);
// HTTP 200 success:false 의 내부 오류 문구 제거
const wrappedSoftFail = wrapFacilitatorClient(
  {
    getSupported: async () => ({ kinds: [] }),
    verify: async () => ({ isValid: true }),
    settle: async () => ({ success: false, errorReason: "insufficient_funds", errorMessage: "secret rpc stack", transaction: "bad", network: net.id }),
  },
  net,
);
const softFailRes = await wrappedSoftFail.settle({}, {});
assert.equal(softFailRes.success, false);
assert.equal(softFailRes.errorReason, "insufficient_funds");
assert.equal(softFailRes.errorMessage, undefined);
assert.equal(softFailRes.transaction, "");

// 8. arrivalBrief · advisory(체선 리스크 등급) · 공식 attribution · 실패 시 형제 요청 취소
const usd = (p) => Number(p.replace("$", ""));
assert.deepEqual([...PUBLIC_RAW_PATHS], ["/wave", "/tide", "/congestion"]);
assert.equal(PRICES["/wave"], "$0");
assert.equal(PRICES["/tide"], "$0");
assert.equal(PRICES["/congestion"], "$0");
assert.equal(PRICES["/busan-arrival-brief"], "$0.06");
assert.ok(usd(LEGACY_PAID_PRICES["/busan-arrival-brief"]) < usd(LEGACY_PAID_PRICES["/wave"]) + usd(LEGACY_PAID_PRICES["/tide"]) + usd(LEGACY_PAID_PRICES["/congestion"]));
assert.equal(resolvePricingPolicy(false).paidPaths.length, 1);
assert.equal(resolvePricingPolicy(true).paidPaths.length, 4);
assert.equal(FRESH_SECS["/busan-arrival-brief"], Math.min(FRESH_SECS["/wave"], FRESH_SECS["/tide"], FRESH_SECS["/congestion"]));

// 8-1. 공식 기관 출처(공공누리 제1유형 포함) 및 샘플 분리
const liveAttrs = buildAttributions([
  { kind: "wave", source: "kma" },
  { kind: "tide", source: "khoa" },
  { kind: "congestion", source: "mof" },
]);
assert.equal(liveAttrs.length, 3);
assert.equal(liveAttrs[0].agency, OFFICIAL_ATTRIBUTIONS.kma.agency);
assert.match(liveAttrs[1].license, /공공누리 제1유형/);
assert.match(liveAttrs[1].notice, /공공데이터포털/);
assert.equal(liveAttrs[2].agency, "해양수산부");
const mixedAttrs = buildAttributions([
  { kind: "wave", source: "sample" },
  { kind: "tide", source: "khoa" },
]);
assert.match(mixedAttrs[0].agency, /샘플/);
assert.equal(mixedAttrs[1].id, "khoa");

// 8-2. 가공 입항 판단(advisory) & 체선(Demurrage) 리스크 등급 계산 검증
const briefNowMs = Date.parse("2026-12-08T10:00:00+09:00");
const lowAdv = computeArrivalAdvisory({
  wave: { source: "kma", stations: [{ id: "22104", name: "거제도 부이", wave_height_m: 0.9, wind_speed_ms: 4.5 }] },
  tide: {
    source: "khoa",
    date: "2026-12-08",
    events: [
      { type: "high", time: "04:12", height_cm: 118 },
      { type: "low", time: "11:00", height_cm: 18 },
      { type: "high", time: "16:45", height_cm: 112 },
    ],
  },
  congestion: {
    source: "mof",
    summary: { anchorage_vessels: 2, in_port_vessels: 12, scheduled_arrivals: 5 },
    terminals: [{ name: "신항 3부두", in_port: 6, scheduled: 2 }],
  },
  nowMs: briefNowMs,
});
assert.equal(lowAdv.has_sample, false);
assert.equal(lowAdv.weather_risk.level, "low");
assert.equal(lowAdv.congestion_assessment.level, "low");
assert.equal(lowAdv.demurrage_risk.level, "low");
assert.equal(lowAdv.next_tide.next_event.type, "low");
assert.equal(lowAdv.next_tide.next_event.minutes_until, 60);
assert.equal(lowAdv.next_tide.next_high.time_kst, "16:45");
assert.ok(lowAdv.demurrage_risk.factors.some((f) => f.includes("간조")), "90분 이내 간조 흘수 안내 포함");

// 주의 + 주의 복합 시 체선 리스크 high 상승, 당일 조석 종료 시 next_event=null
const highAdv = computeArrivalAdvisory({
  wave: { source: "kma", stations: [{ id: "22104", name: "거제도 부이", wave_height_m: 1.8, wind_speed_ms: 10.2 }] },
  tide: { source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "04:00", height_cm: 110 }] },
  congestion: { source: "mof", summary: { anchorage_vessels: 6, in_port_vessels: 30, scheduled_arrivals: 8 }, terminals: [] },
  nowMs: briefNowMs,
});
assert.equal(highAdv.weather_risk.level, "moderate");
assert.equal(highAdv.congestion_assessment.level, "moderate");
assert.equal(highAdv.demurrage_risk.level, "high");
assert.equal(highAdv.next_tide.next_event, null);

// P1-2: 기압만 있는 KMA 관측 / 파고 누락 잔잔한 풍속 -> 절대 "low/진행 무방"이 아닌 "unknown"
const partialWeatherAdv = computeArrivalAdvisory({
  wave: { source: "kma", stations: [{ id: "22104", name: "거제도 부이", pressure_hpa: 1015.0 }] },
  tide: { source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "16:45", height_cm: 120 }] },
  congestion: { source: "mof", summary: { anchorage_vessels: 1, in_port_vessels: 8, scheduled_arrivals: 2 }, terminals: [] },
  nowMs: briefNowMs,
});
assert.equal(partialWeatherAdv.weather_risk.level, "unknown");
assert.equal(partialWeatherAdv.demurrage_risk.level, "unknown");
assert.ok(!partialWeatherAdv.demurrage_risk.recommendation.includes("진행해도 무방"));

const windOnlyCalmAdv = computeArrivalAdvisory({
  wave: { source: "kma", stations: [{ id: "22104", name: "거제도 부이", wind_speed_ms: 3.0 }] },
  tide: { source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "16:45", height_cm: 120 }] },
  congestion: { source: "mof", summary: { anchorage_vessels: 1, in_port_vessels: 8, scheduled_arrivals: 2 }, terminals: [] },
  nowMs: briefNowMs,
});
assert.equal(windOnlyCalmAdv.weather_risk.level, "unknown");
assert.equal(windOnlyCalmAdv.demurrage_risk.level, "unknown");

// P1-2: 파고 누락이어도 강풍(>=14m/s) high 신호 보존, 재항 수 누락이어도 정박지 >=10 high 신호 보존
const windOnlyHighAdv = computeArrivalAdvisory({
  wave: { source: "kma", stations: [{ id: "22104", name: "거제도 부이", wind_speed_ms: 15.2 }] },
  tide: { source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "16:45", height_cm: 120 }] },
  congestion: { source: "mof", summary: { anchorage_vessels: 1, in_port_vessels: 8, scheduled_arrivals: 2 }, terminals: [] },
  nowMs: briefNowMs,
});
assert.equal(windOnlyHighAdv.weather_risk.level, "high");
assert.equal(windOnlyHighAdv.demurrage_risk.level, "high");

const partialHighAdv = computeArrivalAdvisory({
  wave: { source: "kma", stations: [{ id: "22104", name: "거제도 부이", pressure_hpa: 1015.0 }] },
  tide: { source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "16:45", height_cm: 120 }] },
  congestion: { source: "mof", summary: { anchorage_vessels: 12 }, terminals: [] },
  nowMs: briefNowMs,
});
assert.equal(partialHighAdv.congestion_assessment.level, "high");
assert.equal(partialHighAdv.demurrage_risk.level, "high");

// P1-1: 실제 summarizeCongestion() 출력의 중첩 summary.truncated=true -> low 단정 금지(unknown)
const realTruncCong = summarizeCongestion([], briefNowMs, {
  window_kst: { from: "2026-12-07", to: "2026-12-08" },
  total_reported: 250,
  truncated: true,
});
assert.equal(realTruncCong.summary.truncated, true);
const truncLowAdv = computeArrivalAdvisory({
  wave: { source: "kma", stations: [{ id: "22104", name: "거제도 부이", wave_height_m: 0.6, wind_speed_ms: 4.0 }] },
  tide: { source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "16:45", height_cm: 120 }] },
  congestion: realTruncCong,
  nowMs: briefNowMs,
});
assert.equal(truncLowAdv.congestion_assessment.truncated, true);
assert.equal(truncLowAdv.congestion_assessment.level, "unknown");
assert.equal(truncLowAdv.demurrage_risk.level, "unknown");

// P2-1: 샘플 원천이 섞이면 has_sample=true 및 실운항 권고 보류(예시 표기)
const mixedSampleAdv = computeArrivalAdvisory({
  wave: { source: "kma", stations: [{ id: "22104", name: "거제도 부이", wave_height_m: 0.7, wind_speed_ms: 4.5 }] },
  tide: { source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "16:45", height_cm: 120 }] },
  congestion: {
    source: "sample",
    terminals: [{ name: "신항", waiting_vessels: 12, est_wait_hours: 9 }],
  },
  nowMs: briefNowMs,
});
assert.equal(mixedSampleAdv.has_sample, true);
assert.equal(mixedSampleAdv.demurrage_risk.is_sample, true);
assert.match(mixedSampleAdv.demurrage_risk.recommendation, /시연 샘플/);
assert.ok(!mixedSampleAdv.demurrage_risk.recommendation.includes("용선자"));
assert.match(mixedSampleAdv.overall_summary, /\[시연 샘플 포함/);

// P2-8: 23:50 KST 자정 직전 — 익일 00:20 간조를 탐색해 30분 남음 + 90분 이내 간조 경고 + TTL 상한 계산
assert.equal(kstNextDate("20261231"), "20270101");
const lateNightMs = parseKstMs("2026-12-08T23:50:00+09:00");
const overnightBrief = await arrivalBrief(
  async () => ({ source: "kma", stations: [{ id: "22104", name: "거제도 부이", wave_height_m: 0.8, wind_speed_ms: 5.0 }] }),
  async () => ({ source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "20:00", height_cm: 120 }] }),
  async () => ({ source: "mof", summary: { anchorage_vessels: 1, in_port_vessels: 10, scheduled_arrivals: 2 }, terminals: [] }),
  null,
  lateNightMs,
  {
    nextDayTide: async () => ({
      source: "khoa",
      date: "2026-12-09",
      events: [
        { type: "low", time: "00:20", height_cm: 22 },
        { type: "high", time: "06:30", height_cm: 125 },
      ],
    }),
  },
);
assert.equal(overnightBrief.advisory.next_tide.next_event.date_kst, "2026-12-09");
assert.equal(overnightBrief.advisory.next_tide.next_event.time_kst, "00:20");
assert.equal(overnightBrief.advisory.next_tide.next_event.minutes_until, 30);
assert.equal(secondsUntilNextTide(overnightBrief.advisory, lateNightMs), 1800);
assert.ok(overnightBrief.advisory.demurrage_risk.factors.some((f) => f.includes("90분 이내 간조")));

// P2-2: 당일 조석이 모두 종료된 뒤 필수 익일 조회가 실패하면 삼키지 않고 오류 전파(정산 차단)
await assert.rejects(
  arrivalBrief(
    async () => ({ source: "kma", stations: [{ id: "22104", name: "거제도 부이", wave_height_m: 0.8, wind_speed_ms: 5.0 }] }),
    async () => ({ source: "khoa", date: "2026-12-08", events: [{ type: "high", time: "20:00", height_cm: 120 }] }),
    async () => ({ source: "mof", summary: { anchorage_vessels: 1, in_port_vessels: 10, scheduled_arrivals: 2 }, terminals: [] }),
    null,
    lateNightMs,
    { nextDayTide: async () => { throw new Error("KHOA next-day 503"); } },
  ),
  /KHOA next-day 503/,
);

// P2-10: KHOA 공공누리 제1유형 원천·약관 URL 구조화 필드 검증
assert.equal(OFFICIAL_ATTRIBUTIONS.khoa.source_url, "https://www.data.go.kr/data/15156018/openapi.do");
assert.equal(OFFICIAL_ATTRIBUTIONS.khoa.license_url, "https://www.kogl.or.kr/info/licenseType1.do");
assert.ok(OFFICIAL_ATTRIBUTIONS.kma.source_url.startsWith("https://"));
assert.ok(OFFICIAL_ATTRIBUTIONS.mof.source_url.startsWith("https://"));

// P1-4: Cloud Run 10초 SIGKILL 미만 종료 유예 기본값 및 파서 검증
assert.equal(SHUTDOWN_GRACE_MS, 8500);
assert.equal(parseShutdownGraceMs(""), 8500);
assert.equal(parseShutdownGraceMs("5000"), 5000);
assert.throws(() => parseShutdownGraceMs("500"), /1000~60000/);

// P2-3: 업스트림 캐시(TTL 적중 · 동시 singleflight 병합 · 호출자 취소 격리 · 오류 미캐시)
{
  let nowClock = 1_000_000;
  const cache = createUpstreamCache({ maxEntries: 4, maxConcurrent: 2, fetchTimeoutMs: 500, nowFn: () => nowClock });
  let waveFetches = 0;
  const slowLiveWave = () =>
    new Promise((resolve) => {
      waveFetches += 1;
      setTimeout(() => resolve({ source: "kma", stations: [{ id: "22104", name: "부이", wave_height_m: 1.0 }] }), 25);
    });
  // 동시 2요청 -> 업스트림 1회 병합 + 호출자 A 취소가 호출자 B 를 깨뜨리지 않음
  const acA = new AbortController();
  const pA = cache.getOrFetch("wave", 60, slowLiveWave, acA.signal);
  const pB = cache.getOrFetch("wave", 60, slowLiveWave);
  acA.abort(new Error("client_a_gone"));
  await assert.rejects(pA, /client_a_gone/);
  const bRes = await pB;
  assert.equal(bRes.source, "kma");
  assert.equal(waveFetches, 1);
  // TTL 내 재조회 -> 캐시 적중(0회 추가 호출)
  const hitRes = await cache.getOrFetch("wave", 60, slowLiveWave);
  assert.equal(hitRes.source, "kma");
  assert.equal(waveFetches, 1);
  // TTL 만료 -> 재조회
  nowClock += 61_000;
  await cache.getOrFetch("wave", 60, slowLiveWave);
  assert.equal(waveFetches, 2);
  // 오류는 캐시하지 않음
  let failCount = 0;
  await assert.rejects(
    cache.getOrFetch("err-key", 60, async () => {
      failCount += 1;
      throw new Error("upstream 503");
    }),
    /upstream 503/,
  );
  const okAfterErr = await cache.getOrFetch("err-key", 60, async () => {
    failCount += 1;
    return { source: "mof", ok: true };
  });
  assert.equal(okAfterErr.source, "mof");
  assert.equal(failCount, 2);
  // P2-5: fulfilled 에러 응답({ error })은 validate 탈락 시 캐시하지 않음
  let badPayloadCalls = 0;
  await cache.getOrFetch(
    "bad-payload",
    60,
    async () => {
      badPayloadCalls += 1;
      return { source: "kma", error: "upstream fail" };
    },
    null,
    { validate: (v) => !v.error },
  );
  await cache.getOrFetch(
    "bad-payload",
    60,
    async () => {
      badPayloadCalls += 1;
      return { source: "kma", stations: [{ id: "1", name: "b", wave_height_m: 1 }] };
    },
    null,
    { validate: (v) => !v.error },
  );
  assert.equal(badPayloadCalls, 2, "validate 실패 응답은 캐시하지 않아야 한다");
  // P2-4: 이전 호출자 전원 취소로 중단된 조회가 정리되는 중에도 새 호출자는 새 조회로 정상 성공
  let abortRaceCalls = 0;
  let releaseDying = null;
  const acAbort = new AbortController();
  const dyingPromise = cache.getOrFetch(
    "abort-race",
    60,
    () => {
      abortRaceCalls += 1;
      return new Promise((resolve) => {
        releaseDying = () => resolve({ source: "kma", stale: true });
      });
    },
    acAbort.signal,
  );
  acAbort.abort(new Error("first_caller_left"));
  await assert.rejects(dyingPromise, /first_caller_left/);
  const freshRes = await cache.getOrFetch("abort-race", 60, async () => {
    abortRaceCalls += 1;
    return { source: "kma", fresh: true };
  });
  releaseDying?.();
  assert.equal(freshRes.fresh, true);
  assert.equal(abortRaceCalls, 2);
}

const okStub = (source) => async () => ({ source });
const brief = await arrivalBrief(okStub("sample"), okStub("khoa"), okStub("mof"), null, briefNowMs);
assert.deepEqual([brief.wave.source, brief.tide.source, brief.congestion.source], ["sample", "khoa", "mof"]);
assert.equal(brief.advisory.has_sample, true);
assert.equal(brief.attribution.length, 3);
let siblingAborted = false;
await assert.rejects(
  arrivalBrief(
    async () => { throw new Error("wave down"); },
    async (sig) => new Promise((_res, rej) => sig.addEventListener("abort", () => { siblingAborted = true; rej(new Error("aborted")); })),
    okStub("mof"),
  ),
  /wave down/,
);
assert.equal(siblingAborted, true);
console.log("brief ok");

// 9. Express HTTP + 무료 공공 3종 / 유료 가공 브리핑 x402 / /.well-known/budu.json 통합 검증
let settleCalls = 0;
const mockFacilitator = {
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
  settle: async () => {
    settleCalls += 1;
    return { success: true, network: net.id, transaction: validSig };
  },
};

const inst = createApp({
  net,
  payTo: "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk",
  facilitatorClient: mockFacilitator,
  publicUrl: "https://port.example.test",
  orgDomain: "port.example.test",
  orgName: "부두 부산항 데이터 게이트웨이",
  orgBizNo: "123-45-67890",
  kmaKey: "",
  dataGoKrKey: "",
  syncFacilitatorOnStart: true,
});

const server = http.createServer(inst.app);
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const base = `http://127.0.0.1:${server.address().port}`;
try {
  // x-powered-by 제거
  const hRes = await fetch(`${base}/health`);
  assert.equal(hRes.status, 200);
  assert.equal(hRes.headers.get("x-powered-by"), null);

  // /ready 확인
  const rRes = await fetch(`${base}/ready`);
  assert.equal(rRes.status, 200);
  const rBody = await rRes.json();
  assert.equal(rBody.ok, true);
  assert.equal(rBody.feePayer, "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5");

  // /.well-known/budu.json 도메인 신원 서빙 + CORS 확인
  const wkRes = await fetch(`${base}/.well-known/budu.json`);
  assert.equal(wkRes.status, 200);
  assert.equal(wkRes.headers.get("access-control-allow-origin"), "*");
  const wkJson = await wkRes.json();
  assert.equal(wkJson.v, 1);
  assert.equal(wkJson.name, "부두 부산항 데이터 게이트웨이");
  assert.deepEqual(wkJson.wallets, ["HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk"]);
  assert.equal(wkJson.biz_no, "123-45-67890");

  // /directory 에 공공 원본 3종은 0 USDC, 브리핑만 0.06 USDC 표기
  const dirJson = await (await fetch(`${base}/directory`)).json();
  const dirEps = Object.fromEntries(dirJson.providers[0].endpoints.map((e) => [e.path, e.price_usdc]));
  assert.deepEqual(dirEps, { "/wave": "0", "/tide": "0", "/congestion": "0", "/busan-arrival-brief": "0.06" });

  // 기본 모드에서 /wave · /tide · /congestion 은 결제 없이 무료 200 OK + attribution 반환
  for (const freePath of ["/wave", "/tide?date=2026-12-08", "/congestion"]) {
    const fRes = await fetch(`${base}${freePath}`);
    assert.equal(fRes.status, 200, `${freePath} 는 무료 200 OK 여야 한다`);
    const fJson = await fRes.json();
    assert.ok(Array.isArray(fJson.attribution) && fJson.attribution.length === 1);
  }
  assert.equal(settleCalls, 0);

  // 잘못된 배열 쿼리 date[] -> 400
  const badDateRes = await fetch(`${base}/tide?date[]=2026-12-06`);
  assert.equal(badDateRes.status, 400);

  // HEAD 유료 경로 -> 405, Allow: GET, no-store, 정산 0회
  const headRes = await fetch(`${base}/busan-arrival-brief`, { method: "HEAD" });
  assert.equal(headRes.status, 405);
  assert.equal(headRes.headers.get("allow"), "GET");
  assert.equal(headRes.headers.get("cache-control"), "no-store");
  assert.equal(settleCalls, 0);

  // 중복 슬래시 유료 경로 -> 402 발급 전에 404 차단
  const dupSlashRes = await fetch(`${base}//busan-arrival-brief`);
  assert.equal(dupSlashRes.status, 404);
  assert.equal(settleCalls, 0);

  // /busan-arrival-brief 402 응답에 PUBLIC_URL 및 묶음 샘플/실데이터 구성 명시
  const brief402 = await fetch(`${base}/busan-arrival-brief`);
  assert.equal(brief402.status, 402);
  const prHeader = brief402.headers.get("payment-required");
  assert.ok(prHeader, "payment-required 헤더가 있어야 한다");
  const prJson = JSON.parse(Buffer.from(prHeader, "base64").toString("utf8"));
  assert.equal(prJson.resource.url, "https://port.example.test/busan-arrival-brief");
  assert.match(prJson.resource.description, /샘플/);

  // 유효 결제 + If-None-Match: * -> 304 가 아니라 200 본문(advisory · attribution · meta_receipt) 반환 및 정산 1회
  const payHeader = Buffer.from(
    JSON.stringify({ x402Version: 2, resource: prJson.resource, accepted: prJson.accepts[0], payload: { transaction: "AAAA" } }),
  ).toString("base64");
  const condRes = await fetch(`${base}/busan-arrival-brief`, {
    headers: { "PAYMENT-SIGNATURE": payHeader, "If-None-Match": "*" },
  });
  assert.equal(condRes.status, 200);
  const condJson = await condRes.json();
  assert.equal(condJson.port, "부산항");
  assert.ok(condJson.advisory?.demurrage_risk?.level);
  assert.equal(condJson.attribution.length, 3);
  assert.equal(condJson.meta_receipt.settlement_tx, validSig);
  assert.equal(settleCalls, 1);

  const statsJson = await (await fetch(`${base}/stats`)).json();
  assert.equal(statsJson.sold["/busan-arrival-brief"], 1);
  assert.equal(statsJson.free_served["/wave"], 1);
  assert.equal(statsJson.free_served["/tide"], 1);
  assert.equal(statsJson.free_served["/congestion"], 1);

  // 종료 중 새 유료·무료 요청 -> 503 차단
  await inst.beginShutdown(10);
  const shuttingPaid = await fetch(`${base}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": payHeader } });
  assert.equal(shuttingPaid.status, 503);
  const shuttingFree = await fetch(`${base}/wave`);
  assert.equal(shuttingFree.status, 503);
  assert.equal(settleCalls, 1);

  // 하위 호환 CHARGE_PUBLIC_RAW=1 모드에서는 /tide?date=... 도 402 + 쿼리 보존 + 카탈로그·디렉터리 billing_mode 일치
  const legacyInst = createApp({
    net,
    payTo: "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk",
    facilitatorClient: mockFacilitator,
    publicUrl: "https://port.example.test",
    chargePublicRaw: true,
    syncFacilitatorOnStart: true,
  });
  const legacySrv = http.createServer(legacyInst.app);
  await new Promise((resolve) => legacySrv.listen(0, "127.0.0.1", resolve));
  try {
    const legacyBase = `http://127.0.0.1:${legacySrv.address().port}`;
    const tideDate402 = await fetch(`${legacyBase}/tide?date=20261206`);
    assert.equal(tideDate402.status, 402);
    const tideDatePr = JSON.parse(Buffer.from(tideDate402.headers.get("payment-required"), "base64").toString("utf8"));
    assert.equal(tideDatePr.resource.url, "https://port.example.test/tide?date=20261206");
    const legacyRoot = await (await fetch(`${legacyBase}/`)).json();
    assert.equal(legacyRoot.endpoints[0].billing_mode, "public_raw_paid");
    const legacyDir = await (await fetch(`${legacyBase}/directory`)).json();
    assert.equal(legacyDir.charge_public_raw, true);
    assert.equal(legacyDir.providers[0].endpoints[0].billing_mode, "public_raw_paid");
  } finally {
    legacySrv.close();
  }

  // P2-6: 30분 캐시 29분 경과 시 /wave HTTP Cache-Control max-age 가 잔여 60초 이하로 제한
  let cacheClockMs = parseKstMs("2026-12-08T10:00:00+09:00");
  let waveFetchCount = 0;
  const cachedInst = createApp({
    net,
    payTo: "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk",
    facilitatorClient: mockFacilitator,
    nowFn: () => cacheClockMs,
    enableUpstreamCache: true,
    waveData: async () => {
      waveFetchCount += 1;
      return { source: "kma", stations: [{ id: "22104", name: "부이", wave_height_m: 0.9, wind_speed_ms: 4.0 }] };
    },
    syncFacilitatorOnStart: true,
  });
  const cachedSrv = http.createServer(cachedInst.app);
  await new Promise((resolve) => cachedSrv.listen(0, "127.0.0.1", resolve));
  try {
    const cachedBase = `http://127.0.0.1:${cachedSrv.address().port}`;
    const firstW = await fetch(`${cachedBase}/wave`);
    assert.equal(firstW.status, 200);
    assert.equal(waveFetchCount, 1);
    cacheClockMs += 29 * 60 * 1000;
    const secondW = await fetch(`${cachedBase}/wave`);
    assert.equal(secondW.status, 200);
    assert.equal(waveFetchCount, 1, "29분 경과 시 업스트림 캐시 적중해야 한다");
    const cc2 = secondW.headers.get("cache-control") ?? "";
    const m2 = cc2.match(/max-age=(\d+)/);
    assert.ok(m2 && Number(m2[1]) <= 60, `29분 경과 캐시 응답 max-age <= 60 이어야 함: ${cc2}`);
  } finally {
    cachedSrv.close();
  }

  // P2-4, P2-5, P2-8: 무료 경로 attestationHooks 미호출 · 종료 시 진행 중 무료 요청 드레인 · 임박 조석 TTL 상한
  let hookCalls = 0;
  let releaseSlowFree = null;
  let slowFreeStarted = null;
  const slowFreeReady = new Promise((r) => { slowFreeStarted = r; });
  const fixedNowMs = parseKstMs("2026-12-08T10:55:00+09:00");
  const drainInst = createApp({
    net,
    payTo: "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk",
    facilitatorClient: mockFacilitator,
    nowFn: () => fixedNowMs,
    attestationHooks: [
      {
        kind: "zktls",
        attest: async () => {
          hookCalls += 1;
          return { verifier: "paid-only-hook", proof: "ok" };
        },
      },
    ],
    waveData: async () => {
      if (slowFreeStarted) {
        slowFreeStarted();
        slowFreeStarted = null;
        await new Promise((r) => { releaseSlowFree = r; });
      }
      return { source: "kma", stations: [{ id: "22104", name: "부이", wave_height_m: 0.9, wind_speed_ms: 4.1 }] };
    },
    tideData: async () => ({
      source: "khoa",
      date: "2026-12-08",
      events: [
        { type: "low", time: "11:00", height_cm: 25 },
        { type: "high", time: "17:10", height_cm: 120 },
      ],
    }),
    congestionData: async () => ({
      source: "mof",
      summary: { fetched_vessels: 10, anchorage_vessels: 1, in_port_vessels: 9, scheduled_arrivals: 2 },
      anchorages: [],
      terminals: [{ name: "신항", in_port: 9, scheduled: 2 }],
    }),
    syncFacilitatorOnStart: true,
  });
  const drainSrv = http.createServer(drainInst.app);
  await new Promise((resolve) => drainSrv.listen(0, "127.0.0.1", resolve));
  try {
    const drainBase = `http://127.0.0.1:${drainSrv.address().port}`;
    // 유료 브리핑: 임박 간조(5분=300초 뒤)에 맞춰 Cache-Control max-age <= 300 제한 + attestationHook 1회 실행
    const b402 = await fetch(`${drainBase}/busan-arrival-brief`);
    const bPr = JSON.parse(Buffer.from(b402.headers.get("payment-required"), "base64").toString("utf8"));
    const bPay = Buffer.from(
      JSON.stringify({ x402Version: 2, resource: bPr.resource, accepted: bPr.accepts[0], payload: { transaction: "BBBB" } }),
    ).toString("base64");
    // slowFreeStarted 는 /wave 테스트용으로만 쓰고 브리핑에서는 바로 통과시키자
    const briefPromise = fetch(`${drainBase}/busan-arrival-brief`, { headers: { "PAYMENT-SIGNATURE": bPay } });
    await slowFreeReady;
    releaseSlowFree();
    const bOk = await briefPromise;
    assert.equal(bOk.status, 200);
    assert.equal(hookCalls, 1, "유료 브리핑에서는 attestationHook 이 1회 실행돼야 한다");
    const cc = bOk.headers.get("cache-control") ?? "";
    const maxAgeMatch = cc.match(/max-age=(\d+)/);
    assert.ok(maxAgeMatch && Number(maxAgeMatch[1]) <= 300, `임박 조석(5분) 시 max-age <= 300 이어야 함: ${cc}`);

    // 무료 /wave 요청 진행 중 beginShutdown 호출 -> 완료될 때까지 드레인 대기 + attestationHook 추가 호출 0회
    let freeFinished = false;
    let freeGate = null;
    const freeStarted = new Promise((r) => { freeGate = r; });
    slowFreeStarted = () => freeGate();
    const slowFreeReq = fetch(`${drainBase}/wave`).then(async (r) => {
      freeFinished = true;
      return r;
    });
    await freeStarted;
    let shutdownDone = false;
    const shutdownPromise = drainInst.beginShutdown(1000).then(() => { shutdownDone = true; });
    await new Promise((r) => setTimeout(r, 30));
    assert.equal(shutdownDone, false, "진행 중인 무료 요청이 끝나기 전에 beginShutdown 이 먼저 완료되면 안 된다");
    releaseSlowFree();
    const slowFreeRes = await slowFreeReq;
    await shutdownPromise;
    assert.equal(slowFreeRes.status, 200);
    assert.equal(freeFinished, true);
    assert.equal(shutdownDone, true);
    assert.equal(hookCalls, 1, "무료 /wave 요청에서는 attestationHook 이 절대 실행되면 안 된다");
  } finally {
    drainSrv.close();
  }
  console.log("http x402 ok");
} finally {
  server.close();
}

await import("./test-pay-on-success.mjs");
await import("./test-meta-receipt.mjs");
