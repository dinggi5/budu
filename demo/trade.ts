// 웹 체험하기(demo)용 프로젝트 무역 참조 정보 및 정산서·ERP 전표 내보내기 핸들러.

import type { JobTradeMeta } from "@/lib/jobMeta";
import { decimalToUnits, unitsToDecimal } from "@/lib/vault";
import { address, network, OWNER, PROJECT, state, wallet } from "./model";
import type { Args } from "./operations";
import { fmtMinor, parseDemoFx, pickGroupKey, renderDemoReport, toMinorUnits, type DemoRow } from "./tradeFormats";

const metaByChain = new Map<number, Map<string, JobTradeMeta>>();
const DEMO_CURRENCY_KEY = "budu.demo.displayCurrency";

function loadDemoCurrency(): "OFF" | "KRW" | "USD" {
  try {
    const saved = sessionStorage.getItem(DEMO_CURRENCY_KEY);
    if (saved === "KRW" || saved === "USD" || saved === "OFF") return saved;
  } catch {
    /* ignore */
  }
  return "OFF";
}

function saveDemoCurrency(next: "OFF" | "KRW" | "USD") {
  demoDisplayCurrency = next;
  try {
    sessionStorage.setItem(DEMO_CURRENCY_KEY, next);
  } catch {
    /* ignore */
  }
}

let demoOrgWallet = OWNER;
let demoBizRegNo = "601-81-12345";
let demoLei = "5493001KJTIIGC8Y1R12";
let demoDisplayCurrency: "OFF" | "KRW" | "USD" = loadDemoCurrency();

function metaMap(chainId: number): Map<string, JobTradeMeta> {
  let m = metaByChain.get(chainId);
  if (!m) {
    m = new Map();
    if (chainId === 103) {
      m.set(PROJECT, { vessel: "HMM 가온호", voyage: "014E", bl_no: "HDMU20261208001", project_code: "PUS-2026-041" });
    }
    metaByChain.set(chainId, m);
  }
  return m;
}

function demoIdentity() {
  const active = address();
  const orgWallet = state.domain ? demoOrgWallet || active : active;
  const other = Boolean(state.domain && orgWallet !== active);
  return {
    name: state.company,
    domain: state.domain,
    biz_reg_no: demoBizRegNo,
    lei: demoLei,
    wallet: orgWallet,
    other,
    url: state.domain ? `https://${state.domain}/.well-known/budu.json` : "",
    json: state.company && orgWallet ? JSON.stringify({ v: 1, name: state.company, wallets: [orgWallet] }, null, 2) : "",
  };
}

