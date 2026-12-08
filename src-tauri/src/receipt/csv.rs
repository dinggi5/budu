// CSV 공용 직렬화(UTF-8 BOM · 수식 주입 무력화) · 정수 십진 환산 · 단일 작업 영수증 CSV · 표준 무역 경비 정산서 CSV.

use crate::history::HistoryEntry;
use crate::i18n::ts;

use super::{ExportContext, ExportRow, FxConfig};

const RATE_SCALE: u128 = 1_000_000;
const MAX_RATE_WHOLE: u128 = 10_000_000;

/// 십진 환율 문자열을 소수 6자리 스케일 정수와 정규화 문자열로 정확히 파싱한다(부동소수점 미사용).
pub(super) fn parse_decimal_rate(raw: &str) -> Result<(u128, String), String> {
    let s = raw.trim();
    if s.is_empty() || s.starts_with('-') || s.starts_with('+') {
        return Err(ts!("환율은 0보다 큰 유효한 십진수여야 합니다.", "Exchange rate must be a positive decimal.").into());
    }
    let mut parts = s.split('.');
    let whole_raw = parts.next().unwrap_or("");
    let frac_raw = parts.next();
    if parts.next().is_some() || whole_raw.is_empty() || !whole_raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ts!("환율 숫자 형식이 올바르지 않습니다(예: 1450 또는 1450.25).", "Invalid exchange rate format.").into());
    }
    let frac = match frac_raw {
        Some(f) => {
            if f.is_empty() || f.len() > 6 || !f.bytes().all(|b| b.is_ascii_digit()) {
                return Err(ts!("환율은 소수점 아래 최대 6자리까지만 입력할 수 있습니다.", "Exchange rate supports up to 6 decimal places.").into());
            }
            f
        }
        None => "",
    };
    let whole: u128 = whole_raw
        .parse()
        .map_err(|_| ts!("환율 숫자가 허용 범위를 벗어났습니다.", "Exchange rate is out of range.").to_string())?;
    if whole > MAX_RATE_WHOLE {
        return Err(ts!("환율 숫자가 허용 범위를 벗어났습니다.", "Exchange rate is out of range.").into());
    }
    let mut frac_padded = String::from(frac);
    while frac_padded.len() < 6 {
        frac_padded.push('0');
    }
    let frac_num: u128 = frac_padded.parse().unwrap_or(0);
    let scaled = whole * RATE_SCALE + frac_num;
    if scaled == 0 || scaled > MAX_RATE_WHOLE * RATE_SCALE {
        return Err(ts!("환율은 0보다 큰 유효한 숫자여야 합니다.", "Exchange rate must be a positive number.").into());
    }
    let trimmed_frac = frac.trim_end_matches('0');
    let canonical = if trimmed_frac.is_empty() {
        whole.to_string()
    } else {
        format!("{whole}.{trimmed_frac}")
    };
    Ok((scaled, canonical))
}

pub(super) fn parse_fx(cur: Option<&str>, rate: Option<&serde_json::Value>, src: Option<&str>) -> Result<Option<FxConfig>, String> {
    let Some(c) = cur.map(str::trim).filter(|s| !s.is_empty() && *s != "OFF" && *s != "USDC") else {
        return Ok(None);
    };
    let currency = match c.to_ascii_uppercase().as_str() {
        "KRW" => "KRW".to_string(),
        "USD" => "USD".to_string(),
        _ => return Err(ts!("지원하지 않는 환산 통화입니다(KRW · USD).", "Unsupported FX currency (KRW or USD).").into()),
    };
    let rate_str = match rate {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => return Err(ts!("환율 숫자를 입력해 주세요.", "Enter a valid exchange rate.").into()),
    };
    let (rate_scaled, rate_text) = parse_decimal_rate(&rate_str)?;
    let source = match src.map(str::trim) {
        Some("coingecko") => "coingecko".into(),
        _ => "manual".into(),
    };
    Ok(Some(FxConfig { currency, rate_scaled, rate_text, source }))
}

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

/// CSV 한 칸 — 제어 문자 제거 후 선행 공백을 제외한 첫 문자가 수식(`=,+,-,@`)이면 무력화하고 내부 따옴표를 이중화한다.
pub(super) fn cell(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    let s = if s.trim_start().starts_with(['=', '+', '-', '@']) {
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

/// USDC 마이크로단위(`10^-6`) × 스케일 환율(`10^-6`) → 법정화폐 최소 단위 정수(KRW=원, USD=센트, 반올림, 부동소수점 미사용).
pub(super) fn convert_to_minor_units(usdc_units: u64, fx: &FxConfig) -> u128 {
    let prod = (usdc_units as u128).saturating_mul(fx.rate_scaled);
    if fx.currency == "KRW" {
        prod.saturating_add(500_000_000_000) / 1_000_000_000_000
    } else {
        prod.saturating_add(5_000_000_000) / 10_000_000_000
    }
}

/// 최소 단위 정수를 통화 문자열로 직렬화한다(KRW=정수 원, USD=소수 2자리).
pub(super) fn format_minor_units(minor: u128, currency: &str) -> String {
    if currency == "KRW" {
        minor.to_string()
    } else {
        format!("{}.{:02}", minor / 100, minor % 100)
    }
}

/// 행에 미리 확정된 법정화폐 금액 문자열을 반환한다.
pub(super) fn row_fiat_text(r: &ExportRow, fx: &FxConfig) -> String {
    let minor = r.fiat_minor.unwrap_or_else(|| convert_to_minor_units(r.units, fx));
    format_minor_units(minor, &fx.currency)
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
    let mut total_minor: u128 = 0;
    for r in rows {
        total_units = total_units.saturating_add(r.units);
        let (fx_cur, fx_amt, fx_rate) = match &ctx.fx {
            Some(fx) => {
                let minor = r.fiat_minor.unwrap_or_else(|| convert_to_minor_units(r.units, fx));
                total_minor = total_minor.saturating_add(minor);
                (fx.currency.clone(), format_minor_units(minor, &fx.currency), fx.rate_text.clone())
            }
            None => (String::new(), String::new(), String::new()),
        };
        let line = vec![
            r.group_key.clone(), utc_text(r.ts), ctx.org_name.clone(), ctx.org_domain.clone(),
            ctx.biz_reg_no.clone(), ctx.lei.clone(), r.project_label.clone(), r.project_code.clone(),
            r.vessel.clone(), r.voyage.clone(), r.bl_no.clone(), r.vendor_name.clone(), r.to.clone(),
            r.resource.clone(), r.amount_usdc.clone(), fx_cur, fx_amt, fx_rate, r.settle_tx.clone(),
            r.explorer_url.clone(), r.verify_url.clone(), r.source_hash.clone(), r.agent.clone(), ctx.network.clone(),
        ];
        out.push_str(&csv_line(&line));
        out.push_str("\r\n");
    }

    let (tot_cur, tot_fiat) = match &ctx.fx {
        Some(fx) => (fx.currency.clone(), format_minor_units(total_minor, &fx.currency)),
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
