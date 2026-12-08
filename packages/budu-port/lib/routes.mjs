// budu-port 무료·유료 Express 라우트 및 최종 오류 핸들러 등록.

import { attachAttribution, secondsUntilNextTide } from "./brief.mjs";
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
import { extractTideDateQuery, kstDate, kstNextDate, parseKstMs, secondsUntilEndOfKstDay } from "./time.mjs";
import { readUpstreamExpiresAt } from "./upstream-cache.mjs";

const WAVE_FAILED = "기상청 관측을 가져오지 못했어요 — 결제는 정산되지 않았습니다(0 USDC). 잠시 뒤 다시 시도하세요.";
const TIDE_FAILED = "국립해양조사원 조석 예보를 가져오지 못했어요 — 결제는 정산되지 않았습니다(0 USDC). 잠시 뒤 다시 시도하세요.";
const CONGESTION_FAILED = "해양수산부 선박운항 정보를 가져오지 못했어요 — 결제는 정산되지 않았습니다(0 USDC). 잠시 뒤 다시 시도하세요.";
const BRIEF_FAILED = "부산항 실데이터를 가져오지 못했어요 — 결제는 정산되지 않았습니다(0 USDC). 잠시 뒤 다시 시도하세요.";

function formatCatalogPrice(priceStr) {
  const num = String(priceStr ?? "$0").replace(/^\$/, "").trim();
  return num === "0" || num === "0.00" ? "무료 (0 USDC)" : `${num} USDC`;
}

export function registerFreeRoutes(
  app,
  {
    net,
    payTo,
    kmaKey,
    dataGoKrKey,
    liveSources,
    safeClient,
    sold,
    freeServed = {},
    pricing = { chargePublicRaw: false, prices: PRICES },
    orgName = "",
    orgBizNo = "",
    orgLei = "",
    started,
    isShuttingDown,
    routeDeadlineMs = ROUTE_DEADLINE_MS,
    ledger = null,
  },
) {
  app.get("/", (_req, res) => {
    const prices = pricing.prices ?? PRICES;
    const rawMode = pricing.chargePublicRaw ? "public_raw_paid" : "public_raw_free";
    res.json({
      name: "budu-port",
      about: pricing.chargePublicRaw
        ? `부산항 업무용 데이터 — x402(솔라나 ${net.label} USDC) 건당 결제 (하위 호환 유료 원본 모드)`
        : `부산항 업무용 데이터 — 공공 원본 3종 무료 · 가공 입항 브리핑 x402(솔라나 ${net.label} USDC) 건당 결제`,
      network: net.id,
      mode: net.key,
      payTo,
      charge_public_raw: Boolean(pricing.chargePublicRaw),
      pay_on_success: {
        enabled: true,
        policy: PAY_ON_SUCCESS_POLICY,
        scope: "budu-gateway",
        upstream_deadline_ms: routeDeadlineMs,
        guarantee: "업스트림 장애·타임아웃·스키마 검증 실패 시 정산을 실행하지 않습니다(0 USDC).",
      },
      fee_policy: FEE_POLICY_SUMMARY,
      endpoints: [
        {
          path: "/wave",
          price: formatCatalogPrice(prices["/wave"]),
          billing_mode: rawMode,
          data: "부산 인근 파고·풍속·수온 최신 관측",
          source: kmaKey ? "kma (기상청 API허브 해양관측)" : "sample (기상청 키 미설정)",
        },
        {
          path: "/tide",
          price: formatCatalogPrice(prices["/tide"]),
          billing_mode: rawMode,
          data: "부산항 만조·간조 예보",
          source: dataGoKrKey ? "khoa (국립해양조사원 조석예보)" : "sample (공공데이터포털 키 미설정)",
        },
        {
          path: "/congestion",
          price: formatCatalogPrice(prices["/congestion"]),
          billing_mode: rawMode,
          data: "부산항 최근 2일 입항 신고 기준 정박지·터미널별 선박 현황",
          source: dataGoKrKey ? "mof (해양수산부 선박운항정보 Port-MIS)" : "sample (공공데이터포털 키 미설정)",
        },
        {
          path: "/busan-arrival-brief",
          price: formatCatalogPrice(prices["/busan-arrival-brief"]),
          billing_mode: "processed_brief",
          data: "가공 입항 판단 브리핑 — 파고·조석·혼잡 통합 + 체선(Demurrage) 리스크 등급·공식 출처 고지",
          source: liveSources,
        },
      ],
      fresh_secs: FRESH_SECS,
      well_known: "/.well-known/budu.json (무료)",
      directory: "/directory (무료)",
      stats: "/stats (무료)",
      health: "/health (무료)",
      ready: "/ready (무료)",
    });
  });

  app.get("/.well-known/budu.json", (_req, res) => {
    res.set("Access-Control-Allow-Origin", "*");
    res.set("Cache-Control", "public, max-age=300");
    const name = String(orgName || "부두 부산항 데이터 게이트웨이 · Budu Port").trim().slice(0, 64);
    const body = { v: 1, name, wallets: [payTo] };
    if (orgBizNo) body.biz_no = orgBizNo;
    if (orgLei) body.lei = orgLei;
    res.json(body);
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
      free_served: freeServed,
      prices: pricing.prices ?? PRICES,
      charge_public_raw: Boolean(pricing.chargePublicRaw),
      ...(ledger ? { revenue: ledger.getSummary() } : {}),
    });
  });
}

