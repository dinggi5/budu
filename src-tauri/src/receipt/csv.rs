// CSV 공용 직렬화(UTF-8 BOM · 수식 주입 무력화) · 단일 작업 영수증 CSV · 표준 무역 경비 정산서 CSV.

use crate::history::HistoryEntry;
use crate::i18n::ts;

use super::{ExportContext, ExportRow, FxConfig};

/// 유닉스 초 → `YYYY-MM-DD HH:MM:SS` (UTC).
pub(super) fn utc_text(ts: u64) -> String {
    let (days, secs) = (ts / 86_400, ts % 86_400);
    let (y, m, d) = civil_from_days(days as i64);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// 유닉스 초 → `YYYY-MM-DD` (UTC).
pub(super) fn utc_date(ts: u64) -> String {
    let (y, m, d) = civil_from_days((ts / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// 유닉스 초 → `YYYYMMDD` (더존 전표일자).
pub(super) fn utc_ymd_compact(ts: u64) -> String {
    let (y, m, d) = civil_from_days((ts / 86_400) as i64);
    format!("{y:04}{m:02}{d:02}")
}

/// Howard Hinnant `civil_from_days`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// CSV 한 칸 — 따옴표로 감싸고 수식 주입 시작 문자(`=,+,-,@`)를 무력화한다.
pub(super) fn cell(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    let s = if s.starts_with(['=', '+', '-', '@']) {
        format!("'{s}")
    } else {
        s
    };
    format!("\"{}\"", s.replace('"', "\"\""))
}

pub(super) fn csv_line(cols: &[String]) -> String {
    cols.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",")
}

pub(super) fn status_text(e: &HistoryEntry) -> &'static str {
    match e.status.as_str() {
        "settled" if e.checked => ts!("정산됨(체인 확인)", "Settled (verified on-chain)"),
        "settled" => ts!("정산됨(판매자 보고)", "Settled (per seller)"),
        "signed" => ts!("정산 대기", "Awaiting settlement"),
        "settle_failed" => ts!("정산 실패(판매자 보고)", "Settlement failed (per seller)"),
        "expired" => ts!("만료 · 안 나감", "Expired · not paid"),
        "reverted" => ts!("체인에서 실패 · 안 나감", "Failed on-chain · not paid"),
        "blocked" => ts!("차단됨", "Blocked"),
        _ => ts!("실패", "Failed"),
    }
}

/// 파일 이름용 슬러그 — 글자·숫자만 두고 나머지는 `-`, 40자까지.
pub(super) fn slug(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    let s: String = s.chars().take(40).collect();
    if s.is_empty() {
        "job".into()
    } else {
        s
    }
}

/// USDC 마이크로단위(`u64`, 6자리)와 환율로 법정화폐 표시 문자열을 계산한다(KRW 정수 반올림, USD 소수 2자리).
pub(super) fn format_fiat_amount(usdc_units: u64, fx: &FxConfig) -> String {
    let val = (usdc_units as f64 / 1_000_000.0) * fx.rate;
    if fx.currency == "KRW" {
        format!("{}", val.round() as i64)
    } else {
        format!("{val:.2}")
    }
}

/// 기존 작업별 영수증 CSV (하위 호환 유지).
pub(super) fn legacy_receipt_csv(job: &str, entries: &[HistoryEntry], network: &str, explorer_suffix: &str) -> String {
    let mut out = String::from("\u{FEFF}");
    let head = [
        ts!("시각(UTC)", "Time (UTC)"),
        ts!("프로젝트", "Project"),
        ts!("상태", "Status"),
        ts!("금액", "Amount"),
        ts!("토큰", "Token"),
        ts!("판매자", "Seller"),
        ts!("결제 대상", "Resource"),
        ts!("정산 tx", "Settlement tx"),
        ts!("탐색기", "Explorer"),
        ts!("지갑 서명", "Wallet signature"),
        ts!("네트워크", "Network"),
        ts!("비고", "Note"),
        ts!("AI", "AI"),
        ts!("AI 예산", "Mandate"),
        ts!("응답 해시(SHA-256)", "Response hash (SHA-256)"),
        ts!("원천 API 출처", "Source API"),
        ts!("원천 API 해시(SHA-256)", "Source hash (SHA-256)"),
        ts!("검증 링크", "Verify URL"),
        ts!("조달 영수증(서명)", "Procurement receipt (signed)"),
    ];
    out.push_str(&head.iter().map(|h| cell(h)).collect::<Vec<_>>().join(","));
    out.push_str("\r\n");
    let is_en = crate::i18n::lang() == crate::i18n::Lang::En;
    let mut settled: u64 = 0;
    for e in entries.iter().rev().filter(|e| e.job == job) {
        let link = if e.settle_tx.is_empty() || !matches!(e.status.as_str(), "settled" | "reverted") {
            String::new()
        } else {
            format!("https://explorer.solana.com/tx/{}{explorer_suffix}", e.settle_tx)
        };
        let sig = if crate::history::is_signature_row(&e.status) { e.detail.as_str() } else { "" };
        let mut note = if crate::history::is_signature_row(&e.status) {
            String::new()
        } else {
            crate::policy::format_reason_code(&e.detail, is_en).unwrap_or_else(|| e.detail.clone())
        };
        if e.undelivered && matches!(e.status.as_str(), "settled" | "signed" | "settle_failed") {
            note = ts!("내용 못 받음 — 판매자에게 정산 tx 로 문의", "Content not received — contact the seller with the settlement tx").into();
        }
        if e.status == "settled" {
            settled = settled.saturating_add(crate::job::usdc_units(&e.amount).unwrap_or(0));
        }
        let (hash, src_provider, src_hash, src_verify_url, receipt) = match &e.receipt {
            Some(n) => {
                let parsed = crate::agent_shared::parse_receipt(n);
                let hash = parsed.as_ref().map(|r| r.sha256.clone()).unwrap_or_default();
                let (sp, sh, sv) = parsed
                    .and_then(|r| r.source_evidence)
                    .map(|se| (format!("{} ({})", se.provider, se.source), se.source_hash, se.verify_url))
                    .unwrap_or_default();
                (hash, sp, sh, sv, serde_json::to_string(n).unwrap_or_default())
            }
            None => (String::new(), String::new(), String::new(), String::new(), String::new()),
        };
        let row = [
            utc_text(e.ts), e.job.clone(), status_text(e).into(), e.amount.clone(), e.token.clone(),
            e.to.clone(), e.resource.clone(), e.settle_tx.clone(), link, sig.into(), network.into(),
            note, e.agent.clone(), e.mandate.clone(), hash, src_provider, src_hash, src_verify_url, receipt,
        ];
        out.push_str(&csv_line(&row));
        out.push_str("\r\n");
    }
    let total = [
        String::new(), job.into(), ts!("합계(정산됨)", "Total (settled)").into(),
        crate::job::fmt_units(settled), "USDC".into(),
    ];
    out.push_str(&csv_line(&total));
    out.push_str("\r\n");
    out
}

/// 확장 무역 경비 정산서 표준 CSV — 회사 신원·선박/항차/B/L/프로젝트 코드·거래처·환율·검증 링크 포함.
pub(super) fn trade_standard_csv(ctx: &ExportContext, rows: &[ExportRow]) -> String {
    let mut out = String::from("\u{FEFF}");
    let head: Vec<String> = [
        ts!("묶음 기준", "Group"),
        ts!("시각(UTC)", "Time (UTC)"),
        ts!("회사명", "Company"),
        ts!("회사 도메인", "Domain"),
        ts!("사업자등록번호", "Biz Reg No"),
        ts!("LEI", "LEI"),
        ts!("프로젝트", "Project"),
        ts!("프로젝트 코드", "Project code"),
        ts!("선박명", "Vessel"),
        ts!("항차", "Voyage"),
        ts!("B/L 번호", "B/L No"),
        ts!("거래처", "Vendor"),
        ts!("판매자 주소", "Seller address"),
        ts!("결제 대상", "Resource"),
        ts!("금액(USDC)", "Amount (USDC)"),
        ts!("환산 통화", "Fiat currency"),
        ts!("환산 금액", "Fiat amount"),
        ts!("적용 환율", "FX rate"),
        ts!("정산 TX", "Settlement TX"),
        ts!("탐색기 링크", "Explorer URL"),
        ts!("부두 검증 링크", "Budu Verify URL"),
        ts!("원천 API 해시", "Source hash"),
        ts!("AI", "AI"),
        ts!("네트워크", "Network"),
    ]
    .into_iter()
    .map(String::from)
    .collect();
    out.push_str(&csv_line(&head));
    out.push_str("\r\n");

    let mut total_units: u64 = 0;
    for r in rows {
        total_units = total_units.saturating_add(r.units);
        let (fx_cur, fx_amt, fx_rate) = match &ctx.fx {
            Some(fx) => (fx.currency.clone(), format_fiat_amount(r.units, fx), format!("{:.4}", fx.rate)),
            None => (String::new(), String::new(), String::new()),
        };
        let line = vec![
            r.group_key.clone(),
            utc_text(r.ts),
            ctx.org_name.clone(),
            ctx.org_domain.clone(),
            ctx.biz_reg_no.clone(),
            ctx.lei.clone(),
            r.project_label.clone(),
            r.project_code.clone(),
            r.vessel.clone(),
            r.voyage.clone(),
            r.bl_no.clone(),
            r.vendor_name.clone(),
            r.to.clone(),
            r.resource.clone(),
            r.amount_usdc.clone(),
            fx_cur,
            fx_amt,
            fx_rate,
            r.settle_tx.clone(),
            r.explorer_url.clone(),
            r.verify_url.clone(),
            r.source_hash.clone(),
            r.agent.clone(),
            ctx.network.clone(),
        ];
        out.push_str(&csv_line(&line));
        out.push_str("\r\n");
    }

    let (tot_cur, tot_fiat) = match &ctx.fx {
        Some(fx) => (fx.currency.clone(), format_fiat_amount(total_units, fx)),
        None => (String::new(), String::new()),
    };
    let summary = vec![
        ts!("합계", "Total").into(),
        String::new(), ctx.org_name.clone(), ctx.org_domain.clone(), ctx.biz_reg_no.clone(), ctx.lei.clone(),
        String::new(), String::new(), String::new(), String::new(), String::new(),
        format!("{}건", rows.len()), String::new(), String::new(),
        crate::job::fmt_units(total_units), tot_cur, tot_fiat,
    ];
    out.push_str(&csv_line(&summary));
    out.push_str("\r\n");
    out
}
