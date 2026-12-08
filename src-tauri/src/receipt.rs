// 영수증 CSV 및 무역 경비 정산서 · 회계/ERP 전표(더존 · QuickBooks · CargoWise · 인쇄용 HTML) 내보내기.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::history::HistoryEntry;
use crate::i18n::ts;
use crate::job_meta::JobTradeMeta;

mod csv;
mod erp;
mod statement_html;

#[derive(Clone, Debug)]
pub(super) struct FxConfig {
    pub(super) currency: String,
    pub(super) rate: f64,
    pub(super) source: String,
}

#[derive(Clone, Debug)]
pub(super) struct ExportContext {
    pub(super) scope_title: String,
    pub(super) network: String,
    pub(super) generated_at: String,
    pub(super) group_by: String,
    pub(super) org_name: String,
    pub(super) org_domain: String,
    pub(super) biz_reg_no: String,
    pub(super) lei: String,
    pub(super) wallet: String,
    pub(super) fx: Option<FxConfig>,
    pub(super) debit_account: String,
    pub(super) credit_account: String,
}

#[derive(Clone, Debug)]
pub(super) struct ExportRow {
    pub(super) group_key: String,
    pub(super) ts: u64,
    pub(super) project_label: String,
    pub(super) vessel: String,
    pub(super) voyage: String,
    pub(super) bl_no: String,
    pub(super) project_code: String,
    pub(super) vendor_name: String,
    pub(super) to: String,
    pub(super) resource: String,
    pub(super) amount_usdc: String,
    pub(super) units: u64,
    pub(super) settle_tx: String,
    pub(super) payment_sig: String,
    pub(super) explorer_url: String,
    pub(super) verify_url: String,
    pub(super) source_hash: String,
    pub(super) agent: String,
}

#[derive(Deserialize)]
pub(crate) struct TradeExportRequest {
    /// 특정 프로젝트 이름표. 비어 있으면 모든 정산 결제 일괄 내보내기.
    #[serde(default)]
    pub(crate) job: Option<String>,
    /// `budu-csv` | `statement-html` | `douzone-csv` | `quickbooks-csv` | `cargowise-csv` | `cargowise-json`
    pub(crate) format: String,
    /// `project` | `bl_no` | `vessel` | `voyage` | `project_code`
    #[serde(default = "default_group_by")]
    pub(crate) group_by: String,
    #[serde(default)]
    pub(crate) fx_currency: Option<String>,
    #[serde(default)]
    pub(crate) fx_rate: Option<f64>,
    #[serde(default)]
    pub(crate) fx_source: Option<String>,
    #[serde(default)]
    pub(crate) debit_account: Option<String>,
    #[serde(default)]
    pub(crate) credit_account: Option<String>,
}

fn default_group_by() -> String {
    "project".into()
}

#[derive(Serialize)]
pub(crate) struct TradeExportResult {
    pub(crate) path: String,
    pub(crate) format: String,
    pub(crate) rows: usize,
    pub(crate) groups: usize,
    pub(crate) total_usdc: String,
    pub(crate) total_fiat: Option<String>,
    pub(crate) fx_currency: Option<String>,
}

fn parse_fx(cur: Option<&str>, rate: Option<f64>, src: Option<&str>) -> Result<Option<FxConfig>, String> {
    let Some(c) = cur.map(str::trim).filter(|s| !s.is_empty() && *s != "OFF" && *s != "USDC") else {
        return Ok(None);
    };
    let currency = match c.to_ascii_uppercase().as_str() {
        "KRW" => "KRW".to_string(),
        "USD" => "USD".to_string(),
        _ => return Err(ts!("지원하지 않는 환산 통화입니다(KRW · USD).", "Unsupported FX currency (KRW or USD).").into()),
    };
    let r = rate.ok_or_else(|| ts!("환율 숫자를 입력해 주세요.", "Enter a valid exchange rate.").to_string())?;
    if !r.is_finite() || r <= 0.0 || r > 10_000_000.0 {
        return Err(ts!("환율은 0보다 큰 유효한 숫자여야 합니다.", "Exchange rate must be a positive number.").into());
    }
    let source = match src.map(str::trim) {
        Some("coingecko") => "coingecko".into(),
        _ => "manual".into(),
    };
    Ok(Some(FxConfig { currency, rate: r, source }))
}

fn host_of_url(raw: &str) -> String {
    reqwest::Url::parse(raw)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default()
}

