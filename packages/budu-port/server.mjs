// budu-port — 부산항 데이터를 AI 에이전트에게 x402(솔라나 데브넷·메인넷 USDC)로 건당 파는 판매자.
//
// 표준만 쓴다: 공식 미들웨어 `@x402/express` + 솔라나 `exact` 스킴 + 공개 페이실리테이터(데브넷 x402.org · 메인넷 PayAI 기본).
// 어떤 x402 솔라나 지갑으로도 살 수 있다 — 부두는 그중 «사람이 통제하는» 지갑일 뿐이다.
//
// 🔴 진짜/샘플 구분: 응답마다 `source` 가 있다 — "kma"(기상청) | "khoa"(국립해양조사원) | "mof"(해양수산부 Port-MIS) | "sample".
//    /wave 는 KMA_AUTH_KEY, /tide·/congestion 은 DATA_GO_KR_KEY(공공데이터포털 인증키)가 있으면 실데이터를 부른다.
//    키가 없으면 샘플을 내되 `live_error` 에 이유를 적고, 키가 있는데 실호출이 실패하면 샘플로 바꿔치지 않고 502(정산 취소).
//    부산항만공사·포트아이와 연동했다고 말하지 않는다.
//
// 신선도: 응답마다 `Cache-Control: max-age` 를 단다 — 데이터가 바뀌는 주기(파고 30분 · 물때 12시간 · 혼잡 15분).
//    상대 날짜(오늘 물때·입항 묶음)는 다음 KST 자정까지만 캐시한다.
// 묶음: /busan-arrival-brief 는 파고·조석·혼잡을 한 번 결제로 판다(따로 사면 세 번 결제).
// 무료: / (카탈로그) · /stats (엔드포인트별 판매 건수) · /health (생존 확인) · /ready (결제 준비 확인).
//
// 실행(데브넷): `npm run setup-seller`(한 번) → `KMA_AUTH_KEY=… DATA_GO_KR_KEY=… npm start`
// 실행(메인넷): `NETWORK=mainnet PAY_TO=<솔라나주소> KMA_AUTH_KEY=… DATA_GO_KR_KEY=… npm start`

import { AsyncLocalStorage } from "node:async_hooks";
import express from "express";
import { paymentMiddleware, x402ResourceServer } from "@x402/express";
import { ExactSvmScheme } from "@x402/svm/exact/server";
import { HTTPFacilitatorClient } from "@x402/core/server";

import {
  buildFacilitatorAuthHeaders,
  decodeServiceKey,
  PAID_PATHS,
  parseListenConfig,
  PRICES,
  resolveNetwork,
  resolvePayTo,
  ROUTE_DEADLINE_MS,
  SHUTDOWN_GRACE_MS,
  validateFacilitatorUrl,
  validatePublicUrl,
} from "./lib/config.mjs";
import { validatePaidResponse } from "./lib/pay-on-success.mjs";
import { attachSourceAudit, readSourceAudit } from "./lib/meta-receipt.mjs";
import { kstDate, now } from "./lib/time.mjs";
import { fetchLiveWave, sampleWave } from "./lib/kma.mjs";
import { fetchLiveTide, sampleTide } from "./lib/khoa.mjs";
import { fetchLiveCongestion, sampleCongestion } from "./lib/mof.mjs";
import { createPaidGuardMiddleware, wrapFacilitatorClient } from "./lib/x402.mjs";
import { registerFreeRoutes, registerPaidRoutes } from "./lib/routes.mjs";
import { parseUsdcUnits } from "./lib/money.mjs";
import { initGatewayAccounting, registerSettlementRoutes } from "./lib/settlement-routes.mjs";

