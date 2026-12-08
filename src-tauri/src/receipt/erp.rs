// 회계·ERP 호환 전표 생성기 — 더존(SmartA·WEHAGO) · QuickBooks Online · CargoWise (CSV/JSON).
//
// 원칙:
//   - 정산 완료(`settled`) 거래만 회계 전표에 반영한다.
//   - 복식부기 포맷(더존 · QuickBooks)은 `(group_key, 전표일자)` 단위로 전표번호를 발급하고 차변·대변 합계를 일치시킨다.
//   - 모든 환산 금액은 거래별 정수 최소 단위(`fiat_minor`)를 재사용하며, 총계도 그 정수를 합산한다.

use std::collections::BTreeMap;

use serde::Serialize;

use super::csv::{convert_to_minor_units, csv_line, format_minor_units, row_fiat_text, utc_date, utc_ymd_compact};
use super::{ExportContext, ExportRow};

fn build_memo(r: &ExportRow) -> String {
    let mut parts = Vec::new();
    if !r.vessel.is_empty() {
        parts.push(r.vessel.clone());
    }
    if !r.voyage.is_empty() {
        parts.push(format!("V.{}", r.voyage));
    }
    if !r.bl_no.is_empty() {
        parts.push(format!("BL:{}", r.bl_no));
    }
    if !r.resource.is_empty() {
        parts.push(r.resource.clone());
    } else if !r.project_label.is_empty() {
        parts.push(r.project_label.clone());
    }
    parts.join(" / ")
}

fn split_account(spec: &str, default_code: &str, default_name: &str) -> (String, String) {
    let s = spec.trim();
    if s.is_empty() {
        return (default_code.into(), default_name.into());
    }
    if let Some((code, name)) = s.split_once(' ') {
        if code.bytes().all(|b| b.is_ascii_digit()) {
            return (code.to_string(), name.trim().to_string());
        }
    }
    (default_code.into(), s.to_string())
}

/// `(group_key, 전표일자)` 단위로 고유 전표번호를 발급한다 — 한 전표번호에 여러 날짜가 섞이지 않게.
fn group_date_numbers(rows: &[ExportRow], date_fn: fn(u64) -> String) -> BTreeMap<(String, String), usize> {
    let mut map = BTreeMap::new();
    let mut seq = 0usize;
    for r in rows {
        let key = (r.group_key.clone(), date_fn(r.ts));
        map.entry(key).or_insert_with(|| {
            seq += 1;
            seq
        });
    }
    map
}

