// 웹 체험하기(demo)용 정산서·ERP 전표 포맷 직렬화 및 정수 십진 환산 헬퍼.
// 네이티브 Rust(`receipt/csv.rs`, `receipt/erp.rs`, `receipt/statement_html.rs`)와 동일한 규칙을 유지한다.

import type { JobTradeMeta } from "@/lib/jobMeta";
import { unitsToDecimal } from "@/lib/vault";

export type DemoFx = {
  currency: "KRW" | "USD";
  rateScaled: bigint;
  rateText: string;
  source: "coingecko" | "demo-reference" | "manual";
};

export type DemoRow = {
  groupKey: string;
  ts: number;
  projectLabel: string;
  vessel: string;
  voyage: string;
  blNo: string;
  projectCode: string;
  vendorName: string;
  to: string;
  resource: string;
  amountUsdc: string;
  units: bigint;
  fiatMinor: bigint | null;
  settleTx: string;
  agent: string;
};

export type DemoCompany = {
  name: string;
  domain: string;
  bizRegNo: string;
  lei: string;
  wallet: string;
};

/** Rust `receipt::csv::cell` 과 동일: 제어 문자 제거 → 선행 공백 제외 수식 시작 문자 무력화 → 내부 따옴표 이중화. */
export function csvCell(raw: string): string {
  const clean = raw.replace(/[\u0000-\u001f\u007f]/g, "");
  const safe = /^[=+\-@]/.test(clean.trimStart()) ? `'${clean}` : clean;
  return `"${safe.replace(/"/g, '""')}"`;
}

const csvLine = (cols: string[]) => cols.map(csvCell).join(",");

