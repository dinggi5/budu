// budu-port 파서·집계·신선도 단위 확인 — `node test-parse.mjs`.
process.env.BUDU_PORT_NO_LISTEN = "1";
const {
  parseSeaObs,
  num,
  FRESH_SECS,
  PRICES,
  arrivalBrief,
  resolveNetwork,
  isValidSolanaAddress,
  buildFacilitatorAuthHeaders,
  decodeServiceKey,
  safeErrorDetail,
  parseQueryDate,
  parseTideFcst,
  parseKstMs,
  parseVsslXml,
  facilityGroup,
  summarizeCongestion,
} = await import("./server.mjs");
import assert from "node:assert/strict";
const csv = "#START7777\n# TP, TM, STN_ID, STN_KO, LON, LAT, WH, WD, WS, WS_GST, TW, TA, PA, HM\nB,202611211300,22104,거제도,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,63\n#7777END\n";
const r = parseSeaObs(csv);
assert.equal(r.length, 1);
assert.equal(r[0].STN_ID, "22104");
assert.equal(r[0].WH, "1.3");
const ws = "N 202611211300 158650 부산 129.03 35.09 -99.0 210 5.1 6.0 16.2 13.0 1020.1 70\n";
const w = parseSeaObs(ws);
assert.equal(w[0].WH, "-99.0");
assert.equal(w[0].WS, "5.1");
assert.equal(parseSeaObs("N 2026 158650 부산 항 129\n").length, 0); // 칸 부족은 버린다
// 지점명에 공백 → 칸이 넘쳐 밀린 줄도 버린다(WH 자리에 위도가 들어가지 않게)
assert.equal(parseSeaObs("N 202611211300 22104 거제 부이 128.9 34.77 1.3 40 7.2 9.1 17.8 14.2 1021.3 63\n").length, 0);
// 줄 끝 쉼표·= 꼬리는 칸으로 안 센다
assert.equal(parseSeaObs("B,202611211300,22104,거제도,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,63,=\n")[0].WH, "1.3");
assert.equal(parseSeaObs("B,202611211300,22104,거제도,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,63,\n")[0].HM, "63");
// 마지막 칸(HM)이 비어 있는 CSV 줄 — 꼬리로 떼지 않고 빈 칸으로 둔다
const emptyLast = parseSeaObs("B,202611211300,22104,거제도,128.9,34.77,1.3,40,7.2,9.1,17.8,14.2,1021.3,\n");
assert.equal(emptyLast.length, 1);
assert.equal(emptyLast[0].HM, "");
// 빈 칸은 0 이 아니라 결측
assert.equal(num(""), null);
assert.equal(num("  "), null);
assert.equal(num(undefined), null);
assert.equal(num("-99.0"), null);
assert.equal(num("0"), 0);
assert.equal(num("1.3"), 1.3);
console.log("parseSeaObs ok");

// resolveNetwork · isValidSolanaAddress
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
assert.equal(isValidSolanaAddress("2".repeat(32)), false); // 길이는 32자지만 디코드하면 32바이트가 아님
assert.equal(isValidSolanaAddress("z".repeat(44)), false); // 32바이트 초과
assert.equal(buildFacilitatorAuthHeaders("", ""), undefined);
const authFn = buildFacilitatorAuthHeaders("payai-test-key", "");
assert.deepEqual(await authFn(), {
  verify: { Authorization: "Bearer payai-test-key" },
  settle: { Authorization: "Bearer payai-test-key" },
  supported: { Authorization: "Bearer payai-test-key" },
});
console.log("network ok");

// decodeServiceKey — 평문 키는 그대로, Encoding 키(%XX)는 한 번만 푼다.
assert.equal(decodeServiceKey("2f0a4c8c0b0f"), "2f0a4c8c0b0f");
assert.equal(decodeServiceKey("abc%2Bdef%3D"), "abc+def=");
assert.equal(decodeServiceKey("bad%ZZkey"), "bad%ZZkey");

// safeErrorDetail — 시크릿·쿼리 파라미터 마스킹
assert.equal(
  safeErrorDetail(new Error("GET https://example.com?serviceKey=s3cr3t+key&x=1"), ["s3cr3t+key"]),
  "GET https://example.com?serviceKey=[REDACTED]&x=1",
);
assert.equal(
  safeErrorDetail(new Error("fail authKey=kma123"), ["kma123"]),
  "fail authKey=[REDACTED]",
);

