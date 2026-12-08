// 경리·회계 제출용 인쇄·PDF 무역 경비 정산서 (자체 완결형 HTML).
//
// 원칙:
//   - 외부 네트워크 요청·스크립트·CDN 0개 (로컬 파일로 열어 macOS·Windows 브라우저에서 즉시 PDF 저장/인쇄 가능).
//   - 모든 사용자·AI·판매자 문자열을 `html_escape` 처리해 XSS 를 원천 차단한다.
//   - 링크(`href`)는 검증된 `https://` URL 만 허용하고, 소계·총계는 거래별 확정 원/센트 정수의 합으로 일치시킨다.

use std::collections::BTreeMap;

use crate::i18n::{lang, ts, Lang};

use super::csv::{convert_to_minor_units, format_minor_units, row_fiat_text, utc_text};
use super::{ExportContext, ExportRow};

pub(super) fn html_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ if ch.is_control() => {}
            _ => out.push(ch),
        }
    }
    out
}

fn safe_https_link(url: &str, label: &str) -> String {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return String::new();
    }
    format!(
        r#"<a href="{}" target="_blank" rel="noopener noreferrer">{}</a>"#,
        html_escape(trimmed),
        html_escape(label)
    )
}

fn group_by_label(group_by: &str) -> &'static str {
    match group_by {
        "bl_no" => ts!("B/L 번호별", "By B/L No"),
        "vessel" => ts!("선박별", "By vessel"),
        "voyage" => ts!("항차별", "By voyage"),
        "project_code" => ts!("프로젝트 코드별", "By project code"),
        _ => ts!("프로젝트별", "By project"),
    }
}