function htmlEsc(raw: string): string {
  return raw
    .replace(/[\u0000-\u001f\u007f]/g, "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function utcIsoParts(ts: number): { text: string; date: string; ymd: string } {
  const iso = new Date(ts * 1000).toISOString();
  const date = iso.slice(0, 10);
  return { text: `${date} ${iso.slice(11, 19)}`, date, ymd: date.replace(/-/g, "") };
}

export function parseDemoFx(curRaw: unknown, rateRaw: unknown, srcRaw: unknown): DemoFx | null {
  const c = String(curRaw ?? "").trim().toUpperCase();
  if (!c || c === "OFF" || c === "USDC") return null;
  if (c !== "KRW" && c !== "USD") throw new Error("지원하지 않는 환산 통화입니다(KRW · USD).");
  const s = String(rateRaw ?? "").trim();
  if (!/^\d+(?:\.\d{1,6})?$/.test(s)) throw new Error("환율 숫자 형식이 올바르지 않습니다.");
  const [whole, frac = ""] = s.split(".");
  const rateScaled = BigInt(whole) * 1_000_000n + BigInt(frac.padEnd(6, "0"));
  if (rateScaled <= 0n || rateScaled > 10_000_000n * 1_000_000n) throw new Error("환율은 0보다 큰 유효한 숫자여야 합니다.");
  const trimmedFrac = frac.replace(/0+$/, "");
  const rateText = trimmedFrac ? `${BigInt(whole)}.${trimmedFrac}` : String(BigInt(whole));
  const rawSrc = String(srcRaw ?? "").trim();
  const source = rawSrc === "coingecko" ? "coingecko" : rawSrc === "demo-reference" ? "demo-reference" : "manual";
  return { currency: c, rateScaled, rateText, source };
}

export function toMinorUnits(usdcUnits: bigint, fx: DemoFx): bigint {
  const prod = usdcUnits * fx.rateScaled;
  return fx.currency === "KRW"
    ? (prod + 500_000_000_000n) / 1_000_000_000_000n
    : (prod + 5_000_000_000n) / 10_000_000_000n;
}

export function fmtMinor(minor: bigint, currency: "KRW" | "USD"): string {
  if (currency === "KRW") return minor.toString();
  return `${minor / 100n}.${(minor % 100n).toString().padStart(2, "0")}`;
}

export function pickGroupKey(groupBy: string, projectLabel: string, meta: JobTradeMeta): string {
  if (groupBy === "bl_no") return meta.bl_no || "미지정";
  if (groupBy === "vessel") return meta.vessel || "미지정";
  if (groupBy === "voyage") return !meta.voyage ? "미지정" : meta.vessel ? `${meta.vessel} / ${meta.voyage}` : meta.voyage;
  if (groupBy === "project_code") return meta.project_code || "미지정";
  return projectLabel || "미분류";
}

function buildMemo(r: DemoRow): string {
  return [r.vessel, r.voyage ? `V.${r.voyage}` : "", r.blNo ? `BL:${r.blNo}` : "", r.resource || r.projectLabel]
    .filter(Boolean)
    .join(" / ");
}

function groupDateNums(rows: DemoRow[], dateOf: (ts: number) => string): Map<string, number> {
  const map = new Map<string, number>();
  let seq = 0;
  for (const r of rows) {
    const k = `${r.groupKey}\0${dateOf(r.ts)}`;
    if (!map.has(k)) map.set(k, ++seq);
  }
  return map;
}

function splitAccount(spec: string, defCode: string, defName: string): [string, string] {
  const s = spec.trim();
  if (!s) return [defCode, defName];
  const sp = s.indexOf(" ");
  if (sp > 0 && /^\d+$/.test(s.slice(0, sp))) return [s.slice(0, sp), s.slice(sp + 1).trim()];
  return [defCode, s];
}

export function renderDemoReport(params: {
  format: string;
  rows: DemoRow[];
  fx: DemoFx | null;
  groupBy: string;
  debitAcc: string;
  creditAcc: string;
  networkLabel: string;
  company: DemoCompany;
  lang?: "ko" | "en";
}): { body: string; ext: "csv" | "html" | "json"; mime: string } {
  const { format, rows, fx, groupBy, debitAcc, creditAcc, networkLabel, company, lang = "ko" } = params;
  const totalUnits = rows.reduce((s, r) => s + r.units, 0n);
  const totalMinor = fx ? rows.reduce((s, r) => s + (r.fiatMinor ?? 0n), 0n) : null;
  const totalUsdc = unitsToDecimal(totalUnits, 6);
  const totalFiat = fx && totalMinor !== null ? fmtMinor(totalMinor, fx.currency) : null;

  if (format === "douzone-csv") {
    const [drCode, drName] = splitAccount(debitAcc, "83100", "지급수수료");
    const [crCode, crName] = splitAccount(creditAcc, "10300", "보통예금(USDC)");
    const nums = groupDateNums(rows, (ts) => utcIsoParts(ts).ymd);
    const lines = [
      csvLine([
        "전표일자", "전표번호", "차대구분", "계정과목코드", "계정과목명", "거래처명",
        "거래처주소", "금액", "통화", "USDC금액", "적요", "프로젝트코드", "선박명", "항차",
        "B/L번호", "회사도메인", "사업자등록번호", "증빙링크",
      ]),
    ];
    for (const r of rows) {
      const ymd = utcIsoParts(r.ts).ymd;
      const slip = String(nums.get(`${r.groupKey}\0${ymd}`) ?? 1).padStart(4, "0");
      const amt = fx && r.fiatMinor !== null ? fmtMinor(r.fiatMinor, fx.currency) : r.amountUsdc;
      const cur = fx ? fx.currency : "USDC";
      const memo = buildMemo(r);
      for (const [dc, code, name] of [["3", drCode, drName], ["4", crCode, crName]] as const) {
        lines.push(
          csvLine([
            ymd, slip, dc, code, name, r.vendorName, r.to, amt, cur, r.amountUsdc,
            memo, r.projectCode, r.vessel, r.voyage, r.blNo, company.domain, company.bizRegNo, "",
          ]),
        );
      }
    }
    return { body: `\uFEFF${lines.join("\r\n")}\r\n`, ext: "csv", mime: "text/csv;charset=utf-8" };
  }

  if (format === "quickbooks-csv") {
    const drAcc = debitAcc.trim() || "Maritime Data & API Fees";
    const crAcc = creditAcc.trim() || "Solana USDC Operating Wallet";
    const nums = groupDateNums(rows, (ts) => utcIsoParts(ts).date);
    const lines = [
      csvLine(["JournalNo", "JournalDate", "Currency", "AccountName", "Debits", "Credits", "Description", "Name", "Class", "Location", "Memo"]),
    ];
    for (const r of rows) {
      const jdate = utcIsoParts(r.ts).date;
      const jno = `BUDU-${String(nums.get(`${r.groupKey}\0${jdate}`) ?? 1).padStart(4, "0")}`;
      const amt = fx && r.fiatMinor !== null ? fmtMinor(r.fiatMinor, fx.currency) : r.amountUsdc;
      const cur = fx ? fx.currency : "USDC";
      const cls = r.vessel && r.voyage ? `${r.vessel} / ${r.voyage}` : r.vessel || r.voyage || r.projectLabel;
      const desc = buildMemo(r);
      const memo = [r.blNo ? `B/L ${r.blNo}` : "", `USDC ${r.amountUsdc}`].filter(Boolean).join(" | ");
      lines.push(csvLine([jno, jdate, cur, drAcc, amt, "", desc, r.vendorName, cls, r.projectCode, memo]));
      lines.push(csvLine([jno, jdate, cur, crAcc, "", amt, desc, r.vendorName, cls, r.projectCode, memo]));
    }
    return { body: `\uFEFF${lines.join("\r\n")}\r\n`, ext: "csv", mime: "text/csv;charset=utf-8" };
  }

  const cwCharges = rows.map((r) => ({
    group_key: r.groupKey,
    job_number: r.projectCode || r.projectLabel,
    project: r.projectLabel,
    vessel_name: r.vessel,
    voyage_number: r.voyage,
    bill_of_lading: r.blNo,
    creditor_name: r.vendorName,
    creditor_address: r.to,
    charge_code: "DATA-X402",
    invoice_date: utcIsoParts(r.ts).date,
    currency: "USDC",
    os_amount: r.amountUsdc,
    local_currency: fx ? fx.currency : "USDC",
    local_amount: fx && r.fiatMinor !== null ? fmtMinor(r.fiatMinor, fx.currency) : r.amountUsdc,
    exchange_rate: fx ? fx.rateText : "1",
    invoice_reference: r.settleTx,
    resource: r.resource,
    verify_url: "",
    explorer_url: "",
    source_hash: "",
  }));

  if (format === "cargowise-csv") {
    const lines = [
      csvLine([
        "GroupKey", "JobNumber", "Project", "VesselName", "VoyageNumber", "BillOfLading",
        "CreditorName", "CreditorAddress", "ChargeCode", "InvoiceDate",
        "Currency", "OSAmount", "LocalCurrency", "LocalAmount", "ExchangeRate",
        "InvoiceReference", "Resource", "VerifyUrl", "ExplorerUrl", "SourceHash",
      ]),
      ...cwCharges.map((c) =>
        csvLine([
          c.group_key, c.job_number, c.project, c.vessel_name, c.voyage_number, c.bill_of_lading,
          c.creditor_name, c.creditor_address, c.charge_code, c.invoice_date,
          c.currency, c.os_amount, c.local_currency, c.local_amount, c.exchange_rate,
          c.invoice_reference, c.resource, c.verify_url, c.explorer_url, c.source_hash,
        ]),
      ),
    ];
    return { body: `\uFEFF${lines.join("\r\n")}\r\n`, ext: "csv", mime: "text/csv;charset=utf-8" };
  }

  if (format === "cargowise-json") {
    const doc = {
      schema: "budu.cargowise.ap-charges.v1",
      generated_at_utc: utcIsoParts(Math.floor(Date.now() / 1000)).text,
      network: networkLabel,
      group_by: groupBy,
      company: { name: company.name, domain: company.domain, biz_reg_no: company.bizRegNo, lei: company.lei, wallet: company.wallet },
      fx: fx ? { currency: fx.currency, rate: fx.rateText, source: fx.source } : null,
      totals: { count: cwCharges.length, usdc: totalUsdc, local_amount: totalFiat },
      charges: cwCharges,
    };
    return { body: `${JSON.stringify(doc, null, 2)}\n`, ext: "json", mime: "application/json" };
  }

  if (format === "statement-html") {
    const groups = new Map<string, { count: number; units: bigint; minor: bigint }>();
    for (const r of rows) {
      const g = groups.get(r.groupKey) ?? { count: 0, units: 0n, minor: 0n };
      g.count += 1;
      g.units += r.units;
      g.minor += r.fiatMinor ?? 0n;
      groups.set(r.groupKey, g);
    }
    const groupRows = [...groups.entries()]
      .map(
        ([k, g]) =>
          `<tr><td>${htmlEsc(k)}</td><td>${g.count}</td><td>${htmlEsc(unitsToDecimal(g.units, 6))} USDC</td><td>${fx ? `${htmlEsc(fmtMinor(g.minor, fx.currency))} ${fx.currency}` : "-"}</td></tr>`,
      )
      .join("\n");
    const itemRows = rows
      .map(
        (r) =>
          `<tr><td>${htmlEsc(utcIsoParts(r.ts).text)}</td><td>${htmlEsc(r.groupKey)}</td><td>${htmlEsc(r.projectLabel)}</td><td>${htmlEsc(r.vendorName)}</td><td>${htmlEsc(r.amountUsdc)} USDC${fx && r.fiatMinor !== null ? ` (${htmlEsc(fmtMinor(r.fiatMinor, fx.currency))} ${fx.currency})` : ""}</td></tr>`,
      )
      .join("\n");
    const fxLine = fx ? `1 USDC = ${htmlEsc(fx.rateText)} ${fx.currency}` : "USDC only";
    const title = lang === "en" ? "Trade Expense Statement (Budu)" : "무역 경비 정산서 (Budu)";
    const html = `<!doctype html><html lang="${lang}"><head><meta charset="utf-8"><title>${title}</title></head><body><h1>${title}</h1><p>${htmlEsc(company.name || "-")} · ${htmlEsc(groupBy)} · ${fxLine} · ${htmlEsc(totalUsdc)} USDC${totalFiat && fx ? ` (${htmlEsc(totalFiat)} ${fx.currency})` : ""}</p><table>${groupRows}</table><table>${itemRows}</table></body></html>`;
    return { body: html, ext: "html", mime: "text/html;charset=utf-8" };
  }

  const lines = [
    csvLine([
      "묶음 기준", "시각(UTC)", "회사명", "회사 도메인", "사업자등록번호", "LEI", "프로젝트", "프로젝트 코드",
      "선박명", "항차", "B/L 번호", "거래처", "판매자 주소", "결제 대상", "금액(USDC)", "환산 통화", "환산 금액",
      "적용 환율", "정산 TX", "탐색기 링크", "부두 검증 링크", "원천 API 해시", "AI", "네트워크",
    ]),
    ...rows.map((r) =>
      csvLine([
        r.groupKey, utcIsoParts(r.ts).text, company.name, company.domain, company.bizRegNo, company.lei, r.projectLabel,
        r.projectCode, r.vessel, r.voyage, r.blNo, r.vendorName, r.to, r.resource, r.amountUsdc,
        fx ? fx.currency : "", fx && r.fiatMinor !== null ? fmtMinor(r.fiatMinor, fx.currency) : "", fx ? fx.rateText : "",
        r.settleTx, "", "", "", r.agent, networkLabel,
      ]),
    ),
    csvLine([
      "합계", "", company.name, company.domain, company.bizRegNo, company.lei, "", "", "", "", "",
      `${rows.length}건`, "", "", totalUsdc, fx ? fx.currency : "", totalFiat ?? "",
    ]),
  ];
  return { body: `\uFEFF${lines.join("\r\n")}\r\n`, ext: "csv", mime: "text/csv;charset=utf-8" };
}
