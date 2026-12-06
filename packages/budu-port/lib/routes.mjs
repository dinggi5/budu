// budu-port 무료·유료 Express 라우트 및 최종 오류 핸들러 등록.

import { FRESH_SECS, isValidSolanaAddress, PRICES, safeErrorDetail } from "./config.mjs";
import { arrivalBrief } from "./mof.mjs";
import { extractTideDateQuery, kstDate, secondsUntilEndOfKstDay } from "./time.mjs";

const WAVE_FAILED = "기상청 관측을 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";
const TIDE_FAILED = "국립해양조사원 조석 예보를 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";
const CONGESTION_FAILED = "해양수산부 선박운항 정보를 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";
const BRIEF_FAILED = "부산항 실데이터를 가져오지 못했어요 — 결제는 정산되지 않습니다. 잠시 뒤 다시 시도하세요.";

export function registerFreeRoutes(app, { net, payTo, kmaKey, dataGoKrKey, liveSources, safeClient, sold, started, isShuttingDown }) {
  app.get("/", (_req, res) => {
    res.json({
      name: "budu-port",
      about: `부산항 업무용 데이터 — x402(솔라나 ${net.label} USDC)로 건당 결제`,
      network: net.id,
      mode: net.key,
      payTo,
      endpoints: [
        { path: "/wave", price: "0.01 USDC", data: "부산 인근 파고·풍속·수온 최신 관측", source: kmaKey ? "kma (기상청 API허브 해양관측)" : "sample (기상청 키 미설정)" },
        { path: "/tide", price: "0.01 USDC", data: "부산항 만조·간조 예보", source: dataGoKrKey ? "khoa (국립해양조사원 조석예보)" : "sample (공공데이터포털 키 미설정)" },
        { path: "/congestion", price: "0.05 USDC", data: "부산항 최근 2일 입항 신고 기준 정박지·터미널별 선박 현황", source: dataGoKrKey ? "mof (해양수산부 선박운항정보 Port-MIS)" : "sample (공공데이터포털 키 미설정)" },
        { path: "/busan-arrival-brief", price: "0.06 USDC", data: "입항 판단 묶음 — 파고·조석·혼잡을 한 번에(따로 사면 0.07 USDC, 결제 세 번)", source: liveSources },
      ],
      fresh_secs: FRESH_SECS,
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
    res.json({ since: started, sold, prices: PRICES });
  });
}

export function registerPaidRoutes(app, { reqStore, waveData, tideData, congestionData, secrets }) {
  const fresh = (res, path, maxAgeSecs = FRESH_SECS[path]) => {
    const secs = Math.floor(maxAgeSecs);
    res.set("Cache-Control", secs <= 0 ? "no-store" : `max-age=${secs}`);
  };
  const sendUpstreamError = (res, userMessage, err) => {
    console.error("upstream error:", safeErrorDetail(err, secrets));
    res.set("Cache-Control", "no-store");
    res.status(502).json({ error: userMessage, code: "UPSTREAM_UNAVAILABLE" });
  };

  app.get("/wave", async (_req, res) => {
    const ctx = reqStore.getStore();
    try {
      const data = await waveData(ctx?.signal ?? null);
      if (ctx?.aborted) return void res.status(499).end();
      fresh(res, "/wave");
      res.json(data);
    } catch (e) {
      sendUpstreamError(res, WAVE_FAILED, e);
    }
  });

  app.get("/tide", async (req, res) => {
    const ctx = reqStore.getStore();
    const { explicit, dateYmd } = extractTideDateQuery(req.query);
    if (!dateYmd) {
      res.set("Cache-Control", "no-store");
      res.status(400).json({ error: "date 형식이 올바르지 않아요 (YYYY-MM-DD 또는 YYYYMMDD) — 결제는 정산되지 않습니다." });
      return;
    }
    try {
      const data = await tideData(dateYmd, ctx?.signal ?? null);
      if (ctx?.aborted) return void res.status(499).end();
      if (!explicit && ctx) {
        ctx.relativeDateYmd = dateYmd;
        ctx.relativeMaxSecs = FRESH_SECS["/tide"];
      }
      const ttl = explicit ? FRESH_SECS["/tide"] : Math.min(FRESH_SECS["/tide"], secondsUntilEndOfKstDay(dateYmd));
      fresh(res, "/tide", ttl);
      res.json(data);
    } catch (e) {
      sendUpstreamError(res, TIDE_FAILED, e);
    }
  });

  app.get("/congestion", async (_req, res) => {
    const ctx = reqStore.getStore();
    try {
      const data = await congestionData(ctx?.signal ?? null);
      if (ctx?.aborted) return void res.status(499).end();
      fresh(res, "/congestion");
      res.json(data);
    } catch (e) {
      sendUpstreamError(res, CONGESTION_FAILED, e);
    }
  });

  app.get("/busan-arrival-brief", async (_req, res) => {
    const ctx = reqStore.getStore();
    const briefDateYmd = kstDate();
    try {
      const brief = await arrivalBrief(
        (sig) => waveData(sig),
        (sig) => tideData(briefDateYmd, sig),
        (sig) => congestionData(sig),
        ctx?.signal ?? null,
      );
      if (ctx?.aborted) return void res.status(499).end();
      if (ctx) {
        ctx.relativeDateYmd = briefDateYmd;
        ctx.relativeMaxSecs = FRESH_SECS["/busan-arrival-brief"];
      }
      const ttl = Math.min(FRESH_SECS["/busan-arrival-brief"], secondsUntilEndOfKstDay(briefDateYmd));
      fresh(res, "/busan-arrival-brief", ttl);
      res.json(brief);
    } catch (e) {
      sendUpstreamError(res, BRIEF_FAILED, e);
    }
  });

  // 최종 오류 핸들러 — NODE_ENV 와 무관하게 스택 트레이스를 외부에 노출하지 않는다.
  app.use((err, _req, res, _next) => {
    console.error("unhandled server error:", safeErrorDetail(err, secrets));
    if (res.headersSent) return;
    res.set("Cache-Control", "no-store");
    res.status(500).json({ error: "서버 내부 오류가 발생했습니다 — 결제는 정산되지 않습니다." });
  });
}