export {
  buildFacilitatorAuthHeaders, canonicalPaidPath, createPayAiJwt, decodeServiceKey, FRESH_SECS, isPayAiHost,
  isValidSolanaAddress, isValidSolanaSignature, loadPayAiPrivateKey, parseListenConfig, PRICES, readDevnetSellerAddress,
  resolveNetwork, safeErrorDetail, validateFacilitatorUrl, validatePublicUrl,
} from "./lib/config.mjs";
export {
  extractTideDateQuery, parseKmaTmMs, parseKstMs, parseQueryDate, secondsUntilEndOfKstDay, secondsUntilKstMidnight,
} from "./lib/time.mjs";
export { num, parseSeaObs, selectWaveStationObservation } from "./lib/kma.mjs";
export { parseTideFcst } from "./lib/khoa.mjs";
export { arrivalBrief, facilityGroup, parseVsslXml, summarizeCongestion } from "./lib/mof.mjs";
export { wrapFacilitatorClient } from "./lib/x402.mjs";
export {
  buildUnsettledErrorBody, hasExplicitErrorField, PAY_ON_SUCCESS_HEADER, PAY_ON_SUCCESS_POLICY,
  UpstreamTimeoutError, validatePaidResponse, withUpstreamDeadline,
} from "./lib/pay-on-success.mjs";
export {
  buildMetaReceipt, buildSourceAudit, buildVerifyUrl, combineSourceAudits,
  runAttestationHooks, sha256Hex, SOURCE_HASH_HEADER, SUPPORTED_PROOF_HOOKS, VERIFY_URL_HEADER,
} from "./lib/meta-receipt.mjs";
export { formatUsdcUnits, normalizeDomain, parseMicroUnits, parseSignerKeyBytes, parseUsdcUnits, verifySupplierDomain } from "./lib/money.mjs";
export { calculateFeeSplit, createSupplierRegistry, FEE_POLICY_SUMMARY, normalizeSupplier } from "./lib/suppliers.mjs";
export { createRevenueLedger } from "./lib/ledger.mjs";
export {
  broadcastAndConfirmPayout, buildSignedUsdcPayout, createPayoutRunner, executeUsdcPayout, explorerTxUrl,
  planSupplierPayouts, verifyOnChainUsdcTransfer,
} from "./lib/payout.mjs";

