// 부두 게이트웨이 공개 디렉터리(`/directory`) 및 관리자 전용 정산 API(`/settlements`) 라우트.

import express from "express";
import { FRESH_SECS, PRICES, safeErrorDetail } from "./config.mjs";
import { createRevenueLedger } from "./ledger.mjs";
import { normalizeDomain, parseSignerKeyBytes, parseUsdcUnits, verifyBearerToken } from "./money.mjs";
import { PAY_ON_SUCCESS_POLICY } from "./pay-on-success.mjs";
import { broadcastAndConfirmPayout, buildSignedUsdcPayout, createPayoutRunner } from "./payout.mjs";
import { createSupplierRegistry, FEE_POLICY_SUMMARY } from "./suppliers.mjs";

const ADMIN_BODY_LIMIT = "16kb";

/** 공급사 레지스트리·영속 원장·정산 실행기를 한 번에 초기화한다(외부 공급사 시 영속 원장 필수). */
export function initGatewayAccounting({ options = {}, env = process.env, net, payTo }) {
  const rpcUrl = (options.solanaRpcUrl ?? env.SOLANA_RPC_URL ?? "").trim();
  const ledgerFile = (options.ledgerFile ?? env.LEDGER_FILE ?? "").trim();
  const allowMemoryLedger = options.allowMemoryLedger ?? env.ALLOW_MEMORY_LEDGER === "1";
  const registry = createSupplierRegistry({
    payTo,
    suppliers: options.suppliers ?? null,
    suppliersFile: (options.suppliersFile ?? env.SUPPLIERS_FILE ?? "").trim(),
  });
  if (registry.hasExternalSuppliers() && !ledgerFile) {
    if (net.key === "mainnet") {
      throw new Error(
        "메인넷에 외부 공급사가 등록된 경우 영속 원장(LEDGER_FILE)이 필수이며 ALLOW_MEMORY_LEDGER 는 사용할 수 없습니다.",
      );
    }
    if (!allowMemoryLedger) {
      throw new Error(
        "외부 공급사가 등록된 경우 영속 원장(LEDGER_FILE)이 필수입니다(데브넷·테스트 메모리 모드는 ALLOW_MEMORY_LEDGER=1 명시).",
      );
    }
  }
  const ledger = createRevenueLedger({
    filePath: ledgerFile,
    registry,
    networkId: net.id,
    gatewayPayTo: payTo,
    ...(options.nowFn ? { nowFn: options.nowFn } : {}),
    ...(options.writeAtomicFn ? { writeAtomicFn: options.writeAtomicFn } : {}),
    ...(options.maxLedgerBytes ? { maxLedgerBytes: options.maxLedgerBytes } : {}),
  });
  let prepareTransferFn = options.preparePayout ?? null;
  let broadcastTransferFn = options.broadcastPayout ?? null;
  const signerFile = (options.gatewaySignerFile ?? env.GATEWAY_SIGNER_FILE ?? "").trim();
  if (!prepareTransferFn && !options.payoutTransfer && signerFile) {
    const signerSecretBytes = parseSignerKeyBytes(signerFile);
    prepareTransferFn = ({ recipientAddress, amountUnits, networkKey }) =>
      buildSignedUsdcPayout({
        networkKey,
        rpcUrl,
        signerSecretBytes,
        expectedGatewayAddress: payTo,
        recipientAddress,
        amountUnits,
      });
    broadcastTransferFn = ({ networkKey, tx, signedWireBase64, lastValidBlockHeight, signSlot }) =>
      broadcastAndConfirmPayout({ networkKey, rpcUrl, tx, signedWireBase64, lastValidBlockHeight, signSlot });
  }
  const runPayout = createPayoutRunner({
    ledger,
    net,
    gatewayPayTo: payTo,
    rpcUrl,
    prepareTransferFn,
    broadcastTransferFn,
    transferFn: options.payoutTransfer ?? null,
    verifyManualTxFn: options.verifyManualTx ?? null,
  });
  return { registry, ledger, runPayout };
}

function parseStrictOptBool(raw, fieldName) {
  if (raw === undefined) return undefined;
  if (typeof raw !== "boolean") {
    throw new Error(`${fieldName} 는 JSON boolean(true/false) 이어야 합니다.`);
  }
  return raw;
}

function parseStrictOptStr(raw, fieldName) {
  if (raw === undefined || raw === null) return "";
  if (typeof raw !== "string") {
    throw new Error(`${fieldName} 는 문자열이어야 합니다.`);
  }
  return raw.trim();
}

