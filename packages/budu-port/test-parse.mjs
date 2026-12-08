// budu-port 파서·집계·신선도·HTTP 정산 경계 단위 확인 — `node test-parse.mjs`.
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
  arrivalBrief,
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
} = await import("./server.mjs");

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

// 8. arrivalBrief — 실패 시 형제 요청 취소
const usd = (p) => Number(p.replace("$", ""));
assert.ok(usd(PRICES["/busan-arrival-brief"]) < usd(PRICES["/wave"]) + usd(PRICES["/tide"]) + usd(PRICES["/congestion"]));
assert.equal(FRESH_SECS["/busan-arrival-brief"], Math.min(FRESH_SECS["/wave"], FRESH_SECS["/tide"], FRESH_SECS["/congestion"]));
const okStub = (source) => async () => ({ source });
const brief = await arrivalBrief(okStub("sample"), okStub("khoa"), okStub("mof"));
assert.deepEqual([brief.wave.source, brief.tide.source, brief.congestion.source], ["sample", "khoa", "mof"]);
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

// 9. Express HTTP + x402 미들웨어 통합 검증 (로컬 모의 페이실리테이터)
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

  // HEAD 유료 경로 -> 405, Allow: GET, no-store, 정산 0회
  const headRes = await fetch(`${base}/wave`, { method: "HEAD" });
  assert.equal(headRes.status, 405);
  assert.equal(headRes.headers.get("allow"), "GET");
  assert.equal(headRes.headers.get("cache-control"), "no-store");
  assert.equal(settleCalls, 0);

  // 중복 슬래시 유료 경로 -> 402 발급 전에 404 차단
  const dupSlashRes = await fetch(`${base}//wave`);
  assert.equal(dupSlashRes.status, 404);
  assert.equal(settleCalls, 0);

  // 402 응답에 PUBLIC_URL 및 묶음 샘플/실데이터 구성 명시
  const brief402 = await fetch(`${base}/busan-arrival-brief`);
  assert.equal(brief402.status, 402);
  const prHeader = brief402.headers.get("payment-required");
  assert.ok(prHeader, "payment-required 헤더가 있어야 한다");
  const prJson = JSON.parse(Buffer.from(prHeader, "base64").toString("utf8"));
  assert.equal(prJson.resource.url, "https://port.example.test/busan-arrival-brief");
  assert.match(prJson.resource.description, /샘플/);

  // PUBLIC_URL 적용 시에도 /tide?date=... 쿼리 문자열을 보존한다
  const tideDate402 = await fetch(`${base}/tide?date=20261206`);
  assert.equal(tideDate402.status, 402);
  const tideDatePr = JSON.parse(Buffer.from(tideDate402.headers.get("payment-required"), "base64").toString("utf8"));
  assert.equal(tideDatePr.resource.url, "https://port.example.test/tide?date=20261206");

  // 유효 결제 + If-None-Match: * -> 304 가 아니라 200 본문 반환 및 정산 1회
  const paymentPayload = {
    x402Version: 2,
    resource: prJson.resource,
    accepted: prJson.accepts[0],
    payload: { transaction: "AAAA" },
  };
  const payHeader = Buffer.from(JSON.stringify(paymentPayload)).toString("base64");
  const wave402 = await fetch(`${base}/wave`);
  const wavePr = JSON.parse(Buffer.from(wave402.headers.get("payment-required"), "base64").toString("utf8"));
  const wavePay = Buffer.from(
    JSON.stringify({ x402Version: 2, resource: wavePr.resource, accepted: wavePr.accepts[0], payload: { transaction: "AAAA" } }),
  ).toString("base64");
  const condRes = await fetch(`${base}/wave`, {
    headers: { "PAYMENT-SIGNATURE": wavePay, "If-None-Match": "*" },
  });
  assert.equal(condRes.status, 200);
  const condJson = await condRes.json();
  assert.equal(condJson.source, "sample");
  assert.equal(settleCalls, 1);

  // 잘못된 배열 쿼리 date[] -> 400, 정산 취소
  const tide402 = await fetch(`${base}/tide`);
  const tidePr = JSON.parse(Buffer.from(tide402.headers.get("payment-required"), "base64").toString("utf8"));
  const tidePay = Buffer.from(
    JSON.stringify({ x402Version: 2, resource: tidePr.resource, accepted: tidePr.accepts[0], payload: { transaction: "AAAA" } }),
  ).toString("base64");
  const badDateRes = await fetch(`${base}/tide?date[]=2026-12-06`, {
    headers: { "PAYMENT-SIGNATURE": tidePay },
  });
  assert.equal(badDateRes.status, 400);
  assert.equal(settleCalls, 1); // 증가하지 않음

  // 종료 중 새 유료 요청 -> 503 차단
  await inst.beginShutdown(10);
  const shuttingRes = await fetch(`${base}/wave`, { headers: { "PAYMENT-SIGNATURE": payHeader } });
  assert.equal(shuttingRes.status, 503);
  assert.equal(settleCalls, 1);
  console.log("http x402 ok");
} finally {
  server.close();
}

await import("./test-pay-on-success.mjs");
await import("./test-meta-receipt.mjs");
await import("./test-ledger.mjs");
