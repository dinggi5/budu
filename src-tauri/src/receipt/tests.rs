use super::*;

#[test]
fn utc_text_is_right() {
    assert_eq!(csv::utc_text(0), "1970-01-01 00:00:00");
    assert_eq!(csv::utc_text(951_782_400), "2000-02-29 00:00:00");
    assert_eq!(csv::utc_text(1_795_219_199), "2026-11-20 23:59:59");
}

#[test]
fn cells_are_quoted_and_formulas_defused_even_with_leading_spaces() {
    assert_eq!(csv::cell("a\"b"), "\"a\"\"b\"");
    assert_eq!(csv::cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
    assert_eq!(csv::cell("  =SUM(A1:A2)"), "\"'  =SUM(A1:A2)\"");
    assert_eq!(csv::cell(" -1"), "\"' -1\"");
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

fn fx_krw(rate_str: &str) -> FxConfig {
    let (rate_scaled, rate_text) = parse_decimal_rate(rate_str).unwrap();
    FxConfig { currency: "KRW".into(), rate_scaled, rate_text, source: "manual".into() }
}

fn sample_ctx(group_by: &str, rate_str: &str) -> ExportContext {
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
        fx: Some(fx_krw(rate_str)),
        debit_account: String::new(),
        credit_account: String::new(),
    }
}

#[test]
fn rounding_totals_match_sum_of_posted_lines_and_preserve_exact_rate() {
    // 0.01 USDC × 1450 KRW = 14.5 → 반올림 15원. 2건이면 전표 차변·대변 합계 30원이며, 정산서·CSV·JSON 총계도 30원이어야 한다(29원 불가).
    let list = vec![
        e(1_796_700_200, "job-a", "settled", "0.01"),
        e(1_796_700_100, "job-a", "settled", "0.01"),
    ];
    let fx = fx_krw("1450");
    let rows = collect_export_rows(&list, None, "project", 101, "", "", &BTreeMap::new(), &BTreeMap::new(), &BTreeMap::new(), Some(&fx)).unwrap();
    assert_eq!(rows[0].fiat_minor, Some(15));
    assert_eq!(rows[1].fiat_minor, Some(15));

    // 금액 파싱이 불가능한 정산 건은 조용히 버리지 않고 내보내기 오류를 반환한다.
    let bad_amt = vec![e(1_796_700_300, "job-a", "settled", "invalid"), e(1_796_700_100, "job-a", "settled", "0.01")];
    assert!(collect_export_rows(&bad_amt, None, "project", 101, "", "", &BTreeMap::new(), &BTreeMap::new(), &BTreeMap::new(), None).is_err());

    let ctx = sample_ctx("project", "1450");
    let trade_csv = csv::trade_standard_csv(&ctx, &rows);
    assert!(trade_csv.contains("\"30\""), "CSV 총계는 30원이어야 함: {trade_csv}");
    assert!(!trade_csv.contains("\"29\""));

    let html = statement_html::render_statement_html(&ctx, &rows);
    assert!(html.contains("30 KRW"), "HTML 총계·소계는 30 KRW 여야 함");
    assert!(!html.contains("29 KRW"));

    let cw: serde_json::Value = serde_json::from_str(&erp::cargowise_json(&ctx, &rows)).unwrap();
    assert_eq!(cw["totals"]["local_amount"], "30");

    // 5자리 소수 환율(1450.12345)은 반올림·잘림 없이 그대로 직렬화된다.
    let ctx_exact = sample_ctx("project", "1450.12345");
    let rows_exact = collect_export_rows(&list, None, "project", 101, "", "", &BTreeMap::new(), &BTreeMap::new(), &BTreeMap::new(), ctx_exact.fx.as_ref()).unwrap();
    let csv_exact = csv::trade_standard_csv(&ctx_exact, &rows_exact);
    assert!(csv_exact.contains("\"1450.12345\""));
    let cw_exact: serde_json::Value = serde_json::from_str(&erp::cargowise_json(&ctx_exact, &rows_exact)).unwrap();
    assert_eq!(cw_exact["fx"]["rate"], "1450.12345");
    assert_eq!(cw_exact["charges"][0]["exchange_rate"], "1450.12345");
}

#[test]
fn quickbooks_splits_journal_no_by_date_and_cargowise_csv_matches_json_project() {
    // 같은 B/L 이지만 UTC 날짜가 다른 두 결제 → QuickBooks JournalNo 가 날짜별로 분리되어야 한다.
    let day1 = 1_796_688_000; // 2026-12-08 00:00:00 UTC
    let day2 = day1 + 86_400; // 2026-12-09 00:00:00 UTC
    let list = vec![
        e(day2, "job-a", "settled", "0.06"),
        e(day1, "job-a", "settled", "0.05"),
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
    let mut names = BTreeMap::new();
    names.insert("job-a".into(), "부산 신항 입항".into());

    let ctx = sample_ctx("bl_no", "1400");
    let rows = collect_export_rows(&list, None, "bl_no", 101, "", "busan-shipping.co.kr", &names, &meta, &BTreeMap::new(), ctx.fx.as_ref()).unwrap();

    let qb = erp::quickbooks_csv(&ctx, &rows);
    let qb_lines: Vec<&str> = qb.trim_end().split("\r\n").collect();
    assert_eq!(qb_lines.len(), 5);
    assert!(qb_lines[1].starts_with("\"BUDU-0001\",\"2026-12-08\""));
    assert!(qb_lines[2].starts_with("\"BUDU-0001\",\"2026-12-08\""));
    assert!(qb_lines[3].starts_with("\"BUDU-0002\",\"2026-12-09\""));
    assert!(qb_lines[4].starts_with("\"BUDU-0002\",\"2026-12-09\""));

    // CargoWise CSV 는 Project 열을 포함하고 JSON 의 project 필드와 일치한다.
    let cw_csv = erp::cargowise_csv(&ctx, &rows);
    let cw_lines: Vec<&str> = cw_csv.trim_end().split("\r\n").collect();
    assert!(cw_lines[0].contains("\"JobNumber\",\"Project\",\"VesselName\""));
    assert!(cw_lines[1].contains("\"PUS-01\",\"부산 신항 입항\""));
    let cw_json: serde_json::Value = serde_json::from_str(&erp::cargowise_json(&ctx, &rows)).unwrap();
    assert_eq!(cw_json["charges"][0]["job_number"], "PUS-01");
    assert_eq!(cw_json["charges"][0]["project"], "부산 신항 입항");

    // HTML 이스케이프 검증
    let html = statement_html::render_statement_html(&ctx, &rows);
    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
}

#[test]
fn unique_file_creation_never_overwrites_same_second_export() {
    let _d = crate::store::test_dir::use_temp("receipt-unique");
    let dir = crate::store::budu_dir().unwrap();
    let p1 = write_unique_file(&dir, "budu-trade-all-20261208", "csv", b"first").unwrap();
    let p2 = write_unique_file(&dir, "budu-trade-all-20261208", "csv", b"second").unwrap();
    assert_ne!(p1, p2);
    assert!(p2.file_name().unwrap().to_string_lossy().ends_with("-2.csv"));
    assert_eq!(std::fs::read(&p1).unwrap(), b"first");
    assert_eq!(std::fs::read(&p2).unwrap(), b"second");
}

#[test]
fn history_checked_reads_archive_and_fails_on_corrupt_archive_line() {
    let _d = crate::store::test_dir::use_temp("receipt-archive-checked");
    let dir = crate::store::budu_dir().unwrap();
    let cid = crate::policy::SOLANA_DEVNET_ID;
    let hot = dir.join(crate::policy::chain_file_name(cid, "history"));
    let arch = crate::policy::history_archive_path(&hot);
    let hot_row = e(200, "new-job", "settled", "0.02");
    let arch_row = e(100, "old-job", "settled", "0.01");
    // id 가 없는 구형 기록이 hot 과 archive 양쪽에 겹쳐 있어도 이중 집계하지 않는다.
    std::fs::write(&hot, serde_json::to_string(&vec![hot_row.clone(), arch_row.clone()]).unwrap()).unwrap();
    std::fs::write(&arch, format!("{}\n", serde_json::to_string(&arch_row).unwrap())).unwrap();

    let all = crate::history::archive::read_all_sent_history_checked(cid, 0, "").unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].job, "new-job");
    assert_eq!(all[1].job, "old-job");

    // 보관 파일에 손상된 줄이 있으면 조용히 건너뛰지 않고 Err 반환
    std::fs::write(&arch, "{corrupt_line\n").unwrap();
    assert!(crate::history::archive::read_all_sent_history_checked(cid, 0, "").is_err());
}
