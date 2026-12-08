// 영수증 CSV 및 무역 경비 정산서 · 회계/ERP 전표(더존 · QuickBooks · CargoWise · 인쇄용 HTML) 내보내기.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::history::HistoryEntry;
use crate::i18n::{tf, ts};
use crate::job_meta::JobTradeMeta;

mod csv;
mod erp;
mod statement_html;

#[cfg(test)]
use csv::parse_decimal_rate;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FxConfig {
    pub(super) currency: String,
    /// 소수 6자리 스케일 정수 환율 (`rate_text` 와 정확히 일치).
    pub(super) rate_scaled: u128,
    /// 계산에 실제로 쓴 정규화 십진 환율 문자열 (모든 CSV·JSON·HTML 출력에 그대로 사용).
    pub(super) rate_text: String,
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
    /// 거래별로 한 번 확정된 법정화폐 최소 단위 정수(KRW=원, USD=센트). 모든 전표·소계·총계는 이 정수를 합산한다.
    pub(super) fiat_minor: Option<u128>,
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
    /// 정밀 십진 환율 문자열(`"1450.25"`, 최대 소수 6자리 · 부동소수점 변환 배제).
    #[serde(default)]
    pub(crate) fx_rate: Option<String>,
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

/// 같은 초에 반복 내보내기할 때 기존 파일을 덮어쓰지 않고 `-2`, `-3` 순번을 붙여 새 파일을 만든다.
pub(super) fn write_unique_file(dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    for n in 1..=999usize {
        let name = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{n}.{ext}")
        };
        let path = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(bytes).map_err(|e| e.to_string())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(ts!("같은 이름의 파일이 너무 많아 저장하지 못했습니다.", "Too many files with the same name.").into())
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
    fx: Option<&FxConfig>,
) -> Result<Vec<ExportRow>, String> {
    let mut rows = Vec::new();
    let mut mandate_cache: HashMap<String, Option<crate::agent_shared::SignedNote>> = HashMap::new();
    for e in entries.iter().rev() {
        if e.status != "settled" {
            continue;
        }
        if let Some(jf) = job_filter {
            if e.job != jf {
                continue;
            }
        }
        let amt = &e.amount;
        let units = crate::job::usdc_units(amt).filter(|&u| u > 0).ok_or_else(|| {
            tf!(
                "정산 완료 기록의 금액 형식이 손상되어 내보낼 수 없습니다: {amt}",
                "Corrupt settled payment amount cannot be exported: {amt}"
            )
        })?;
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
        let verify_url = crate::identity::verify_link_for_entry(e, chain_id, org_domain, &mut mandate_cache);
        let source_hash = e
            .receipt
            .as_ref()
            .and_then(crate::agent_shared::parse_receipt)
            .filter(|r| e.settle_tx.is_empty() || r.settle_tx == e.settle_tx)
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
            fiat_minor: fx.map(|f| csv::convert_to_minor_units(units, f)),
            settle_tx: e.settle_tx.clone(),
            payment_sig: e.detail.clone(),
            explorer_url,
            verify_url,
            source_hash,
            agent: e.agent.clone(),
        });
    }
    rows.sort_by(|a, b| a.group_key.cmp(&b.group_key).then(a.ts.cmp(&b.ts)));
    Ok(rows)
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
    let chain = crate::chain::active_chain();
    let acc = crate::wallet::active_account().map_err(|_| ts!("지갑을 먼저 열어 주세요.", "Open a wallet first.").to_string())?;
    let entries = crate::history::archive::read_all_sent_history_checked(chain.chain_id, acc.index, &acc.address)?;
    if !entries.iter().any(|e| e.job == job) {
        return Err(ts!("이 프로젝트의 기록이 없습니다.", "There are no records for this project.").into());
    }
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
    let stem = format!("budu-receipt-{}-{stamp}", csv::slug(&job));
    let path = write_unique_file(&dir, &stem, "csv", body.as_bytes())?;
    Ok(path.to_string_lossy().into_owned())
}

/// 무역 경비 정산서 및 회계·ERP(더존·QuickBooks·CargoWise) 전표를 생성해 다운로드 폴더에 저장한다.
#[tauri::command]
pub(crate) fn export_trade_report(req: TradeExportRequest) -> Result<TradeExportResult, String> {
    let group_by = match req.group_by.trim() {
        "bl_no" | "vessel" | "voyage" | "project_code" | "project" => req.group_by.trim().to_string(),
        _ => "project".into(),
    };
    let fx = csv::parse_fx(req.fx_currency.as_deref(), req.fx_rate.as_deref(), req.fx_source.as_deref())?;
    let job_filter = req
        .job
        .as_deref()
        .map(crate::policy::clip_job)
        .filter(|s| !s.is_empty());

    let chain = crate::chain::active_chain();
    let acc = crate::wallet::active_account().map_err(|_| ts!("지갑을 먼저 열어 주세요.", "Open a wallet first.").to_string())?;
    let (network, suffix) = if chain.chain_id == crate::policy::SOLANA_MAINNET_ID {
        ("solana-mainnet", "")
    } else {
        ("solana-devnet", "?cluster=devnet")
    };

    // 활성 지갑에 귀속된 회사 신원만 본문·전표·검증 링크에 함께 사용한다(다른 지갑의 회사 정보 유출 차단).
    let owned_org = crate::settings::read_settings()
        .org
        .filter(|o| !o.wallet.is_empty() && o.wallet == acc.address)
        .unwrap_or_default();

    let entries = crate::history::archive::read_all_sent_history_checked(chain.chain_id, acc.index, &acc.address)?;
    let job_names = crate::job_names::read_names_for(chain.chain_id);
    let job_meta = crate::job_meta::read_all_meta_for(chain.chain_id)?;
    let vendors = crate::contacts::vendor_names_for(chain.chain_id);

    let rows = collect_export_rows(
        &entries,
        job_filter.as_deref(),
        &group_by,
        chain.chain_id,
        suffix,
        &owned_org.domain,
        &job_names,
        &job_meta,
        &vendors,
        fx.as_ref(),
    )?;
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
        org_name: owned_org.name,
        org_domain: owned_org.domain,
        biz_reg_no: owned_org.biz_reg_no,
        lei: owned_org.lei,
        wallet: acc.address,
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
    let stem = format!("budu-{prefix}-{label_slug}-{stamp}");
    let path = write_unique_file(&dir, &stem, ext, body.as_bytes())?;

    let total_units: u64 = rows.iter().fold(0u64, |acc, r| acc.saturating_add(r.units));
    let groups: BTreeSet<&str> = rows.iter().map(|r| r.group_key.as_str()).collect();
    let total_fiat = ctx.fx.as_ref().map(|f| {
        let sum_minor: u128 = rows.iter().filter_map(|r| r.fiat_minor).sum();
        csv::format_minor_units(sum_minor, &f.currency)
    });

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