fn pick_group_key(group_by: &str, project_label: &str, meta: &JobTradeMeta) -> String {
    let unassigned = ts!("미지정", "Unassigned");
    match group_by {
        "bl_no" => if meta.bl_no.is_empty() { unassigned.into() } else { meta.bl_no.clone() },
        "vessel" => if meta.vessel.is_empty() { unassigned.into() } else { meta.vessel.clone() },
        "voyage" => match (meta.vessel.is_empty(), meta.voyage.is_empty()) {
            (_, true) => unassigned.into(),
            (false, false) => format!("{} / {}", meta.vessel, meta.voyage),
            (true, false) => meta.voyage.clone(),
        },
        "project_code" => if meta.project_code.is_empty() { unassigned.into() } else { meta.project_code.clone() },
        _ => if project_label.is_empty() { ts!("미분류", "Uncategorized").into() } else { project_label.to_string() },
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_export_rows(
    entries: &[HistoryEntry],
    job_filter: Option<&str>,
    group_by: &str,
    chain_id: u64,
    explorer_suffix: &str,
    org_domain: &str,
    job_names: &BTreeMap<String, String>,
    job_meta: &BTreeMap<String, JobTradeMeta>,
    vendors: &BTreeMap<String, String>,
) -> Vec<ExportRow> {
    let mut rows = Vec::new();
    for e in entries.iter().rev() {
        if e.status != "settled" {
            continue;
        }
        if let Some(jf) = job_filter {
            if e.job != jf {
                continue;
            }
        }
        let units = crate::job::usdc_units(&e.amount).unwrap_or(0);
        if units == 0 {
            continue;
        }
        let meta = job_meta.get(&e.job).cloned().unwrap_or_default();
        let project_label = job_names.get(&e.job).cloned().unwrap_or_else(|| e.job.clone());
        let group_key = pick_group_key(group_by, &project_label, &meta);
        let vendor_name = vendors
            .get(e.to.trim())
            .cloned()
            .filter(|v| !v.is_empty())
            .or_else(|| {
                let h = host_of_url(&e.resource);
                (!h.is_empty()).then_some(h)
            })
            .unwrap_or_else(|| e.to.clone());
        let explorer_url = if e.settle_tx.is_empty() {
            String::new()
        } else {
            format!("https://explorer.solana.com/tx/{}{explorer_suffix}", e.settle_tx)
        };
        let verify_url = crate::identity::verify_link_for_entry(e, chain_id, org_domain);
        let source_hash = e
            .receipt
            .as_ref()
            .and_then(crate::agent_shared::parse_receipt)
            .and_then(|r| r.source_evidence)
            .map(|se| se.source_hash)
            .unwrap_or_default();
        rows.push(ExportRow {
            group_key,
            ts: e.ts,
            project_label,
            vessel: meta.vessel,
            voyage: meta.voyage,
            bl_no: meta.bl_no,
            project_code: meta.project_code,
            vendor_name,
            to: e.to.clone(),
            resource: e.resource.clone(),
            amount_usdc: crate::job::fmt_units(units),
            units,
            settle_tx: e.settle_tx.clone(),
            payment_sig: e.detail.clone(),
            explorer_url,
            verify_url,
            source_hash,
            agent: e.agent.clone(),
        });
    }
    rows.sort_by(|a, b| a.group_key.cmp(&b.group_key).then(a.ts.cmp(&b.ts)));
    rows
}

fn render_format(format: &str, ctx: &ExportContext, rows: &[ExportRow]) -> Result<(String, &'static str, &'static str), String> {
    match format {
        "budu-csv" => Ok((csv::trade_standard_csv(ctx, rows), "trade", "csv")),
        "statement-html" => Ok((statement_html::render_statement_html(ctx, rows), "statement", "html")),
        "douzone-csv" => Ok((erp::douzone_csv(ctx, rows), "douzone", "csv")),
        "quickbooks-csv" => Ok((erp::quickbooks_csv(ctx, rows), "quickbooks", "csv")),
        "cargowise-csv" => Ok((erp::cargowise_csv(ctx, rows), "cargowise", "csv")),
        "cargowise-json" => Ok((erp::cargowise_json(ctx, rows), "cargowise", "json")),
        _ => Err(ts!("지원하지 않는 내보내기 형식입니다.", "Unsupported export format.").into()),
    }
}

/// 기존 작업별 영수증 CSV 를 다운로드 폴더에 쓰고 경로를 돌려준다(하위 호환).
#[tauri::command]
pub(crate) fn export_job_receipt(job: String) -> Result<String, String> {
    let job = crate::policy::clip_job(&job);
    if job.is_empty() {
        return Err(ts!("프로젝트 이름이 비어 있습니다.", "The project name is empty.").into());
    }
    let entries = crate::history::get_history(Some(100_000));
    if !entries.iter().any(|e| e.job == job) {
        return Err(ts!("이 프로젝트의 기록이 없습니다.", "There are no records for this project.").into());
    }
    let chain = crate::chain::active_chain();
    let (network, suffix) = if chain.chain_id == crate::policy::SOLANA_MAINNET_ID {
        ("solana-mainnet", "")
    } else {
        ("solana-devnet", "?cluster=devnet")
    };
    let body = csv::legacy_receipt_csv(&job, &entries, network, suffix);
    let dir: PathBuf = dirs::download_dir()
        .or_else(dirs::home_dir)
        .ok_or_else(|| ts!("저장할 폴더를 찾지 못했습니다.", "Couldn't find a folder to save to.").to_string())?;
    let stamp = csv::utc_text(crate::store::now_secs()).replace([' ', ':'], "").replace('-', "");
    let path = dir.join(format!("budu-receipt-{}-{stamp}.csv", csv::slug(&job)));
    std::fs::write(&path, body.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

/// 무역 경비 정산서 및 회계·ERP(더존·QuickBooks·CargoWise) 전표를 생성해 다운로드 폴더에 저장한다.
#[tauri::command]
pub(crate) fn export_trade_report(req: TradeExportRequest) -> Result<TradeExportResult, String> {
    let group_by = match req.group_by.trim() {
        "bl_no" | "vessel" | "voyage" | "project_code" | "project" => req.group_by.trim().to_string(),
        _ => "project".into(),
    };
    let fx = parse_fx(req.fx_currency.as_deref(), req.fx_rate, req.fx_source.as_deref())?;
    let job_filter = req
        .job
        .as_deref()
        .map(crate::policy::clip_job)
        .filter(|s| !s.is_empty());

    let chain = crate::chain::active_chain();
    let (network, suffix) = if chain.chain_id == crate::policy::SOLANA_MAINNET_ID {
        ("solana-mainnet", "")
    } else {
        ("solana-devnet", "?cluster=devnet")
    };

    let wallet = crate::wallet::active_account().map(|a| a.address).unwrap_or_default();
    let org = crate::settings::read_settings().org.unwrap_or_default();
    let org_domain_for_link = if !org.wallet.is_empty() && org.wallet == wallet {
        org.domain.clone()
    } else {
        String::new()
    };

    let entries = crate::history::get_history(Some(100_000));
    let job_names = crate::job_names::get_job_names();
    let job_meta = crate::job_meta::read_all_meta();
    let vendors = crate::contacts::vendor_names_for(chain.chain_id);

    let rows = collect_export_rows(
        &entries,
        job_filter.as_deref(),
        &group_by,
        chain.chain_id,
        suffix,
        &org_domain_for_link,
        &job_names,
        &job_meta,
        &vendors,
    );
    if rows.is_empty() {
        return Err(ts!("내보낼 정산 완료 결제 내역이 없습니다.", "There are no settled payments to export.").into());
    }

    let scope_title = match &job_filter {
        Some(j) => job_names.get(j).cloned().unwrap_or_else(|| j.clone()),
        None => ts!("전체 프로젝트 일괄 정산", "All projects batch export").into(),
    };
    let now = crate::store::now_secs();
    let ctx = ExportContext {
        scope_title: scope_title.clone(),
        network: network.into(),
        generated_at: csv::utc_text(now),
        group_by,
        org_name: org.name,
        org_domain: org.domain,
        biz_reg_no: org.biz_reg_no,
        lei: org.lei,
        wallet,
        fx,
        debit_account: req.debit_account.unwrap_or_default(),
        credit_account: req.credit_account.unwrap_or_default(),
    };

    let (body, prefix, ext) = render_format(req.format.trim(), &ctx, &rows)?;
    let dir: PathBuf = dirs::download_dir()
        .or_else(dirs::home_dir)
        .ok_or_else(|| ts!("저장할 폴더를 찾지 못했습니다.", "Couldn't find a folder to save to.").to_string())?;
    let stamp = csv::utc_text(now).replace([' ', ':'], "").replace('-', "");
    let label_slug = job_filter.as_deref().map(csv::slug).unwrap_or_else(|| "all".into());
    let path = dir.join(format!("budu-{prefix}-{label_slug}-{stamp}.{ext}"));
    std::fs::write(&path, body.as_bytes()).map_err(|e| e.to_string())?;

    let total_units: u64 = rows.iter().fold(0u64, |acc, r| acc.saturating_add(r.units));
    let groups: BTreeSet<&str> = rows.iter().map(|r| r.group_key.as_str()).collect();
    let total_fiat = ctx.fx.as_ref().map(|f| csv::format_fiat_amount(total_units, f));

    Ok(TradeExportResult {
        path: path.to_string_lossy().into_owned(),
        format: req.format,
        rows: rows.len(),
        groups: groups.len(),
        total_usdc: crate::job::fmt_units(total_units),
        total_fiat,
        fx_currency: ctx.fx.map(|f| f.currency),
    })
}

#[cfg(test)]
mod tests;