pub(super) fn render_statement_html(ctx: &ExportContext, rows: &[ExportRow]) -> String {
    // (건수, USDC 마이크로단위 합계, 거래별 확정 법정화폐 최소 단위 합계)
    let mut groups: BTreeMap<String, (usize, u64, u128)> = BTreeMap::new();
    let mut total_units = 0u64;
    let mut total_minor = 0u128;
    for r in rows {
        total_units = total_units.saturating_add(r.units);
        let row_minor = ctx
            .fx
            .as_ref()
            .map(|f| r.fiat_minor.unwrap_or_else(|| convert_to_minor_units(r.units, f)))
            .unwrap_or(0);
        total_minor = total_minor.saturating_add(row_minor);
        let e = groups.entry(r.group_key.clone()).or_insert((0, 0, 0));
        e.0 += 1;
        e.1 = e.1.saturating_add(r.units);
        e.2 = e.2.saturating_add(row_minor);
    }

    let total_usdc = crate::job::fmt_units(total_units);
    let total_fiat = ctx
        .fx
        .as_ref()
        .map(|f| format!("{} {}", format_minor_units(total_minor, &f.currency), f.currency))
        .unwrap_or_default();

    let mut group_rows = String::new();
    for (key, (cnt, units, g_minor)) in &groups {
        let fiat_cell = ctx
            .fx
            .as_ref()
            .map(|f| format!("{} {}", format_minor_units(*g_minor, &f.currency), html_escape(&f.currency)))
            .unwrap_or_else(|| "-".into());
        group_rows.push_str(&format!(
            "<tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{} USDC</td><td class=\"num\">{}</td></tr>\n",
            html_escape(key),
            cnt,
            html_escape(&crate::job::fmt_units(*units)),
            fiat_cell
        ));
    }

    let mut item_rows = String::new();
    for r in rows {
        let refs = [
            if r.vessel.is_empty() { String::new() } else { r.vessel.clone() },
            if r.voyage.is_empty() { String::new() } else { format!("V.{}", r.voyage) },
            if r.bl_no.is_empty() { String::new() } else { format!("B/L {}", r.bl_no) },
            if r.project_code.is_empty() { String::new() } else { r.project_code.clone() },
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        let fiat_cell = ctx
            .fx
            .as_ref()
            .map(|f| format!("{} {}", row_fiat_text(r, f), html_escape(&f.currency)))
            .unwrap_or_else(|| "-".into());
        let links = [
            safe_https_link(&r.verify_url, ts!("부두 검증", "Budu Verify")),
            safe_https_link(&r.explorer_url, ts!("온체인 TX", "On-chain TX")),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        item_rows.push_str(&format!(
            "<tr><td class=\"num\">{}</td><td><strong>{}</strong><div class=\"sub\">{}</div></td><td>{}<div class=\"sub\">{}</div></td><td class=\"num\">{} USDC<div class=\"sub\">{}</div></td><td>{}</td></tr>\n",
            html_escape(&utc_text(r.ts)),
            html_escape(&r.project_label),
            html_escape(&refs),
            html_escape(&r.vendor_name),
            html_escape(&r.resource),
            html_escape(&r.amount_usdc),
            fiat_cell,
            links
        ));
    }

    let fx_line = match &ctx.fx {
        Some(f) => format!(
            "1 USDC = {} {} ({})",
            html_escape(&f.rate_text),
            html_escape(&f.currency),
            html_escape(if f.source == "coingecko" {
                ts!("참고 시세 · CoinGecko", "Reference rate · CoinGecko")
            } else {
                ts!("사용자 입력 환율", "Manual accounting rate")
            })
        ),
        None => ts!("USDC 기준 (환산 없음)", "USDC only (no FX conversion)").into(),
    };

    let html_lang = if lang() == Lang::En { "en" } else { "ko" };
    let title = ts!("무역 경비 정산서 (Budu)", "Trade Expense Statement (Budu)");
    let print_btn = ts!("인쇄 / PDF 저장", "Print / Save as PDF");
    let company_line = if ctx.org_name.is_empty() {
        ts!("미등록", "Not set").to_string()
    } else {
        ctx.org_name.clone()
    };

    format!(
        r#"<!doctype html>
<html lang="{html_lang}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>{title}</title>
<style>
  @page {{ size: A4; margin: 16mm; }}
  body {{ font-family: -apple-system, BlinkMacSystemFont, "Pretendard", "Segoe UI", sans-serif; color: #1a1917; background: #fff; margin: 0; padding: 28px; font-size: 12px; line-height: 1.5; }}
  .wrap {{ max-width: 820px; margin: 0 auto; }}
  .head {{ display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; margin-bottom: 20px; }}
  h1 {{ font-size: 20px; margin: 0 0 4px; color: #1a1917; }}
  h2 {{ font-size: 13px; margin: 22px 0 8px; color: #004B95; }}
  .sub {{ font-size: 11px; color: #6b6862; word-break: break-all; }}
  .meta {{ display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px 20px; background: #f6f5f2; border-radius: 10px; padding: 14px 16px; }}
  .meta dt {{ font-size: 11px; color: #6b6862; }}
  .meta dd {{ margin: 2px 0 0; font-weight: 600; word-break: break-all; }}
  table {{ width: 100%; border-collapse: collapse; margin-top: 6px; }}
  th {{ text-align: left; font-size: 11px; color: #6b6862; padding: 7px 8px; border-bottom: 1px solid #e2dfd9; }}
  td {{ padding: 8px; vertical-align: top; border-bottom: 1px solid #f0ede7; }}
  .num {{ text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }}
  a {{ color: #004B95; text-decoration: none; }}
  a:hover {{ text-decoration: underline; }}
  .tot {{ margin-top: 16px; text-align: right; font-size: 14px; font-weight: 700; }}
  .btn {{ border: 0; background: #004B95; color: #fff; border-radius: 999px; padding: 8px 16px; font-size: 12px; font-weight: 600; cursor: pointer; }}
  @media print {{ body {{ padding: 0; }} .no-print {{ display: none !important; }} }}
</style>
</head>
<body>
<div class="wrap">
  <div class="head">
    <div>
      <h1>{title}</h1>
      <div class="sub">{scope_title} · {group_label} · {net} · {gen_at} UTC</div>
    </div>
    <button type="button" class="btn no-print" onclick="window.print()">{print_btn}</button>
  </div>
  <dl class="meta">
    <div><dt>{l_company}</dt><dd>{v_company}</dd></div>
    <div><dt>{l_domain}</dt><dd>{v_domain}</dd></div>
    <div><dt>{l_biz}</dt><dd>{v_biz}</dd></div>
    <div><dt>{l_wallet}</dt><dd>{v_wallet}</dd></div>
    <div><dt>{l_fx}</dt><dd>{v_fx}</dd></div>
    <div><dt>{l_total}</dt><dd>{total_usdc} USDC {total_fiat_suffix}</dd></div>
  </dl>
  <h2>{h_groups}</h2>
  <table>
    <thead><tr><th>{c_group}</th><th class="num">{c_cnt}</th><th class="num">USDC</th><th class="num">{c_fiat}</th></tr></thead>
    <tbody>{group_rows}</tbody>
  </table>
  <h2>{h_items}</h2>
  <table>
    <thead><tr><th class="num">{c_time}</th><th>{c_proj}</th><th>{c_vendor}</th><th class="num">{c_amt}</th><th>{c_proof}</th></tr></thead>
    <tbody>{item_rows}</tbody>
  </table>
  <div class="tot">{l_total}: {total_usdc} USDC {total_fiat_suffix}</div>
</div>
</body>
</html>
"#,
        html_lang = html_lang,
        title = html_escape(title),
        scope_title = html_escape(&ctx.scope_title),
        group_label = html_escape(group_by_label(&ctx.group_by)),
        net = html_escape(&ctx.network),
        gen_at = html_escape(&ctx.generated_at),
        print_btn = html_escape(print_btn),
        l_company = html_escape(ts!("회사명", "Company")),
        v_company = html_escape(&company_line),
        l_domain = html_escape(ts!("회사 도메인", "Company domain")),
        v_domain = html_escape(if ctx.org_domain.is_empty() { "-" } else { &ctx.org_domain }),
        l_biz = html_escape(ts!("사업자등록번호 / LEI", "Biz Reg No / LEI")),
        v_biz = html_escape(&format_biz_lei(&ctx.biz_reg_no, &ctx.lei)),
        l_wallet = html_escape(ts!("결제 지갑", "Wallet")),
        v_wallet = html_escape(if ctx.wallet.is_empty() { "-" } else { &ctx.wallet }),
        l_fx = html_escape(ts!("적용 환율", "Exchange rate")),
        v_fx = fx_line,
        l_total = html_escape(ts!("정산 합계", "Settled total")),
        total_usdc = html_escape(&total_usdc),
        total_fiat_suffix = if total_fiat.is_empty() { String::new() } else { format!("({})", html_escape(&total_fiat)) },
        h_groups = html_escape(ts!("항목별 합계", "Summary by group")),
        c_group = html_escape(group_by_label(&ctx.group_by)),
        c_cnt = html_escape(ts!("건수", "Count")),
        c_fiat = html_escape(ts!("환산 금액", "Converted")),
        group_rows = group_rows,
        h_items = html_escape(ts!("상세 결제 내역 및 온체인 증빙", "Itemized payments & on-chain proof")),
        c_time = html_escape(ts!("시각(UTC)", "Time (UTC)")),
        c_proj = html_escape(ts!("프로젝트 · 무역 참조", "Project · Trade ref")),
        c_vendor = html_escape(ts!("거래처 · 리소스", "Vendor · Resource")),
        c_amt = html_escape(ts!("금액", "Amount")),
        c_proof = html_escape(ts!("증빙 링크", "Proof links")),
        item_rows = item_rows,
    )
}

fn format_biz_lei(biz: &str, lei: &str) -> String {
    match (biz.is_empty(), lei.is_empty()) {
        (true, true) => "-".into(),
        (false, true) => biz.into(),
        (true, false) => format!("LEI {lei}"),
        (false, false) => format!("{biz} / LEI {lei}"),
    }
}
