// budu-port 무료·유료 Express 라우트 및 최종 오류 핸들러 등록.

import { FRESH_SECS, isValidSolanaAddress, PRICES, ROUTE_DEADLINE_MS, safeErrorDetail } from "./config.mjs";
import { buildSourceAudit, readSourceAudit, runAttestationHooks } from "./meta-receipt.mjs";
import { arrivalBrief } from "./mof.mjs";
import {
  buildUnsettledErrorBody,
  PAY_ON_SUCCESS_HEADER,
  PAY_ON_SUCCESS_POLICY,
  UpstreamTimeoutError,
  validatePaidResponse,
  withUpstreamDeadline,
} from "./pay-on-success.mjs";
import { FEE_POLICY_SUMMARY } from "./suppliers.mjs";
import { extractTideDateQuery, kstDate, secondsUntilEndOfKstDay } from "./time.mjs";

const WAVE_FAILED = "기상청 관측을 가져오지 못했어요 — 결제는 정산되지 않았습니다(0 USDC). 잠시 뒤 다시 시도하세요.";
const TIDE_FAILED = "국립해양조사원 조석 예보를 가져오지 못했어요 — 결제는 정산되지 않았습니다(0 USDC). 잠시 뒤 다시 시도하세요.";
const CONGESTION_FAILED = "해양수산부 선박운항 정보를 가져오지 못했어요 — 결제는 정산되지 않았습니다(0 USDC). 잠시 뒤 다시 시도하세요.";
const BRIEF_FAILED = "부산항 실데이터를 가져오지 못했어요 — 결제는 정산되지 않았습니다(0 USDC). 잠시 뒤 다시 시도하세요.";

export function registerFreeRoutes(
  app,
  { net, payTo, kmaKey, dataGoKrKey, liveSources, safeClient, sold, started, isShuttingDown, routeDeadlineMs = ROUTE_DEADLINE_MS, ledger = null },
) {
  app.get("/", (_req, res) => {
    res.json({
      name: "budu-port",
      about: `부산항 업무용 데이터 — x402(솔라나 ${net.label} USDC)로 건당 결제`,
      network: net.id,
      mode: net.key,
      payTo,
      pay_on_success: {
        enabled: true,
        policy: PAY_ON_SUCCESS_POLICY,
        scope: "budu-gateway",
        upstream_deadline_ms: routeDeadlineMs,
        guarantee: "업스트림 장애·타임아웃·스키마 검증 실패 시 정산을 실행하지 않습니다(0 USDC).",
      },
      fee_policy: FEE_POLICY_SUMMARY,
      endpoints: [
        { path: "/wave", price: "0.01 USDC", data: "부산 인근 파고·풍속·수온 최신 관측", source: kmaKey ? "kma (기상청 API허브 해양관측)" : "sample (기상청 키 미설정)" },
        { path: "/tide", price: "0.01 USDC", data: "부산항 만조·간조 예보", source: dataGoKrKey ? "khoa (국립해양조사원 조석예보)" : "sample (공공데이터포털 키 미설정)" },
        { path: "/congestion", price: "0.05 USDC", data: "부산항 최근 2일 입항 신고 기준 정박지·터미널별 선박 현황", source: dataGoKrKey ? "mof (해양수산부 선박운항정보 Port-MIS)" : "sample (공공데이터포털 키 미설정)" },
        { path: "/busan-arrival-brief", price: "0.06 USDC", data: "입항 판단 묶음 — 파고·조석·혼잡을 한 번에(따로 사면 0.07 USDC, 결제 세 번)", source: liveSources },
      ],
      fresh_secs: FRESH_SECS,
      directory: "/directory (무료)",
      stats: "/stats (무료)",
      health: "/health (무료)",
      ready: "/ready (무료)",
    });
  });

  app.get("/health", (_req, res) => {
    res.set("Cache-Control", "no-store");
    res.json({ ok: !isShuttingDown(), network: net.id, mode: net.key, uptime_secs: Math.floor(process.uptime()) });
  });

  app.get("/ready", async (_req, res) => {
    res.set("Cache-Control", "no-store");
    if (isShuttingDown()) {
      res.status(503).json({ ok: false, reason: "shutting_down" });
      return;
    }
    if (ledger && (!ledger.isHealthy() || !ledger.canAcceptSale())) {
      res.status(503).json({ ok: false, reason: "ledger_unhealthy", network: net.id });
      return;
    }
    try {
      const supported = await safeClient.getSupported();
      const kind = (supported?.kinds ?? []).find((k) => k.network === net.id && k.scheme === "exact");
      const feePayer = kind?.extra?.feePayer;
      if (!kind || !isValidSolanaAddress(feePayer)) {
        res.status(503).json({ ok: false, reason: "facilitator_unsupported_or_missing_fee_payer", network: net.id });
        return;
      }
      res.json({ ok: true, network: net.id, mode: net.key, feePayer });
    } catch {
      res.status(503).json({ ok: false, reason: "facilitator_unreachable", network: net.id });
    }
  });

  app.get("/stats", (_req, res) => {
    res.set("Cache-Control", "no-store");
    res.json({
      since: started,
      sold,
      prices: PRICES,
      ...(ledger ? { revenue: ledger.getSummary() } : {}),
    });
  });
}