// parseQueryDate — YYYY-MM-DD / YYYYMMDD 만 허용, 객체·배열·혼합 하이픈 거부
assert.match(parseQueryDate(""), /^\d{8}$/);
assert.match(parseQueryDate(undefined), /^\d{8}$/);
assert.equal(parseQueryDate("2026-12-06"), "20261206");
assert.equal(parseQueryDate("20261206"), "20261206");
assert.equal(parseQueryDate("2026-02-30"), null);
assert.equal(parseQueryDate("2026-1206"), null);
assert.equal(parseQueryDate("2026/12/06"), null);
assert.equal(parseQueryDate({ toString: "boom" }), null);
assert.equal(parseQueryDate(["2026-12-06"]), null);

// parseTideFcst — 국립해양조사원 실응답 꼴({ header, body }) 및 시간순 정렬
const tideSample = {
  header: { resultCode: "00", resultMsg: "NORMAL_SERVICE" },
  body: {
    items: {
      item: [
        { obsvtrNm: "부산", predcDt: "2026-12-06 18:40", predcTdlvVl: 97.4, extrSe: "3" },
        { obsvtrNm: "부산", predcDt: "2026-12-06 00:01", predcTdlvVl: 26.0, extrSe: "2" },
        { obsvtrNm: "부산", predcDt: "2026-12-06 06:46", predcTdlvVl: 105.0, extrSe: "1" },
        { obsvtrNm: "부산", predcDt: "2026-12-06 12:39", predcTdlvVl: 27.0, extrSe: "4" },
        { obsvtrNm: "부산", predcDt: "2026-12-06 15:00", predcTdlvVl: "", extrSe: "4" }, // 빈 조위는 0 이 아니라 결측으로 버린다
      ],
    },
  },
};
const parsedTide = parseTideFcst(tideSample);
assert.equal(parsedTide.date, "2026-12-06");
assert.deepEqual(parsedTide.events, [
  { type: "low", time: "00:01", height_cm: 26 },
  { type: "high", time: "06:46", height_cm: 105 },
  { type: "low", time: "12:39", height_cm: 27 },
  { type: "high", time: "18:40", height_cm: 97 },
]);
// response 껍질 + 단건 item 도 처리
const singleTide = parseTideFcst({
  response: {
    header: { resultCode: "00", resultMsg: "OK" },
    body: { items: { item: { predcDt: "2026-12-06 06:46:00", predcTdlvVl: "105", extrSe: "고조" } } },
  },
});
assert.equal(singleTide.events.length, 1);
assert.equal(singleTide.events[0].type, "high");
assert.throws(() => parseTideFcst({ header: { resultCode: "99", resultMsg: "ERR" } }), /API 오류/);
assert.throws(() => parseTideFcst({ header: { resultCode: "00" }, body: { items: { item: [] } } }), /조석 예보가 없음/);
console.log("parseTideFcst ok");

// parseVsslXml + facilityGroup + summarizeCongestion
assert.equal(facilityGroup("신항 3부두 4선석"), "신항 3부두");
assert.equal(facilityGroup("북항 1-2선석"), "북항");
assert.equal(facilityGroup("감만부두 2선석(신선대감만터미널)"), "감만부두");
assert.equal(facilityGroup("남외항 N-3박지"), "남외항 N-3박지");
assert.equal(facilityGroup(""), "기타");
assert.equal(parseKstMs("2026-12-06 03:00:00"), Date.parse("2026-12-06T03:00:00+09:00"));
assert.equal(parseKstMs("2026-12-06T03:00:00"), Date.parse("2026-12-06T03:00:00+09:00"));
assert.equal(parseKstMs("2026-12-06 03:00:00+09:00"), Date.parse("2026-12-06T03:00:00+09:00"));