/** 부두 앱 데이터 디렉터리(`v: 1`) 스키마와 호환되는 공개 카탈로그 문서를 생성한다. */
export function buildGatewayDirectory({
  net,
  payTo,
  publicUrl,
  orgDomain = "",
  domainVerified = false,
  registry,
  kmaKey,
  dataGoKrKey,
  routeDeadlineMs,
  prices = PRICES,
  chargePublicRaw = false,
}) {
  const payToByNet = net.key === "mainnet" ? { mainnet: payTo } : { devnet: payTo };
  const cleanDomain = orgDomain ? normalizeDomain(orgDomain) ?? "" : "";
  const verified = Boolean(cleanDomain && domainVerified === true);
  const priceUsdc = (p) => String(prices[p] ?? "$0").replace(/^\$/, "").trim() || "0";
  const isZero = (s) => /^0+(?:\.0+)?$/.test(s);
  const rawBilling = (p) => (isZero(priceUsdc(p)) ? "public_raw_free" : "public_raw_paid");
  const endpoints = [
    {
      path: "/wave",
      title: "부산 인근 파고·풍속 관측",
      title_en: "Busan wave & wind observations",
      price_usdc: priceUsdc("/wave"),
      billing_mode: rawBilling("/wave"),
      fresh_secs: FRESH_SECS["/wave"],
      source_label: kmaKey ? "기상청 API허브 (실데이터)" : "기상청 해양관측 (샘플)",
    },
    {
      path: "/tide",
      title: "부산항 만조·간조 예보",
      title_en: "Busan Port tide forecast",
      price_usdc: priceUsdc("/tide"),
      billing_mode: rawBilling("/tide"),
      fresh_secs: FRESH_SECS["/tide"],
      source_label: dataGoKrKey ? "국립해양조사원 (실데이터)" : "국립해양조사원 조석예보 (샘플)",
    },
    {
      path: "/congestion",
      title: "부산항 정박지·터미널 혼잡 현황",
      title_en: "Busan Port anchorage & terminal congestion",
      price_usdc: priceUsdc("/congestion"),
      billing_mode: rawBilling("/congestion"),
      fresh_secs: FRESH_SECS["/congestion"],
      source_label: dataGoKrKey ? "해양수산부 Port-MIS (실데이터)" : "해양수산부 선박운항정보 (샘플)",
    },
    {
      path: "/busan-arrival-brief",
      title: "부산항 입항 판단 가공 브리핑",
      title_en: "Busan Port arrival decision briefing",
      price_usdc: priceUsdc("/busan-arrival-brief"),
      billing_mode: "processed_brief",
      fresh_secs: FRESH_SECS["/busan-arrival-brief"],
      source_label: "부두 가공 브리핑 (파고·조석·혼잡·체선 리스크)",
    },
  ];

  return {
    v: 1,
    gateway: "budu-port",
    network: net.id,
    mode: net.key,
    charge_public_raw: Boolean(chargePublicRaw),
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
        org_domain: cleanDomain,
        domain_verified: verified,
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
    prices,
  };
}

/** `/directory` 공개 라우트와 `ADMIN_API_TOKEN` 으로 보호되는 `/settlements` 라우트를 등록한다. */
export function registerSettlementRoutes(
  app,
  {
    net,
    payTo,
    publicUrl,
    orgDomain = "",
    domainVerified = false,
    registry,
    ledger,
    runPayout,
    adminApiToken,
    kmaKey,
    dataGoKrKey,
    routeDeadlineMs,
    prices = PRICES,
    chargePublicRaw = false,
    secrets,
  },
) {
  app.get("/directory", (_req, res) => {
    res.set("Cache-Control", "no-store");
    res.json(
      buildGatewayDirectory({
        net, payTo, publicUrl, orgDomain, domainVerified, registry, kmaKey, dataGoKrKey, routeDeadlineMs, prices, chargePublicRaw,
      }),
    );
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

  app.post("/settlements/flush", requireAdmin, async (_req, res) => {
    try {
      await ledger.retryFlush();
      res.json({ ok: true, healthy: ledger.isHealthy() });
    } catch (e) {
      res.status(500).json({ ok: false, error: safeErrorDetail(e, secrets) });
    }
  });

  app.post("/settlements/payout", requireAdmin, express.json({ limit: ADMIN_BODY_LIMIT }), async (req, res) => {
    try {
      if (!req.body || typeof req.body !== "object" || Array.isArray(req.body)) {
        throw new Error("정산 요청 본문은 JSON 객체여야 합니다.");
      }
      const body = req.body;
      const dryRunOpt = parseStrictOptBool(body.dry_run, "dry_run");
      const executeOpt = parseStrictOptBool(body.execute, "execute");
      const forceOpt = parseStrictOptBool(body.force, "force");
      const supplierId = parseStrictOptStr(body.supplier_id, "supplier_id");
      const batchId = parseStrictOptStr(body.batch_id, "batch_id");
      const manualTx = parseStrictOptStr(body.manual_tx, "manual_tx");

      if (executeOpt === true && manualTx) {
        throw new Error("execute=true 와 manual_tx 는 동시에 지정할 수 없습니다.");
      }
      if (dryRunOpt === true && (executeOpt === true || manualTx)) {
        throw new Error("dry_run=true 는 execute=true 또는 manual_tx 와 동시에 지정할 수 없습니다.");
      }
      if (dryRunOpt === false && executeOpt !== true && !manualTx) {
        throw new Error("dry_run=false 요청에는 execute=true 또는 manual_tx 중 하나를 명시해야 합니다.");
      }

      const dryRun = dryRunOpt ?? !(executeOpt === true || Boolean(manualTx));
      const amountUnits =
        body.amount_usdc !== undefined && body.amount_usdc !== null && body.amount_usdc !== ""
          ? parseUsdcUnits(body.amount_usdc)
          : null;

      const result = await runPayout({
        supplierId,
        batchId,
        amountUnits,
        dryRun,
        force: forceOpt === true,
        manualTx,
      });
      res.json(result);
    } catch (e) {
      res.status(400).json({ error: safeErrorDetail(e, secrets) });
    }
  });
}