/// 더존 SmartA / WEHAGO 일반전표 호환 CSV (UTF-8 BOM · 차변 `3` / 대변 `4` 복식 쌍).
pub(super) fn douzone_csv(ctx: &ExportContext, rows: &[ExportRow]) -> String {
    let mut out = String::from("\u{FEFF}");
    let head: Vec<String> = [
        "전표일자", "전표번호", "차대구분", "계정과목코드", "계정과목명", "거래처명",
        "거래처주소", "금액", "통화", "USDC금액", "적요", "프로젝트코드", "선박명", "항차",
        "B/L번호", "회사도메인", "사업자등록번호", "증빙링크",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    out.push_str(&csv_line(&head));
    out.push_str("\r\n");

    let (dr_code, dr_name) = split_account(&ctx.debit_account, "83100", "지급수수료");
    let (cr_code, cr_name) = split_account(&ctx.credit_account, "10300", "보통예금(USDC)");
    let gnums = group_date_numbers(rows, utc_ymd_compact);

    for r in rows {
        let ymd = utc_ymd_compact(r.ts);
        let slip_no = format!("{:04}", gnums.get(&(r.group_key.clone(), ymd.clone())).copied().unwrap_or(1));
        let (amt, cur) = match &ctx.fx {
            Some(fx) => (row_fiat_text(r, fx), fx.currency.clone()),
            None => (r.amount_usdc.clone(), "USDC".into()),
        };
        let memo = build_memo(r);
        let proof = if !r.verify_url.is_empty() { r.verify_url.clone() } else { r.explorer_url.clone() };
        for (dc, code, acc_name) in [("3", &dr_code, &dr_name), ("4", &cr_code, &cr_name)] {
            let line = vec![
                ymd.clone(), slip_no.clone(), dc.into(), code.clone(), acc_name.clone(),
                r.vendor_name.clone(), r.to.clone(), amt.clone(), cur.clone(), r.amount_usdc.clone(),
                memo.clone(), r.project_code.clone(), r.vessel.clone(), r.voyage.clone(),
                r.bl_no.clone(), ctx.org_domain.clone(), ctx.biz_reg_no.clone(), proof.clone(),
            ];
            out.push_str(&csv_line(&line));
            out.push_str("\r\n");
        }
    }
    out
}

/// QuickBooks Online Journal Entry 호환 CSV (복식부기 Debits / Credits · `(group_key, JournalDate)` 별 JournalNo).
pub(super) fn quickbooks_csv(ctx: &ExportContext, rows: &[ExportRow]) -> String {
    let mut out = String::from("\u{FEFF}");
    let head: Vec<String> = [
        "JournalNo", "JournalDate", "Currency", "AccountName", "Debits", "Credits",
        "Description", "Name", "Class", "Location", "Memo",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    out.push_str(&csv_line(&head));
    out.push_str("\r\n");

    let dr_acc = if ctx.debit_account.trim().is_empty() {
        "Maritime Data & API Fees".to_string()
    } else {
        ctx.debit_account.trim().to_string()
    };
    let cr_acc = if ctx.credit_account.trim().is_empty() {
        "Solana USDC Operating Wallet".to_string()
    } else {
        ctx.credit_account.trim().to_string()
    };
    let gnums = group_date_numbers(rows, utc_date);

    for r in rows {
        let jdate = utc_date(r.ts);
        let jno = format!("BUDU-{:04}", gnums.get(&(r.group_key.clone(), jdate.clone())).copied().unwrap_or(1));
        let (amt, cur) = match &ctx.fx {
            Some(fx) => (row_fiat_text(r, fx), fx.currency.clone()),
            None => (r.amount_usdc.clone(), "USDC".into()),
        };
        let class_val = match (r.vessel.is_empty(), r.voyage.is_empty()) {
            (false, false) => format!("{} / {}", r.vessel, r.voyage),
            (false, true) => r.vessel.clone(),
            (true, false) => r.voyage.clone(),
            (true, true) => r.project_label.clone(),
        };
        let desc = build_memo(r);
        let proof = if !r.verify_url.is_empty() { &r.verify_url } else { &r.explorer_url };
        let memo = [
            if r.bl_no.is_empty() { String::new() } else { format!("B/L {}", r.bl_no) },
            format!("USDC {}", r.amount_usdc),
            proof.clone(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");

        let dr_row = vec![
            jno.clone(), jdate.clone(), cur.clone(), dr_acc.clone(), amt.clone(), String::new(),
            desc.clone(), r.vendor_name.clone(), class_val.clone(), r.project_code.clone(), memo.clone(),
        ];
        let cr_row = vec![
            jno, jdate, cur, cr_acc.clone(), String::new(), amt,
            desc, r.vendor_name.clone(), class_val, r.project_code.clone(), memo,
        ];
        out.push_str(&csv_line(&dr_row));
        out.push_str("\r\n");
        out.push_str(&csv_line(&cr_row));
        out.push_str("\r\n");
    }
    out
}

#[derive(Serialize)]
struct CargoWiseCharge {
    group_key: String,
    job_number: String,
    project: String,
    vessel_name: String,
    voyage_number: String,
    bill_of_lading: String,
    creditor_name: String,
    creditor_address: String,
    charge_code: String,
    invoice_date: String,
    currency: String,
    os_amount: String,
    local_currency: String,
    local_amount: String,
    exchange_rate: String,
    invoice_reference: String,
    resource: String,
    verify_url: String,
    explorer_url: String,
    source_hash: String,
}

fn build_cargowise_charges(ctx: &ExportContext, rows: &[ExportRow]) -> Vec<CargoWiseCharge> {
    rows.iter()
        .map(|r| {
            let (local_cur, local_amt, fx_rate) = match &ctx.fx {
                Some(fx) => (fx.currency.clone(), row_fiat_text(r, fx), fx.rate_text.clone()),
                None => ("USDC".into(), r.amount_usdc.clone(), "1".into()),
            };
            CargoWiseCharge {
                group_key: r.group_key.clone(),
                job_number: if !r.project_code.is_empty() { r.project_code.clone() } else { r.project_label.clone() },
                project: r.project_label.clone(),
                vessel_name: r.vessel.clone(),
                voyage_number: r.voyage.clone(),
                bill_of_lading: r.bl_no.clone(),
                creditor_name: r.vendor_name.clone(),
                creditor_address: r.to.clone(),
                charge_code: "DATA-X402".into(),
                invoice_date: utc_date(r.ts),
                currency: "USDC".into(),
                os_amount: r.amount_usdc.clone(),
                local_currency: local_cur,
                local_amount: local_amt,
                exchange_rate: fx_rate,
                invoice_reference: if !r.settle_tx.is_empty() { r.settle_tx.clone() } else { r.payment_sig.clone() },
                resource: r.resource.clone(),
                verify_url: r.verify_url.clone(),
                explorer_url: r.explorer_url.clone(),
                source_hash: r.source_hash.clone(),
            }
        })
        .collect()
}

/// CargoWise One AP Charge / Job Costing 호환 CSV (`Project` 열 포함, JSON 필드와 1:1 대응).
pub(super) fn cargowise_csv(ctx: &ExportContext, rows: &[ExportRow]) -> String {
    let mut out = String::from("\u{FEFF}");
    let head: Vec<String> = [
        "GroupKey", "JobNumber", "Project", "VesselName", "VoyageNumber", "BillOfLading",
        "CreditorName", "CreditorAddress", "ChargeCode", "InvoiceDate",
        "Currency", "OSAmount", "LocalCurrency", "LocalAmount", "ExchangeRate",
        "InvoiceReference", "Resource", "VerifyUrl", "ExplorerUrl", "SourceHash",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    out.push_str(&csv_line(&head));
    out.push_str("\r\n");

    for c in build_cargowise_charges(ctx, rows) {
        let line = vec![
            c.group_key, c.job_number, c.project, c.vessel_name, c.voyage_number, c.bill_of_lading,
            c.creditor_name, c.creditor_address, c.charge_code, c.invoice_date,
            c.currency, c.os_amount, c.local_currency, c.local_amount, c.exchange_rate,
            c.invoice_reference, c.resource, c.verify_url, c.explorer_url, c.source_hash,
        ];
        out.push_str(&csv_line(&line));
        out.push_str("\r\n");
    }
    out
}

/// CargoWise One AP Charge / Job Costing 호환 JSON.
pub(super) fn cargowise_json(ctx: &ExportContext, rows: &[ExportRow]) -> String {
    let charges = build_cargowise_charges(ctx, rows);
    let total_units: u64 = rows.iter().fold(0u64, |acc, r| acc.saturating_add(r.units));
    let total_local = ctx.fx.as_ref().map(|f| {
        let sum_minor: u128 = rows
            .iter()
            .map(|r| r.fiat_minor.unwrap_or_else(|| convert_to_minor_units(r.units, f)))
            .sum();
        format_minor_units(sum_minor, &f.currency)
    });
    let doc = serde_json::json!({
        "schema": "budu.cargowise.ap-charges.v1",
        "generated_at_utc": ctx.generated_at,
        "network": ctx.network,
        "group_by": ctx.group_by,
        "company": {
            "name": ctx.org_name,
            "domain": ctx.org_domain,
            "biz_reg_no": ctx.biz_reg_no,
            "lei": ctx.lei,
            "wallet": ctx.wallet,
        },
        "fx": ctx.fx.as_ref().map(|f| serde_json::json!({
            "currency": f.currency,
            "rate": f.rate_text,
            "source": f.source,
        })),
        "totals": {
            "count": charges.len(),
            "usdc": crate::job::fmt_units(total_units),
            "local_amount": total_local,
        },
        "charges": charges,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n"
}