export function registerPaidRoutes(
  app,
  { reqStore, waveData, tideData, congestionData, secrets, routeDeadlineMs = ROUTE_DEADLINE_MS, attestationHooks = [] },
) {
  const fresh = (res, path, maxAgeSecs = FRESH_SECS[path]) => {
    const secs = Math.floor(maxAgeSecs);
    res.set("Cache-Control", secs <= 0 ? "no-store" : `max-age=${secs}`);
  };
  const sendUnsettledError = (res, status, userMessage, code, err = null) => {
    if (err) console.error("upstream error:", safeErrorDetail(err, secrets));
    res.set("Cache-Control", "no-store");
    res.set(PAY_ON_SUCCESS_HEADER, "not-settled");
    res.status(status).json(buildUnsettledErrorBody(userMessage, code));
  };
  const sendUpstreamError = (res, userMessage, err, ctx = null) => {
    const isTimeout =
      err instanceof UpstreamTimeoutError ||
      err?.code === "UPSTREAM_TIMEOUT" ||
      err?.name === "TimeoutError" ||
      (err?.name === "AbortError" && !ctx?.aborted);
    if (isTimeout) {
      sendUnsettledError(
        res,
        504,
        `${userMessage} (업스트림 제한 시간 초과)`,
        "UPSTREAM_TIMEOUT",
        err,
      );
      return;
    }
    sendUnsettledError(res, 502, userMessage, "UPSTREAM_UNAVAILABLE", err);
  };
  const prepareSourceAudit = (paidPath, data) => {
    const existing = readSourceAudit(data);
    if (existing) return existing;
    const src = String(data?.source ?? paidPath.replace(/^\//, ""));
    return buildSourceAudit({
      source: src,
      provider: String(data?.provider ?? "budu-port"),
      collectedAt: String(data?.fetched_at ?? data?.observed_at ?? new Date().toISOString()),
      parts: [{ id: `fallback:${paidPath}`, raw: JSON.stringify(data), rawCaptured: false }],
      rawCaptured: false,
      hasSample: src === "sample",
    });
  };
  const runPaidPipeline = async (ctx, paidPath, fn) => {
    const deadlineAt = performance.now() + routeDeadlineMs;
    if (ctx) ctx.deadlineAt = deadlineAt;
    return withUpstreamDeadline(
      async (sig) => {
        const data = await fn(sig);
        const check = validatePaidResponse(paidPath, 200, "application/json", data);
        if (!check.ok) {
          return { invalidReason: check.reason, data: null, audit: null, attestations: [] };
        }
        const audit = prepareSourceAudit(paidPath, data);
        const remainMs = Math.max(0, deadlineAt - performance.now() - 25);
        const attestations =
          ctx && attestationHooks.length > 0
            ? await runAttestationHooks(
                attestationHooks,
                { paidPath, sourceAudit: audit, data },
                { signal: sig, deadlineMs: remainMs },
              )
            : [];
        return { invalidReason: null, data, audit, attestations };
      },
      ctx?.signal ?? null,
      routeDeadlineMs,
    );
  };
  const sendPipelineResult = (res, paidPath, result, ttlSecs, failMessage, ctx) => {
    if (ctx?.aborted) return void res.status(499).end();
    if (result.invalidReason) {
      sendUnsettledError(res, 502, failMessage, "UPSTREAM_INVALID_SCHEMA", new Error(result.invalidReason));
      return;
    }
    if (ctx?.deadlineAt != null && performance.now() > ctx.deadlineAt) {
      sendUpstreamError(res, failMessage, new UpstreamTimeoutError(routeDeadlineMs), ctx);
      return;
    }
    if (ctx) {
      ctx.sourceAudit = result.audit;
      ctx.attestations = result.attestations;
    }
    fresh(res, paidPath, ttlSecs);
    res.json(result.data);
  };

  app.get("/wave", async (_req, res) => {
    const ctx = reqStore.getStore();
    try {
      const result = await runPaidPipeline(ctx, "/wave", (sig) => waveData(sig));
      sendPipelineResult(res, "/wave", result, FRESH_SECS["/wave"], WAVE_FAILED, ctx);
    } catch (e) {
      sendUpstreamError(res, WAVE_FAILED, e, ctx);
    }
  });

  app.get("/tide", async (req, res) => {
    const ctx = reqStore.getStore();
    const { explicit, dateYmd } = extractTideDateQuery(req.query);
    if (!dateYmd) {
      sendUnsettledError(
        res,
        400,
        "date 형식이 올바르지 않아요 (YYYY-MM-DD 또는 YYYYMMDD) — 결제는 정산되지 않았습니다(0 USDC).",
        "INVALID_QUERY",
      );
      return;
    }
    try {
      const result = await runPaidPipeline(ctx, "/tide", (sig) => tideData(dateYmd, sig));
      if (!result.invalidReason && !explicit && ctx) {
        ctx.relativeDateYmd = dateYmd;
        ctx.relativeMaxSecs = FRESH_SECS["/tide"];
      }
      const ttl = explicit ? FRESH_SECS["/tide"] : Math.min(FRESH_SECS["/tide"], secondsUntilEndOfKstDay(dateYmd));
      sendPipelineResult(res, "/tide", result, ttl, TIDE_FAILED, ctx);
    } catch (e) {
      sendUpstreamError(res, TIDE_FAILED, e, ctx);
    }
  });

  app.get("/congestion", async (_req, res) => {
    const ctx = reqStore.getStore();
    try {
      const result = await runPaidPipeline(ctx, "/congestion", (sig) => congestionData(sig));
      sendPipelineResult(res, "/congestion", result, FRESH_SECS["/congestion"], CONGESTION_FAILED, ctx);
    } catch (e) {
      sendUpstreamError(res, CONGESTION_FAILED, e, ctx);
    }
  });

  app.get("/busan-arrival-brief", async (_req, res) => {
    const ctx = reqStore.getStore();
    const briefDateYmd = kstDate();
    try {
      const result = await runPaidPipeline(ctx, "/busan-arrival-brief", (sig) =>
        arrivalBrief(
          (s) => waveData(s),
          (s) => tideData(briefDateYmd, s),
          (s) => congestionData(s),
          sig,
        ),
      );
      if (!result.invalidReason && ctx) {
        ctx.relativeDateYmd = briefDateYmd;
        ctx.relativeMaxSecs = FRESH_SECS["/busan-arrival-brief"];
      }
      const ttl = Math.min(FRESH_SECS["/busan-arrival-brief"], secondsUntilEndOfKstDay(briefDateYmd));
      sendPipelineResult(res, "/busan-arrival-brief", result, ttl, BRIEF_FAILED, ctx);
    } catch (e) {
      sendUpstreamError(res, BRIEF_FAILED, e, ctx);
    }
  });

  // 최종 오류 핸들러 — NODE_ENV 와 무관하게 스택 트레이스를 외부에 노출하지 않는다.
  app.use((err, _req, res, _next) => {
    console.error("unhandled server error:", safeErrorDetail(err, secrets));
    if (res.headersSent) return;
    sendUnsettledError(res, 500, "서버 내부 오류가 발생했습니다 — 결제는 정산되지 않았습니다(0 USDC).", "INTERNAL_ERROR");
  });
}
