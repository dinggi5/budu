// 부두 게이트웨이 공개 디렉터리(`/directory`) 및 관리자 전용 정산 API(`/settlements`) 라우트.

import express from "express";
import { FRESH_SECS, PRICES, safeErrorDetail } from "./config.mjs";
import { parseUsdcUnits, verifyBearerToken } from "./money.mjs";
import { PAY_ON_SUCCESS_POLICY } from "./pay-on-success.mjs";
import { FEE_POLICY_SUMMARY } from "./suppliers.mjs";

const ADMIN_BODY_LIMIT = "16kb";

/** 부두 앱 데이터 디렉터리(`v: 1`) 스키마와 호환되는 공개 카탈로그 문서를 생성한다. */
export function buildGatewayDirectory({ net, payTo, publicUrl, registry, kmaKey, dataGoKrKey, routeDeadlineMs }) {
  const payToByNet = net.key === "mainnet" ? { mainnet: payTo } : { devnet: payTo };
  const endpoints = [
    {
      path: "/wave",
      title: "부산 인근 파고·풍속 관측",
      title_en: "Busan wave & wind observations",
      price_usdc: "0.01",
      billing_mode: "public_raw_free",
      fresh_secs: FRESH_SECS["/wave"],
      source_label: kmaKey ? "기상청 API허브 (실데이터)" : "기상청 해양관측 (샘플)",
    },
    {
      path: "/tide",
      title: "부산항 만조·간조 예보",
      title_en: "Busan Port tide forecast",
      price_usdc: "0.01",
      billing_mode: "public_raw_free",
      fresh_secs: FRESH_SECS["/tide"],
      source_label: dataGoKrKey ? "국립해양조사원 (실데이터)" : "국립해양조사원 조석예보 (샘플)",
    },
    {
      path: "/congestion",
      title: "부산항 정박지·터미널 혼잡 현황",
      title_en: "Busan Port anchorage & terminal congestion",
      price_usdc: "0.05",
      billing_mode: "public_raw_free",
      fresh_secs: FRESH_SECS["/congestion"],
      source_label: dataGoKrKey ? "해양수산부 Port-MIS (실데이터)" : "해양수산부 선박운항정보 (샘플)",
    },
    {
      path: "/busan-arrival-brief",
      title: "부산항 입항 판단 가공 브리핑",
      title_en: "Busan Port arrival decision briefing",
      price_usdc: "0.06",
      billing_mode: "processed_brief",
      fresh_secs: FRESH_SECS["/busan-arrival-brief"],
      source_label: "부두 가공 브리핑 (파고·조석·혼잡 통합)",
    },
  ];

  return {
    v: 1,
    gateway: "budu-port",
    network: net.id,
    mode: net.key,
    fee_policy: FEE_POLICY_SUMMARY,
    providers: [
      {
        id: "budu-port-krpus",
        name: "부두 부산항 데이터 게이트웨이",
        name_en: "Budu Busan Port Gateway",
        operator: "Budu",
        country_code: "KR",
        port_code: "KRPUS",
        port_label: "부산항 · KR",
        port_label_en: "Busan Port · KR",
        base_url: publicUrl || "http://127.0.0.1:4021",
        org_domain: "dinggi5.github.io/budu",
        domain_verified: true,
        pay_on_success: true,
        pay_on_success_policy: PAY_ON_SUCCESS_POLICY,
        upstream_deadline_ms: routeDeadlineMs,
        status: "active",
        pay_to: payToByNet,
        endpoints,
      },
    ],
    suppliers: registry.list().map((s) => ({
      id: s.id,
      name: s.name,
      billing_mode: s.billing_mode,
      gateway_owned: s.gateway_owned,
      domain: s.domain,
      domain_verified: s.domain_verified,
      fee_bps: s.fee_bps,
      routes: [...s.routes],
    })),
    prices: PRICES,
  };
}

/** `/directory` 공개 라우트와 `ADMIN_API_TOKEN` 으로 보호되는 `/settlements` 라우트를 등록한다. */
export function registerSettlementRoutes(
  app,
  { net, payTo, publicUrl, registry, ledger, runPayout, adminApiToken, kmaKey, dataGoKrKey, routeDeadlineMs, secrets },
) {
  app.get("/directory", (_req, res) => {
    res.set("Cache-Control", "no-store");
    res.json(buildGatewayDirectory({ net, payTo, publicUrl, registry, kmaKey, dataGoKrKey, routeDeadlineMs }));
  });

  const requireAdmin = (req, res, next) => {
    res.set("Cache-Control", "no-store");
    if (!adminApiToken) {
      res.status(403).json({ error: "정산 관리 API 가 비활성화되어 있습니다(ADMIN_API_TOKEN 미설정)." });
      return;
    }
    if (!verifyBearerToken(req.headers.authorization, adminApiToken)) {
      res.status(401).json({ error: "정산 관리 API 인증에 실패했습니다." });
      return;
    }
    next();
  };

  app.get("/settlements", requireAdmin, (_req, res) => {
    res.json(ledger.getSettlementReport());
  });

  app.post("/settlements/payout", requireAdmin, express.json({ limit: ADMIN_BODY_LIMIT }), async (req, res) => {
    const body = req.body && typeof req.body === "object" && !Array.isArray(req.body) ? req.body : {};
    try {
      const amountUnits = body.amount_usdc !== undefined && body.amount_usdc !== "" ? parseUsdcUnits(body.amount_usdc) : null;
      const result = await runPayout({
        supplierId: String(body.supplier_id ?? "").trim(),
        batchId: String(body.batch_id ?? "").trim(),
        amountUnits,
        dryRun: body.dry_run !== false && !body.execute && !body.manual_tx,
        force: Boolean(body.force),
        manualTx: String(body.manual_tx ?? "").trim(),
      });
      res.json(result);
    } catch (e) {
      res.status(400).json({ error: safeErrorDetail(e, secrets) });
    }
  });
}