const vsslXml = `<?xml version="1.0" encoding="UTF-8"?>
<response>
  <header><resultCode>00</resultCode><resultMsg>NORMAL_SERVICE</resultMsg></header>
  <body>
    <totalCount>4</totalCount>
    <items>
      <item>
        <clsgn>D8PH</clsgn><vsslNm>에스엠 뭄바이</vsslNm><vsslKndNm>풀컨테이너선</vsslKndNm>
        <details>
          <detail><reqstSeNm>변경</reqstSeNm><etryndNm>입항</etryndNm><etryptDt>2026-12-06T00:01:00+09:00</etryptDt><laidupFcltyNm>신항 3부두 4선석</laidupFcltyNm></detail>
          <detail><reqstSeNm>변경</reqstSeNm><etryndNm>출항</etryndNm><tkoffDt>2026-12-06T16:00:00+09:00</tkoffDt><laidupFcltyNm>신항 3부두 4선석</laidupFcltyNm></detail>
        </details>
      </item>
      <item>
        <clsgn>V3QL7</clsgn><vsslNm>PERFECT &amp;lt;CO&amp;gt;</vsslNm><vsslKndNm>일반화물선</vsslKndNm>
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
assert.equal(parsedVssl.vessels[1].name, "PERFECT &lt;CO&gt;"); // 이중 언이스케이프 안 됨

const nowMs = Date.parse("2026-12-06T03:30:00+09:00");
const cong = summarizeCongestion(parsedVssl.vessels, nowMs, { total_reported: 10 });
assert.equal(cong.source, "mof");
assert.equal(cong.summary.truncated, true);
assert.equal(cong.summary.in_port_vessels, 2); // 에스엠 뭄바이 + PERFECT
assert.equal(cong.summary.confirmed_in_port_vessels, 0); // 둘 다 변경·최초 신고
assert.equal(cong.summary.anchorage_vessels, 1); // PERFECT (남외항 N-3박지)
assert.equal(cong.summary.scheduled_arrivals, 1); // 입항예정호
assert.equal(cong.summary.unconfirmed_departures, 0); // 이미출항호는 최종 확정 출항
assert.deepEqual(cong.anchorages, [{ name: "남외항 N-3박지", in_port: 1, scheduled: 0 }]);
assert.deepEqual(cong.terminals, [{ name: "신항 3부두", in_port: 1, scheduled: 1 }]);
// 모든 행이 입출항 상세 시각이 없으면 0척으로 팔지 않고 예외
assert.throws(
  () => summarizeCongestion([{ clsgn: "X", name: "NO_DETAIL", facility: "", etryptMs: null, tkoffMs: null, arrStatus: "", depStatus: "" }], nowMs),
  /분류하지 못함/,
);
assert.throws(
  () => parseVsslXml("<response><header><resultCode>00</resultCode></header><body><totalCount>5</totalCount><items/></body></response>"),
  /파싱하지 못함/,
);
assert.throws(() => parseVsslXml("<OpenAPI_ServiceResponse><cmmMsgHeader><returnReasonCode>30</returnReasonCode><errMsg>SERVICE_KEY_IS_NOT_REGISTERED_ERROR</errMsg></cmmMsgHeader></OpenAPI_ServiceResponse>"), /API 오류\(30\)/);
console.log("parseVsslXml ok");

const usd = (p) => Number(p.replace("$", ""));
assert.ok(usd(PRICES["/busan-arrival-brief"]) < usd(PRICES["/wave"]) + usd(PRICES["/tide"]) + usd(PRICES["/congestion"]));
assert.equal(FRESH_SECS["/busan-arrival-brief"], Math.min(FRESH_SECS["/wave"], FRESH_SECS["/tide"], FRESH_SECS["/congestion"]));
const okStub = (source) => async () => ({ source });
const brief = await arrivalBrief(okStub("sample"), okStub("khoa"), okStub("mof"));
assert.deepEqual([brief.wave.source, brief.tide.source, brief.congestion.source], ["sample", "khoa", "mof"]);
await assert.rejects(arrivalBrief(async () => { throw new Error("wave down"); }, okStub("khoa"), okStub("mof")), /wave down/);
await assert.rejects(arrivalBrief(okStub("kma"), async () => { throw new Error("tide down"); }, okStub("mof")), /tide down/);
await assert.rejects(arrivalBrief(okStub("kma"), okStub("khoa"), async () => { throw new Error("congestion down"); }), /congestion down/);
console.log("brief ok");