/** Express 앱과 제어 핸들을 생성한다. import 시 네트워크 호출을 하지 않도록 분리했다. */
export function createApp(options = {}) {
  const env = options.env ?? process.env;
  const net = options.net ?? resolveNetwork(env.NETWORK);
  const facilitatorUrl = options.facilitatorUrl ?? validateFacilitatorUrl(env.FACILITATOR_URL, net);
  const publicUrl = options.publicUrl ?? validatePublicUrl(env.PUBLIC_URL, net);
  const kmaKey = (options.kmaKey ?? env.KMA_AUTH_KEY ?? "").trim();
  const rawDataGoKrKey = (options.dataGoKrKey ?? env.DATA_GO_KR_KEY ?? "").trim();
  const dataGoKrKey = decodeServiceKey(rawDataGoKrKey);
  const payAiKeyId = (options.payAiKeyId ?? env.PAYAI_API_KEY_ID ?? "").trim();
  const payAiKeySecret = (options.payAiKeySecret ?? env.PAYAI_API_KEY_SECRET ?? "").trim();
  const facApiKey = (options.facilitatorApiKey ?? env.FACILITATOR_API_KEY ?? "").trim();
  const facAuthHeader = (options.facilitatorAuthHeader ?? env.FACILITATOR_AUTH_HEADER ?? "").trim();
  const adminApiToken = (options.adminApiToken ?? env.ADMIN_API_TOKEN ?? "").trim();
  const secrets = [kmaKey, rawDataGoKrKey, dataGoKrKey, payAiKeySecret, facApiKey, facAuthHeader, adminApiToken];

  const sellerFile = options.sellerFile ?? new URL("./.seller-devnet.json", import.meta.url);
  const payTo = resolvePayTo(net, (options.payTo ?? env.PAY_TO ?? "").trim(), sellerFile);
  const { registry, ledger, runPayout } = initGatewayAccounting({ options, env, net, payTo });

  const facilitatorAuth = options.facilitatorClient
    ? undefined
    : buildFacilitatorAuthHeaders(facApiKey, facAuthHeader, { payAiKeyId, payAiKeySecret, facilitatorUrl });

  const baseClient =
    options.facilitatorClient ??
    new HTTPFacilitatorClient({
      url: facilitatorUrl,
      ...(facilitatorAuth ? { createAuthHeaders: facilitatorAuth } : {}),
    });

  const reqStore = new AsyncLocalStorage();
  let shuttingDown = false;
  let inFlightPaid = 0;
  let inFlightSettles = 0;
  let drainResolvers = [];
  const notifyDrained = () => {
    if (inFlightPaid === 0 && inFlightSettles === 0 && drainResolvers.length > 0) {
      const list = drainResolvers;
      drainResolvers = [];
      for (const fn of list) fn();
    }
  };

  const safeClient = wrapFacilitatorClient(baseClient, net, secrets, {
    onSettleStart: () => {
      inFlightSettles += 1;
    },
    onSettleSuccess: async (res) => {
      const ctx = reqStore.getStore();
      if (!ctx) return;
      ctx.settlementTx = res.transaction;
      const priceStr = PRICES[ctx.paidPath];
      if (priceStr) {
        try {
          const rec = ledger.recordSale({
            tx: res.transaction,
            path: ctx.paidPath,
            grossUnits: parseUsdcUnits(priceStr),
            payer: res.payer ?? "",
          });
          await rec.flush;
        } catch (err) {
          ledger.markUnhealthy(err instanceof Error ? err.message : String(err));
          throw err;
        }
      }
    },
    onSettleEnd: () => {
      const ctx = reqStore.getStore();
      ctx?.releaseSaleCap?.();
      inFlightSettles = Math.max(0, inFlightSettles - 1);
      notifyDrained();
    },
  });
  const resourceServer = new x402ResourceServer(safeClient).register(net.id, new ExactSvmScheme());

  // 성공 후 정산(Pay-on-Success) 최종 관문:
  // 클라이언트 연결 종료 · HTTP 2xx 아님 · JSON 스키마 위반 · 명시적 최상위 에러 필드 중 하나라도 걸리면
  // `facilitator.settle()` 을 절대 실행하지 않는다(단순 `"error"` 부분 문자열 매칭은 사용하지 않음).
  resourceServer.onBeforeSettle(async (context) => {
    const ctx = reqStore.getStore();
    if (!ledger.isHealthy() || !ledger.canAcceptSale()) {
      return { abort: true, reason: "ledger_unavailable", message: "원장 저장소가 준비되지 않아 정산을 취소했습니다." };
    }
    if (ctx && (ctx.aborted || ctx.res.destroyed || ctx.res.socket?.destroyed)) {
      return { abort: true, reason: "client_disconnected", message: "클라이언트 연결이 종료되어 정산을 취소했습니다." };
    }
    if (ctx?.deadlineAt != null && performance.now() > ctx.deadlineAt) {
      return { abort: true, reason: "upstream_deadline_exceeded", message: "업스트림 제한 시간을 초과해 정산을 취소했습니다." };
    }
    const statusCode = ctx ? ctx.res.statusCode : 200;
    const headers = context?.transportContext?.responseHeaders ?? {};
    const contentType = headers["content-type"] ?? headers["Content-Type"] ?? (ctx ? String(ctx.res.getHeader("content-type") ?? "") : "");
    const body = context?.transportContext?.responseBody;
    const check = validatePaidResponse(ctx?.paidPath ?? null, statusCode, contentType, body);
    if (!check.ok) {
      return { abort: true, reason: check.reason, message: check.message };
    }
    if (ctx?.deadlineAt != null && performance.now() > ctx.deadlineAt) {
      return { abort: true, reason: "upstream_deadline_exceeded", message: "업스트림 제한 시간을 초과해 정산을 취소했습니다." };
    }
    const releaseCap = ledger.reserveSaleCapacity(4096);
    if (!releaseCap) {
      return { abort: true, reason: "ledger_capacity_exhausted", message: "원장 저장 용량이 부족해 정산을 취소했습니다." };
    }
    if (ctx) ctx.releaseSaleCap = releaseCap;
    return undefined;
  });

  const liveSources = {
    wave: kmaKey ? "kma" : "sample",
    tide: dataGoKrKey ? "khoa" : "sample",
    congestion: dataGoKrKey ? "mof" : "sample",
  };
  const briefDesc = `부산항 입항 판단 묶음 — 파고(${kmaKey ? "기상청" : "샘플"})·조석(${dataGoKrKey ? "국립해양조사원" : "샘플"})·혼잡(${dataGoKrKey ? "해양수산부" : "샘플"})`;
  const offer = (_path, price, description) => ({
    accepts: [{ scheme: "exact", price, network: net.id, payTo, maxTimeoutSeconds: 120 }],
    description,
    mimeType: "application/json",
  });

  const waveData =
    options.waveData ??
    (async (signal) => {
      if (!kmaKey) return sampleWave("KMA_AUTH_KEY 가 설정되지 않음");
      const stations = await fetchLiveWave(kmaKey, signal);
      const out = { source: "kma", provider: "기상청 API허브 해양관측(sea_obs)", fetched_at: now(), stations };
      const audit = readSourceAudit(stations);
      return audit ? attachSourceAudit(out, audit) : out;
    });
  const tideData =
    options.tideData ??
    (async (dateYmd = kstDate(), signal = null) => {
      if (!dataGoKrKey) return sampleTide("DATA_GO_KR_KEY 가 설정되지 않음", dateYmd);
      return fetchLiveTide(dataGoKrKey, dateYmd, signal);
    });
  const congestionData =
    options.congestionData ??
    (async (signal = null) => {
      if (!dataGoKrKey) return sampleCongestion("DATA_GO_KR_KEY 가 설정되지 않음");
      return fetchLiveCongestion(dataGoKrKey, signal);
    });

  const app = express();
  app.disable("x-powered-by");
  app.set("etag", false);
  const trustProxy = String(env.TRUST_PROXY ?? "").trim();
  if (trustProxy) {
    app.set("trust proxy", trustProxy === "true" ? true : /^\d+$/.test(trustProxy) ? Number(trustProxy) : trustProxy);
  }

  // PUBLIC_URL 이 설정된 경우 x402 `resource.url` 에 공개 스킴·호스트를 적용하되 `?date=` 등 쿼리는 그대로 보존한다.
  const parsedPublic = publicUrl ? new URL(publicUrl) : null;
  if (parsedPublic) {
    const pubProto = parsedPublic.protocol.slice(0, -1);
    const pubHost = parsedPublic.host;
    const pubPrefix = parsedPublic.pathname.replace(/\/+$/, "");
    app.use((req, _res, next) => {
      Object.defineProperty(req, "protocol", { value: pubProto, configurable: true });
      req.headers.host = pubHost;
      if (pubPrefix && !req.originalUrl.startsWith(pubPrefix + "/") && req.originalUrl !== pubPrefix) {
        req.originalUrl = `${pubPrefix}${req.originalUrl}`;
      }
      next();
    });
  }

  const routeDeadlineMs = options.routeDeadlineMs ?? ROUTE_DEADLINE_MS;
  const started = new Date().toISOString();
  const sold = Object.fromEntries(PAID_PATHS.map((p) => [p, 0]));
  registerFreeRoutes(app, {
    net, payTo, kmaKey, dataGoKrKey, liveSources, safeClient, sold, started,
    isShuttingDown: () => shuttingDown, routeDeadlineMs, ledger,
  });
  registerSettlementRoutes(app, {
    net,
    payTo,
    publicUrl,
    orgDomain: (options.orgDomain ?? env.ORG_DOMAIN ?? "").trim(),
    domainVerified: options.domainVerified === true,
    registry,
    ledger,
    runPayout,
    adminApiToken,
    kmaKey,
    dataGoKrKey,
    routeDeadlineMs,
    secrets,
  });

  app.use(
    createPaidGuardMiddleware({
      reqStore,
      sold,
      net,
      isShuttingDown: () => shuttingDown,
      onPaidStart: () => {
        inFlightPaid += 1;
      },
      onPaidEnd: () => {
        inFlightPaid = Math.max(0, inFlightPaid - 1);
        notifyDrained();
      },
    }),
  );

  const x402Middleware = paymentMiddleware(
    {
      "GET /wave": offer("/wave", PRICES["/wave"], kmaKey ? "부산 인근 파고·풍속 최신 관측 (기상청)" : "부산 인근 파고·풍속 최신 관측 (샘플)"),
      "GET /tide": offer("/tide", PRICES["/tide"], dataGoKrKey ? "부산항 만조·간조 예보 (국립해양조사원)" : "부산항 만조·간조 예보 (샘플)"),
      "GET /congestion": offer(
        "/congestion",
        PRICES["/congestion"],
        dataGoKrKey ? "부산항 정박지·터미널별 재항 선박 현황 (해양수산부)" : "부산항 터미널별 대기 선박·예상 대기 시간 (샘플)",
      ),
      "GET /busan-arrival-brief": offer("/busan-arrival-brief", PRICES["/busan-arrival-brief"], briefDesc),
    },
    resourceServer,
    undefined,
    undefined,
    options.syncFacilitatorOnStart ?? true,
  );
  // 종료 유예(beginShutdown)가 `settlement_pending` 재시도까지 포함해 미들웨어 완료를 끝까지 기다리게 감싼다.
  app.use((req, res, next) => {
    inFlightSettles += 1;
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      inFlightSettles = Math.max(0, inFlightSettles - 1);
      notifyDrained();
    };
    Promise.resolve(x402Middleware(req, res, next)).then(finish, (err) => {
      finish();
      next(err);
    });
  });

  registerPaidRoutes(app, {
    reqStore,
    waveData,
    tideData,
    congestionData,
    secrets,
    routeDeadlineMs,
    attestationHooks: options.attestationHooks ?? [],
  });

  async function beginShutdown(graceMs = SHUTDOWN_GRACE_MS) {
    shuttingDown = true;
    if (inFlightPaid !== 0 || inFlightSettles !== 0) {
      await Promise.race([
        new Promise((resolve) => drainResolvers.push(resolve)),
        new Promise((resolve) => setTimeout(resolve, graceMs)),
      ]);
    }
    try {
      await ledger.flush();
    } finally {
      ledger.close();
    }
  }

  return { app, net, payTo, facilitatorUrl, liveSources, sold, registry, ledger, runPayout, beginShutdown };
}