function triggerDownload(filename: string, content: string, mime: string) {
  const url = URL.createObjectURL(new Blob([content], { type: mime }));
  const el = document.createElement("a");
  el.href = url;
  el.download = filename;
  el.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function dispatchTradeCommand(cmd: string, a: Args): { handled: true; value: unknown } | { handled: false } {
  const str = (k: string) => String(a[k] ?? "");
  const activeChainId = state.settings.chain_id;
  switch (cmd) {
    case "get_identity":
      return { handled: true, value: demoIdentity() };
    case "set_identity": {
      const nextDomain = str("domain").trim();
      const nextName = str("name").trim();
      if (!nextDomain && !nextName) {
        state.domain = "";
        state.company = "";
        demoOrgWallet = "";
        demoBizRegNo = "";
        demoLei = "";
      } else {
        if (!demoOrgWallet) demoOrgWallet = address();
        state.company = nextName;
        state.domain = nextDomain;
        if (typeof a.bizRegNo === "string") demoBizRegNo = a.bizRegNo.trim();
        if (typeof a.lei === "string") demoLei = a.lei.trim().toUpperCase();
      }
      return { handled: true, value: demoIdentity() };
    }
    case "check_identity":
      return { handled: true, value: { state: "missing", name: state.company } };
    case "get_job_names":
      return { handled: true, value: Object.fromEntries(network().names) };
    case "rename_job":
      network().names.set(str("job"), str("name"));
      return { handled: true, value: Object.fromEntries(network().names) };
    case "get_job_meta": {
      const cid = a.chainId !== undefined && a.chainId !== null ? Number(a.chainId) : activeChainId;
      return { handled: true, value: Object.fromEntries(metaMap(cid)) };
    }
    case "set_job_meta": {
      const cid = a.chainId !== undefined && a.chainId !== null ? Number(a.chainId) : activeChainId;
      const key = str("job").trim();
      const next: JobTradeMeta = {
        vessel: str("vessel").trim(),
        voyage: str("voyage").trim(),
        bl_no: str("blNo").trim(),
        project_code: str("projectCode").trim(),
      };
      const m = metaMap(cid);
      if (!next.vessel && !next.voyage && !next.bl_no && !next.project_code) m.delete(key);
      else m.set(key, next);
      return { handled: true, value: Object.fromEntries(m) };
    }
    case "export_trade_report": {
      const req = (a.req ?? {}) as Record<string, unknown>;
      const job = req.job ? String(req.job) : null;
      const format = String(req.format ?? "budu-csv").trim();
      const groupBy = String(req.group_by ?? "project").trim();
      const fxSource = String(req.fx_source ?? "").trim() === "coingecko" ? "demo-reference" : req.fx_source;
      const fx = parseDemoFx(req.fx_currency, req.fx_rate, fxSource);
      const metas = metaMap(activeChainId);
      const names = network().names;
      const raw = wallet().history.filter((r) => r.status === "settled" && (!job || r.job === job));
      const rows: DemoRow[] = [];
      for (const r of [...raw].reverse()) {
        const units = decimalToUnits(r.amount, 6) ?? 0n;
        if (units <= 0n) continue;
        const meta = metas.get(r.job ?? "") ?? { vessel: "", voyage: "", bl_no: "", project_code: "" };
        const projectLabel = names.get(r.job ?? "") ?? (r.job ?? "");
        let host = "";
        try {
          host = r.resource ? new URL(r.resource).host : "";
        } catch {
          host = "";
        }
        rows.push({
          groupKey: pickGroupKey(groupBy, projectLabel, meta),
          ts: r.ts,
          projectLabel,
          vessel: meta.vessel,
          voyage: meta.voyage,
          blNo: meta.bl_no,
          projectCode: meta.project_code,
          vendorName: host || r.to,
          to: r.to,
          resource: r.resource ?? "",
          amountUsdc: unitsToDecimal(units, 6),
          units,
          fiatMinor: fx ? toMinorUnits(units, fx) : null,
          settleTx: r.settle_tx ?? "",
          agent: r.agent ?? "",
        });
      }
      if (rows.length === 0) throw new Error("내보낼 정산 완료 결제 내역이 없습니다.");
      rows.sort((x, y) => x.groupKey.localeCompare(y.groupKey) || x.ts - y.ts);
      const activeWallet = address();
      const ownedCompany = Boolean(demoOrgWallet && demoOrgWallet === activeWallet);
      const rendered = renderDemoReport({
        format,
        rows,
        fx,
        groupBy,
        debitAcc: String(req.debit_account ?? ""),
        creditAcc: String(req.credit_account ?? ""),
        networkLabel: activeChainId === 101 ? "solana-mainnet" : "solana-devnet",
        company: {
          name: ownedCompany ? state.company : "",
          domain: ownedCompany ? state.domain : "",
          bizRegNo: ownedCompany ? demoBizRegNo : "",
          lei: ownedCompany ? demoLei : "",
          wallet: activeWallet,
        },
        lang: (new URLSearchParams(location.search).get("lang") ?? localStorage.getItem("budu.lang") ?? "ko") === "en" ? "en" : "ko",
      });
      const filename = `budu-${format}-${job || "all"}.${rendered.ext}`;
      triggerDownload(filename, rendered.body, rendered.mime);
      const totalUnits = rows.reduce((s, r) => s + r.units, 0n);
      const totalMinor = fx ? rows.reduce((s, r) => s + (r.fiatMinor ?? 0n), 0n) : null;
      return {
        handled: true,
        value: {
          path: filename,
          format,
          rows: rows.length,
          groups: new Set(rows.map((r) => r.groupKey)).size,
          total_usdc: unitsToDecimal(totalUnits, 6),
          total_fiat: fx && totalMinor !== null ? fmtMinor(totalMinor, fx.currency) : null,
          fx_currency: fx ? fx.currency : null,
        },
      };
    }
    case "get_fiat": {
      if (demoDisplayCurrency === "OFF") {
        return { handled: true, value: { currency: "OFF", status: "off", usdc: null, sol: null, age_secs: null, retry: false } };
      }
      if (activeChainId !== 101) {
        return { handled: true, value: { currency: demoDisplayCurrency, status: "testnet", usdc: null, sol: null, age_secs: null, retry: false } };
      }
      return {
        handled: true,
        value: {
          currency: demoDisplayCurrency,
          status: "ok",
          usdc: demoDisplayCurrency === "KRW" ? 1400 : 1,
          sol: demoDisplayCurrency === "KRW" ? 210000 : 150,
          age_secs: 0,
          retry: false,
        },
      };
    }
    case "get_display_currency":
      return { handled: true, value: demoDisplayCurrency };
    case "set_display_currency": {
      const next = str("currency");
      if (next !== "OFF" && next !== "KRW" && next !== "USD") {
        throw new Error("알 수 없는 통화입니다");
      }
      saveDemoCurrency(next);
      return { handled: true, value: undefined };
    }
    default:
      return { handled: false };
  }
}
