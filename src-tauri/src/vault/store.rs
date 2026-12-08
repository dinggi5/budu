// 금고 설정·충전 기록 저장 — 체인·계정별 `~/.budu/vault(-체인번호)(-a계정).json` 과 계정별 충전 기록.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use super::protocol::vault_pda;
use crate::chain::{active_chain, chain_file};
use crate::solana::parse_pubkey;
use crate::store::{budu_dir, read_to_string_limited, write_atomic_durable, write_json, DurableError};
use crate::wallet::{account_file_name, active_account_index};

const KEEP_TOPUPS: usize = 50;
const MAX_VAULT_FILE_BYTES: u64 = 128 * 1024;
const MAX_TOPUPS_FILE_BYTES: u64 = 512 * 1024;

static TOPUP_FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 활성 체인에 연결된 Squads v4 비즈니스 금고 설정.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct VaultConfig {
    /// Squads v4 Multisig PDA (base58).
    pub(crate) multisig: String,
    /// Squads v4 SpendingLimit PDA (base58).
    pub(crate) spending_limit: String,
    /// 파생된 금고(Vault) PDA (`["multisig", multisig, "vault", vault_index]`, base58).
    pub(crate) vault: String,
    /// 금고 인덱스 (기본 0).
    pub(crate) vault_index: u8,
    /// 사용자가 붙인 이름 (선택).
    #[serde(default)]
    pub(crate) label: String,
    /// 연결 시점의 체인 ID (103 = 데브넷, 101 = 메인넷).
    pub(crate) chain_id: u64,
}

/// 금고에서 부두 지갑으로 충전한 기록 한 줄.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct VaultTopupRecord {
    pub(crate) ts: u64,
    pub(crate) vault: String,
    pub(crate) to: String,
    pub(crate) units: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) units_str: String,
    pub(crate) signature: String,
    /// "sending" · "confirmed" · "failed" · "expired" · "unknown"
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) detail: String,
    pub(crate) valid_until: u64,
    #[serde(default)]
    pub(crate) slot: Option<u64>,
    /// 확인 화면 1건의 멱등 식별자 — 재시도 시 이중 충전을 막는다.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) intent_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) multisig: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) spending_limit: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) finalized: bool,
    pub(crate) chain_id: u64,
}

pub(super) fn config_path_for(account_index: u32) -> Result<PathBuf, String> {
    // 계정 0은 기존 `vault.json` · `vault-101.json` 유지(하위 호환), 계정 1+은 `vault-a1.json` · `vault-101-a1.json` 으로 분리.
    Ok(budu_dir()?.join(account_file_name(
        &chain_file("vault"),
        account_index,
    )))
}

pub(super) fn config_path() -> Result<PathBuf, String> {
    config_path_for(active_account_index())
}

/// 화면이 보고 있던 계정이 비어 있거나 실행 시점의 활성 계정과 다르면 거절한다.
pub(super) fn check_expected_wallet(expected: &str, active: &str) -> Result<(), String> {
    let exp = expected.trim();
    if exp.is_empty() || exp != active {
        return Err(crate::i18n::ts!(
            "계정이 바뀌었습니다. 다시 확인해 주십시오.",
            "The active account changed. Please refresh."
        )
        .into());
    }
    Ok(())
}

/// 표준 금고 설정 파일명(`vault(-체인)(-a계정).json`)이면 대응하는 지원 체인 ID 를 돌려준다.
pub(super) fn vault_file_chain_id(name: &str) -> Option<u64> {
    let stem = name.strip_suffix(".json")?;
    let base = if let Some((head, tail)) = stem.rsplit_once("-a") {
        let idx: u32 = tail.parse().ok()?;
        if idx == 0 || tail != idx.to_string() {
            return None;
        }
        head
    } else {
        stem
    };
    if base == "vault" {
        return Some(crate::policy::SOLANA_DEVNET_ID);
    }
    let cid_str = base.strip_prefix("vault-")?;
    let cid: u64 = cid_str.parse().ok()?;
    if cid == crate::policy::SOLANA_DEVNET_ID
        || cid_str != cid.to_string()
        || !crate::policy::SUPPORTED_CHAIN_IDS.contains(&cid)
    {
        return None;
    }
    Some(cid)
}

fn is_valid_vault_file(path: &Path, expected_chain_id: u64) -> bool {
    let Ok(s) = read_to_string_limited(path, MAX_VAULT_FILE_BYTES) else {
        return false;
    };
    let Ok(cfg) = serde_json::from_str::<VaultConfig>(&s) else {
        return false;
    };
    cfg.chain_id == expected_chain_id
        && parse_pubkey(&cfg.multisig)
            .and_then(|ms| vault_pda(&ms, cfg.vault_index))
            .is_some_and(|(derived, _)| parse_pubkey(&cfg.vault) == Some(derived))
        && parse_pubkey(&cfg.spending_limit).is_some()
}

pub(super) fn read_config_for(account_index: u32) -> Option<VaultConfig> {
    let p = config_path_for(account_index).ok()?;
    let s = read_to_string_limited(&p, MAX_VAULT_FILE_BYTES).ok()?;
    let cfg: VaultConfig = serde_json::from_str(&s).ok()?;
    let ms_pk = parse_pubkey(&cfg.multisig)?;
    parse_pubkey(&cfg.spending_limit)?;
    let vault_pk = parse_pubkey(&cfg.vault)?;
    if cfg.chain_id != active_chain().chain_id {
        return None;
    }
    let (derived, _) = vault_pda(&ms_pk, cfg.vault_index)?;
    if derived != vault_pk {
        return None;
    }
    Some(cfg)
}

pub(crate) fn read_config() -> Option<VaultConfig> {
    read_config_for(active_account_index())
}

