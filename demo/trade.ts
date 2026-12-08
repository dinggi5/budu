// 웹 체험하기(demo)용 프로젝트 무역 참조 정보 및 정산서·ERP 전표 내보내기 핸들러.

import type { JobTradeMeta } from "@/lib/jobMeta";
import { address, network, PROJECT, state, wallet } from "./model";
import type { Args } from "./operations";

const metaByChain = new Map<number, Map<string, JobTradeMeta>>();
let demoBizRegNo = "601-81-12345";
let demoLei = "5493001KJTIIGC8Y1R12";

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
  return {
    name: state.company,
    domain: state.domain,
    biz_reg_no: demoBizRegNo,
    lei: demoLei,
    wallet: address(),
    other: false,
    url: state.domain ? `https://${state.domain}/.well-known/budu.json` : "",
    json: JSON.stringify({ name: state.company, wallets: [address()] }, null, 2),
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
  const chainId = state.settings.chain_id;
  switch (cmd) {
    case "get_identity":
      return { handled: true, value: demoIdentity() };
    case "set_identity":
      state.company = str("name");
      state.domain = str("domain");
      if (a.bizRegNo !== undefined) demoBizRegNo = String(a.bizRegNo ?? "").trim();
      if (a.lei !== undefined) demoLei = String(a.lei ?? "").trim().toUpperCase();
      return { handled: true, value: demoIdentity() };
    case "check_identity":
      return { handled: true, value: { state: "missing", name: state.company } };
    case "get_job_names":
      return { handled: true, value: Object.fromEntries(network().names) };
    case "rename_job":
      network().names.set(str("job"), str("name"));
      return { handled: true, value: Object.fromEntries(network().names) };
    case "get_job_meta":
      return { handled: true, value: Object.fromEntries(metaMap(chainId)) };
    case "set_job_meta": {
      const key = str("job").trim();
      const next: JobTradeMeta = {
        vessel: str("vessel").trim(),
        voyage: str("voyage").trim(),
        bl_no: str("blNo").trim(),
        project_code: str("projectCode").trim(),
      };
      const m = metaMap(chainId);
      if (!next.vessel && !next.voyage && !next.bl_no && !next.project_code) m.delete(key);
      else m.set(key, next);
      return { handled: true, value: Object.fromEntries(m) };
    }
    case "export_trade_report": {
      const req = (a.req ?? {}) as Record<string, unknown>;
      const job = req.job ? String(req.job) : null;
      const format = String(req.format ?? "budu-csv");
      const rows = wallet().history.filter((r) => r.status === "settled" && (!job || r.job === job));
      if (rows.length === 0) throw new Error("내보낼 정산 완료 결제 내역이 없습니다.");
      const total = rows.reduce((s, r) => s + Number(r.amount || 0), 0);
      const totalUsdc = total.toFixed(2);
      const ext = format.endsWith("json") ? "json" : format.endsWith("html") ? "html" : "csv";
      const filename = `budu-${format}-${job || "all"}.${ext}`;
      const body =
        ext === "json"
          ? JSON.stringify({ schema: "budu.cargowise.ap-charges.v1", count: rows.length, total_usdc: totalUsdc, rows }, null, 2)
          : ext === "html"
            ? `<!doctype html><meta charset="utf-8"><title>Budu Statement</title><h1>Budu Trade Expense Statement</h1><p>Rows: ${rows.length} · Total: ${totalUsdc} USDC</p>`
            : `\uFEFF"Project","Resource","USDC"\r\n${rows.map((r) => `"${r.job ?? ""}","${r.resource ?? ""}","${r.amount}"`).join("\r\n")}\r\n`;
      triggerDownload(filename, body, ext === "json" ? "application/json" : ext === "html" ? "text/html;charset=utf-8" : "text/csv;charset=utf-8");
      return {
        handled: true,
        value: {
          path: filename,
          format,
          rows: rows.length,
          groups: 1,
          total_usdc: totalUsdc,
          total_fiat: null,
          fx_currency: null,
        },
      };
    }
    case "get_fiat":
      return { handled: true, value: { currency: "OFF", status: "testnet", usdc: null, sol: null } };
    case "get_display_currency":
      return { handled: true, value: "OFF" };
    default:
      return { handled: false };
  }
}