export function registerPaidRoutes(
  app,
  {
    reqStore,
    waveData,
    tideData,
    congestionData,
    secrets,
    routeDeadlineMs = ROUTE_DEADLINE_MS,
    attestationHooks = [],
    freeServed = {},
    isShuttingDown = () => false,
    onFreeStart = () => {},
    onFreeEnd = () => {},
    nowFn = () => Date.now(),
  },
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
    if (ctx?.aborted) {
      if (!res.headersSent) res.status(499).end();
      return;
    }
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
  const runPaidPipeline = async (paidCtx, sigCtx, paidPath, fn) => {
    const deadlineAt = performance.now() + routeDeadlineMs;
    if (sigCtx) sigCtx.deadlineAt = deadlineAt;
    if (paidCtx) paidCtx.deadlineAt = deadlineAt;
    return withUpstreamDeadline(
      async (sig) => {
        const data = await fn(sig);
        const check = validatePaidResponse(paidPath, 200, "application/json", data);
        if (!check.ok) {
          return { invalidReason: check.reason, data: null, audit: null, attestations: [] };
        }
        const audit = prepareSourceAudit(paidPath, data);
        const remainMs = Math.max(0, deadlineAt - performance.now() - 25);
        // 증명 훅(attestationHooks)은 실제 유료 결제 요청(`paidCtx`)에서만 실행한다.
        const attestations =
          paidCtx && attestationHooks.length > 0
            ? await runAttestationHooks(
                attestationHooks,
                { paidPath, sourceAudit: audit, data },
                { signal: sig, deadlineMs: remainMs },
              )
            : [];
        return { invalidReason: null, data, audit, attestations };
      },
      sigCtx?.signal ?? null,
      routeDeadlineMs,
    );
  };
  const sendPipelineResult = (res, paidPath, result, ttlSecs, failMessage, ctx, sigCtx = ctx) => {
    if (sigCtx?.aborted) return void res.status(499).end();
    if (result.invalidReason) {
      return void sendUnsettledError(res, 502, failMessage, "UPSTREAM_INVALID_SCHEMA", new Error(result.invalidReason));
    }
    if (sigCtx?.deadlineAt != null && performance.now() > sigCtx.deadlineAt) {
      return void sendUpstreamError(res, failMessage, new UpstreamTimeoutError(routeDeadlineMs), sigCtx);
    }
    const expMs = readUpstreamExpiresAt(result.data);
    const cappedTtl = expMs != null ? Math.min(ttlSecs, Math.max(0, Math.floor((expMs - nowFn()) / 1000))) : ttlSecs;
    if (ctx) {
      ctx.sourceAudit = result.audit;
      ctx.attestations = result.attestations;
      if (expMs != null) {
        ctx.relativeMaxSecs = ctx.relativeMaxSecs != null ? Math.min(ctx.relativeMaxSecs, cappedTtl) : cappedTtl;
        ctx.relativeUntilMs = ctx.relativeUntilMs != null ? Math.min(ctx.relativeUntilMs, expMs) : expMs;
      }
    } else if (paidPath in freeServed) {
      freeServed[paidPath] += 1;
    }
    fresh(res, paidPath, cappedTtl);
    res.json(result.data);
  };

  /** 무료 공공 원본 경로용 종료 검사 · 인플라이트 추적(응답 finish/close 해제) · 연결 종료 래퍼. */
  const withFreeContext = async (req, res, ctx, fn) => {
    if (ctx) return fn(ctx, ctx);
    if (isShuttingDown()) {
      res.set("Cache-Control", "no-store").set("Connection", "close");
      return void res.status(503).json({ error: "서버가 종료 중입니다." });
    }
    onFreeStart();
    const ac = new AbortController();
    const freeCtx = { aborted: false, signal: ac.signal };
    let released = false;
    const onAborted = () => { freeCtx.aborted = true; ac.abort(new Error("client_aborted")); };
    const releaseFree = () => {
      if (released) return;
      released = true;
      req.off("aborted", onAborted);
      res.off("close", onClose);
      res.off("finish", releaseFree);
      onFreeEnd();
    };
    const onClose = () => {
      if (!res.writableEnded) { freeCtx.aborted = true; ac.abort(new Error("client_closed")); }
      releaseFree();
    };
    req.on("aborted", onAborted);
    res.on("close", onClose);
    res.on("finish", releaseFree);
    try {
      return await fn(null, freeCtx);
    } finally {
      if (res.writableFinished || res.destroyed || !res.headersSent) releaseFree();
    }
  };

  app.get("/wave", async (req, res) => {
    await withFreeContext(req, res, reqStore.getStore(), async (ctx, sigCtx) => {
      try {
        const result = await runPaidPipeline(ctx, sigCtx, "/wave", async (sig) => attachAttribution(await waveData(sig), "wave"));
        sendPipelineResult(res, "/wave", result, FRESH_SECS["/wave"], WAVE_FAILED, ctx, sigCtx);
      } catch (e) {
        sendUpstreamError(res, WAVE_FAILED, e, sigCtx);
      }
    });
  });

  app.get("/tide", async (req, res) => {
    await withFreeContext(req, res, reqStore.getStore(), async (ctx, sigCtx) => {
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
        const result = await runPaidPipeline(ctx, sigCtx, "/tide", async (sig) =>
          attachAttribution(await tideData(dateYmd, sig), "tide"),
        );
        if (!result.invalidReason && !explicit && ctx) {
          ctx.relativeDateYmd = dateYmd;
          ctx.relativeMaxSecs = FRESH_SECS["/tide"];
        }
        const ttl = explicit ? FRESH_SECS["/tide"] : Math.min(FRESH_SECS["/tide"], secondsUntilEndOfKstDay(dateYmd, nowFn()));
        sendPipelineResult(res, "/tide", result, ttl, TIDE_FAILED, ctx, sigCtx);
      } catch (e) {
        sendUpstreamError(res, TIDE_FAILED, e, sigCtx);
      }
    });
  });

  app.get("/congestion", async (req, res) => {
    await withFreeContext(req, res, reqStore.getStore(), async (ctx, sigCtx) => {
      try {
        const result = await runPaidPipeline(ctx, sigCtx, "/congestion", async (sig) =>
          attachAttribution(await congestionData(sig), "congestion"),
        );
        sendPipelineResult(res, "/congestion", result, FRESH_SECS["/congestion"], CONGESTION_FAILED, ctx, sigCtx);
      } catch (e) {
        sendUpstreamError(res, CONGESTION_FAILED, e, sigCtx);
      }
    });
  });

  app.get("/busan-arrival-brief", async (_req, res) => {
    const ctx = reqStore.getStore();
    const curMs = nowFn();
    const briefDateYmd = kstDate(new Date(curMs));
    const nextDateYmd = kstNextDate(briefDateYmd);
    try {
      const result = await runPaidPipeline(ctx, ctx, "/busan-arrival-brief", (sig) =>
        arrivalBrief(
          (s) => waveData(s),
          (s) => tideData(briefDateYmd, s),
          (s) => congestionData(s),
          sig,
          curMs,
          { nextDayTide: (s) => tideData(nextDateYmd, s) },
        ),
      );
      const nextIso = result.data?.advisory?.next_tide?.next_event?.time_iso ?? null;
      const nextTideSecs = result.data ? secondsUntilNextTide(result.data.advisory, nowFn()) : null;
      const maxBriefSecs =
        nextTideSecs != null ? Math.min(FRESH_SECS["/busan-arrival-brief"], nextTideSecs) : FRESH_SECS["/busan-arrival-brief"];
      if (!result.invalidReason && ctx) {
        ctx.relativeDateYmd = briefDateYmd;
        ctx.relativeMaxSecs = maxBriefSecs;
        ctx.relativeUntilMs = nextIso ? parseKstMs(nextIso) : null;
      }
      const ttl = Math.min(maxBriefSecs, secondsUntilEndOfKstDay(briefDateYmd, nowFn()));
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