/// 어느 체인·계정에든 유효한 회사 금고가 연결되어 있는가(구버전 사용자의 비즈니스 모드 이관 판정용).
#[tauri::command]
pub(crate) fn has_any_vault() -> bool {
    let Ok(dir) = budu_dir() else {
        return false;
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            return false;
        };
        let Some(cid) = vault_file_chain_id(&name) else {
            return false;
        };
        is_valid_vault_file(&entry.path(), cid)
    })
}

pub(super) fn write_config(cfg: &VaultConfig) -> Result<(), String> {
    write_json(config_path()?, cfg)?;
    crate::settings::mark_business_mode_on();
    Ok(())
}

pub(super) fn remove_config() -> Result<(), String> {
    // 마지막 금고 해제 전에 비즈니스 모드 플래그를 settings.json 에 확정 저장한다(실패 시 금고를 지우지 않음).
    crate::settings::enable_business_mode()?;
    let p = config_path()?;
    match fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) fn rename_config(
    label: &str,
    expected_chain_id: u64,
    expected_multisig: &str,
    expected_spending_limit: &str,
) -> Result<VaultConfig, String> {
    if active_chain().chain_id != expected_chain_id {
        return Err(crate::i18n::ts!(
            "네트워크가 바뀌었습니다. 다시 확인해 주십시오.",
            "The network changed. Please refresh."
        )
        .into());
    }
    let Some(mut cfg) = read_config() else {
        return Err(crate::i18n::ts!("연결된 회사 금고가 없습니다", "No company vault is connected").into());
    };
    if cfg.multisig != expected_multisig.trim() || cfg.spending_limit != expected_spending_limit.trim() {
        return Err(crate::i18n::ts!(
            "연결된 금고가 이미 바뀌었습니다. 다시 확인해 주십시오.",
            "The connected vault has changed. Please refresh."
        )
        .into());
    }
    cfg.label = super::clean_label(label);
    write_config(&cfg)?;
    Ok(cfg)
}

fn topups_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(account_file_name(
        &chain_file("vault_topups"),
        active_account_index(),
    )))
}

pub(super) fn read_topups_at(p: &Path) -> Result<Vec<VaultTopupRecord>, String> {
    match read_to_string_limited(p, MAX_TOPUPS_FILE_BYTES) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) fn read_topups() -> Vec<VaultTopupRecord> {
    let mut list = topups_path()
        .and_then(|p| read_topups_at(&p))
        .unwrap_or_default();
    for r in &mut list {
        if r.units_str.is_empty() {
            r.units_str = r.units.to_string();
        }
    }
    list
}

pub(super) fn needs_reconcile(r: &VaultTopupRecord) -> bool {
    r.status == "sending" || r.status == "unknown" || (r.status == "confirmed" && !r.finalized)
}

pub(super) fn has_pending_topup() -> bool {
    read_topups().iter().any(|r| r.status == "sending")
}

fn trim_and_serialize(mut list: Vec<VaultTopupRecord>) -> Result<String, ()> {
    if list.len() > KEEP_TOPUPS {
        let mut kept = Vec::with_capacity(list.len());
        let mut resolved = 0usize;
        for item in list {
            if needs_reconcile(&item) {
                kept.push(item);
            } else if resolved < KEEP_TOPUPS {
                resolved += 1;
                kept.push(item);
            }
        }
        list = kept;
    }
    let mut json = serde_json::to_string_pretty(&list).map_err(|_| ())?;
    while (json.len() as u64) > MAX_TOPUPS_FILE_BYTES {
        let Some(idx) = list.iter().rposition(|r| !needs_reconcile(r)) else {
            return Err(());
        };
        list.remove(idx);
        json = serde_json::to_string_pretty(&list).map_err(|_| ())?;
    }
    Ok(json)
}

pub(super) fn prepend_topup(row: VaultTopupRecord) -> Result<(), bool> {
    let _g = TOPUP_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = topups_path().map_err(|_| false)?;
    let mut list = read_topups_at(&p).map_err(|_| false)?;
    if list.iter().any(|r| r.signature == row.signature) {
        return Err(false);
    }
    list.insert(0, row);
    let json = trim_and_serialize(list).map_err(|_| false)?;
    write_atomic_durable(&p, json.as_bytes()).map_err(|e| matches!(e, DurableError::NotDurable(_)))
}

fn is_terminal(r: &VaultTopupRecord) -> bool {
    r.finalized || matches!(r.status.as_str(), "failed" | "expired")
}

pub(super) fn update_topup(
    signature: &str,
    status: &str,
    detail: &str,
    finalized: bool,
) -> Result<bool, String> {
    let _g = TOPUP_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = topups_path()?;
    let mut list = read_topups_at(&p)?;
    let Some(r) = list.iter_mut().find(|r| r.signature == signature) else {
        return Ok(false);
    };
    if is_terminal(r) {
        return Ok(false);
    }
    // 이미 체인에서 확인(confirmed)된 기록은 늦게 도착한 조회가 expired·sending·unknown 으로 되돌리지 못하게 막는다.
    if r.status == "confirmed" && matches!(status, "expired" | "sending" | "unknown") {
        return Ok(false);
    }
    if r.status == status && r.detail == detail && r.finalized == finalized {
        return Ok(false);
    }
    r.status = status.into();
    r.detail = detail.into();
    r.finalized = finalized;
    let json = trim_and_serialize(list).map_err(|_| "topup record size limit".to_string())?;
    match write_atomic_durable(&p, json.as_bytes()) {
        Ok(()) => Ok(true),
        Err(crate::store::DurableError::NotDurable(_)) => Ok(true),
        Err(crate::store::DurableError::NotWritten(e)) => Err(e),
    }
}