const NO_LISTEN = process.env.BUDU_PORT_NO_LISTEN === "1";
if (!NO_LISTEN) {
  let listenCfg;
  let instance;
  try {
    listenCfg = parseListenConfig(process.env.PORT, process.env.HOST);
    instance = createApp({ syncFacilitatorOnStart: true });
  } catch (e) {
    console.error(e instanceof Error ? e.message : String(e));
    process.exit(1);
  }

  const server = instance.app.listen(listenCfg.port, listenCfg.host, (err) => {
    if (err) {
      console.error(`서버 시작 실패: ${err.message}`);
      process.exit(1);
    }
    const addr = server.address();
    const actualPort = typeof addr === "object" && addr ? addr.port : listenCfg.port;
    console.log(
      `budu-port: http://${listenCfg.host}:${actualPort}  network=${instance.net.key} (${instance.net.id})  payTo=${instance.payTo}  facilitator=${instance.facilitatorUrl}  wave=${instance.liveSources.wave}  tide=${instance.liveSources.tide}  congestion=${instance.liveSources.congestion}`,
    );
  });

  server.on("error", (err) => {
    console.error(`서버 소켓 오류: ${err.message}`);
    process.exit(1);
  });

  let stopping = false;
  const shutdown = async (signalName) => {
    if (stopping) return;
    stopping = true;
    console.log(`${signalName} 수신 — 새 유료 요청을 차단하고 진행 중인 정산을 마무리합니다.`);
    server.close();
    await instance.beginShutdown(SHUTDOWN_GRACE_MS);
    process.exit(0);
  };
  process.on("SIGTERM", () => void shutdown("SIGTERM"));
  process.on("SIGINT", () => void shutdown("SIGINT"));
}
