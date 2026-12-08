use super::*;

#[test]
fn utc_text_is_right() {
    assert_eq!(csv::utc_text(0), "1970-01-01 00:00:00");
    assert_eq!(csv::utc_text(951_782_400), "2000-02-29 00:00:00");
    assert_eq!(csv::utc_text(1_795_219_199), "2026-11-20 23:59:59");
}

#[test]
fn cells_are_quoted_and_formulas_defused() {
    assert_eq!(csv::cell("a\"b"), "\"a\"\"b\"");
    assert_eq!(csv::cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
    assert_eq!(csv::cell("-1"), "\"'-1\"");
    assert_eq!(csv::cell("줄\n바꿈"), "\"줄바꿈\"");
}

fn e(ts: u64, job: &str, status: &str, amount: &str) -> HistoryEntry {
    HistoryEntry {
        ts,
        token: "USDC".into(),
        to: "FTJv216m3TxgSpVJK5sr7JfoXCuUB8Wsnmyb4D7Bciww".into(),
        amount: amount.into(),
        status: status.into(),
        detail: "SIG111".into(),
        job: job.into(),
        resource: "https://port.example.com/busan-arrival-brief".into(),
        settle_tx: if status == "settled" { "TX999".into() } else { String::new() },
        ..Default::default()
    }
}

#[test]
fn legacy_receipt_has_only_that_job_oldest_first_with_settled_total() {
    let list = vec![
        e(300, "오슬로호", "settled", "0.05"),
        e(250, "다른 작업", "settled", "9"),
        e(200, "오슬로호", "expired", "0.01"),
        e(100, "오슬로호", "settled", "0.01"),
    ];
    let body = csv::legacy_receipt_csv("오슬로호", &list, "solana-devnet", "?cluster=devnet");
    assert!(body.starts_with('\u{FEFF}'));
    let lines: Vec<&str> = body.trim_end().split("\r\n").collect();
    assert_eq!(lines.len(), 1 + 3 + 1, "{body}");
    assert!(lines[1].starts_with("\"1970-01-01 00:01:40\""));
    assert!(lines[3].contains("https://explorer.solana.com/tx/TX999?cluster=devnet"));
    assert!(!lines[2].contains("explorer"));
    assert!(lines[4].contains("\"0.06\""));
    assert!(!body.contains("\"9\""));
}

#[test]
fn slug_keeps_letters() {
    assert_eq!(csv::slug("HMM 오슬로호 12/18 부산 입항"), "HMM-오슬로호-12-18-부산-입항");
    assert_eq!(csv::slug("///"), "job");
}

fn sample_ctx(group_by: &str) -> ExportContext {
    ExportContext {
        scope_title: "전체 정산".into(),
        network: "solana-mainnet".into(),
        generated_at: "2026-12-08 10:00:00".into(),
        group_by: group_by.into(),
        org_name: "부산해운(주)".into(),
        org_domain: "busan-shipping.co.kr".into(),
        biz_reg_no: "123-45-67890".into(),
        lei: "5493001KJTIIGC8Y1R12".into(),
        wallet: "7cPEkoicB4Ads1PqZzJ9xUWnJZczUPC6JqNrsNcECoP1".into(),
        fx: Some(FxConfig { currency: "KRW".into(), rate: 1400.0, source: "manual".into() }),
        debit_account: String::new(),
        credit_account: String::new(),
    }
}

#[test]
fn erp_exports_group_by_bl_balance_debits_credits_and_escape_html() {
    let list = vec![
        e(1_796_700_200, "job-b", "settled", "0.06"),
        e(1_796_700_100, "job-a", "settled", "0.05"),
        e(1_796_700_050, "job-a", "expired", "9.99"),
    ];
    let mut meta = BTreeMap::new();
    meta.insert(
        "job-a".into(),
        JobTradeMeta {
            vessel: "HMM 가온호<script>alert(1)</script>".into(),
            voyage: "014E".into(),
            bl_no: "HDMU-001".into(),
            project_code: "PUS-01".into(),
        },
    );
    meta.insert(
        "job-b".into(),
        JobTradeMeta {
            vessel: "HMM 오슬로호".into(),
            voyage: "009W".into(),
            bl_no: "HDMU-002".into(),
            project_code: "PUS-02".into(),
        },
    );
    let mut vendors = BTreeMap::new();
    vendors.insert("FTJv216m3TxgSpVJK5sr7JfoXCuUB8Wsnmyb4D7Bciww".into(), "부두 부산항 게이트웨이".into());

    let rows = collect_export_rows(
        &list,
        None,
        "bl_no",
        101,
        "",
        "busan-shipping.co.kr",
        &BTreeMap::new(),
        &meta,
        &vendors,
    );
    assert_eq!(rows.len(), 2, "정산 완료 2건만 포함(만료 제외)");
    assert_eq!(rows[0].group_key, "HDMU-001");
    assert_eq!(rows[1].group_key, "HDMU-002");

    let ctx = sample_ctx("bl_no");

    // 1. 더존: 2건 -> 헤더 1줄 + 차/대 4줄, 차변 합 == 대변 합
    let dz = erp::douzone_csv(&ctx, &rows);
    let dz_lines: Vec<&str> = dz.trim_end().split("\r\n").collect();
    assert_eq!(dz_lines.len(), 5);
    assert!(dz_lines[1].contains("\"0001\",\"3\",\"83100\""));
    assert!(dz_lines[2].contains("\"0001\",\"4\",\"10300\""));
    assert!(dz_lines[3].contains("\"0002\",\"3\",\"83100\""));
    assert!(dz.contains("\"70\"")); // 0.05 * 1400 = 70 KRW
    assert!(dz.contains("\"84\"")); // 0.06 * 1400 = 84 KRW

    // 2. QuickBooks: 헤더 1줄 + 차/대 4줄
    let qb = erp::quickbooks_csv(&ctx, &rows);
    let qb_lines: Vec<&str> = qb.trim_end().split("\r\n").collect();
    assert_eq!(qb_lines.len(), 5);
    assert!(qb.contains("\"BUDU-0001\""));
    assert!(qb.contains("\"BUDU-0002\""));

    // 3. CargoWise JSON: 유효 JSON + 회사 신원 + B/L·선박·항차
    let cw_raw = erp::cargowise_json(&ctx, &rows);
    let cw: serde_json::Value = serde_json::from_str(&cw_raw).unwrap();
    assert_eq!(cw["schema"], "budu.cargowise.ap-charges.v1");
    assert_eq!(cw["company"]["lei"], "5493001KJTIIGC8Y1R12");
    assert_eq!(cw["charges"].as_array().unwrap().len(), 2);
    assert_eq!(cw["charges"][0]["bill_of_lading"], "HDMU-001");
    assert_eq!(cw["totals"]["usdc"], "0.11");

    // 4. 인쇄용 HTML 정산서: XSS 스크립트 완전 이스케이프
    let html = statement_html::render_statement_html(&ctx, &rows);
    assert!(!html.contains("<script>"), "XSS 스크립트 태그는 이스케이프되어야 한다");
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("5493001KJTIIGC8Y1R12"));
    assert!(html.contains("HDMU-001"));
}
