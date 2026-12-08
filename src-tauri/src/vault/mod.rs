// 솔라나 스마트 계정 — Squads v4 비즈니스 금고 연결 · 상태 조회 · 지출 한도 탐색 · 충전.
//
// 구조: «Squads 금고 + 지출 한도 서명자» → 부두 지갑 충전 → 표준 x402 결제.
// 메인넷 기본 페이실리테이터(PayAI) 등 Path 1 전용 페이실리테이터는 Squads CPI 송금을 거절하므로,
// 회사 자금은 Squads 금고(멀티시그 + 체인 위 지출 한도)에 보관하고 부두 지갑이 승인된 한도 안에서만
// 운영 잔액을 충전해 기존 x402 결제를 그대로 수행한다.

use serde::Serialize;

use crate::chain::{active_chain, with_pinned_chain};
use crate::i18n::{tf, ts};
use crate::send::{FEE_LAMPORTS, RENT_FALLBACK};
use crate::settings::effective_rpc;
use crate::solana::{self, encode_pubkey, parse_pubkey};
use crate::wallet::{active_account, active_account_index, with_pinned_account};

pub(crate) mod build;
mod create;
mod exec;
mod msg;
pub(crate) mod protocol;
pub(crate) mod rpc;
mod settle;
pub(crate) mod store;

pub(crate) use create::VaultCreateResult;
pub(crate) use exec::VaultTopupResult;
pub(crate) use store::{VaultConfig, VaultTopupRecord};

use protocol::*;
use rpc::*;
use settle::reconcile_topups;
use store::*;

/// 화면에 내려주는 금고 온체인 상태 요약.
#[derive(Serialize)]
pub(crate) struct VaultStatusView {
    pub(crate) config: VaultConfig,
    /// 멀티시그 서명 임계값 · 전체 멤버 수 · 서명자 공개키 목록.
    pub(crate) threshold: u16,
    pub(crate) member_count: usize,
    pub(crate) members: Vec<String>,
    pub(crate) vault_usdc: String,
    pub(crate) vault_usdc_units: String,
    pub(crate) vault_sol: String,
    pub(crate) limit_usdc: String,
    pub(crate) limit_units: String,
    pub(crate) remaining_usdc: String,
    pub(crate) remaining_units: String,
    pub(crate) period: String,
    pub(crate) last_reset: i64,
    pub(crate) member_authorized: bool,
    pub(crate) destination_allowed: bool,
    pub(crate) mint_matches_usdc: bool,
    pub(crate) budu_ata_exists: bool,
    pub(crate) sol_need_lamports: u64,
    pub(crate) rent_exempt_min: u64,
    pub(crate) active_wallet: String,
}

/// 멀티시그에서 자동 탐색된 지출 한도 후보 한 건.
#[derive(Serialize)]
pub(crate) struct DiscoveredSpendingLimit {
    pub(crate) address: String,
    pub(crate) vault: String,
    pub(crate) vault_index: u8,
    pub(crate) limit_usdc: String,
    pub(crate) remaining_usdc: String,
    pub(crate) period: String,
    pub(crate) member_authorized: bool,
    pub(crate) destination_allowed: bool,
    pub(crate) mint_matches_usdc: bool,
}

pub(super) fn clean_label(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !crate::policy::is_hidden_char(*c))
        .collect::<String>()
        .trim()
        .chars()
        .take(48)
        .collect()
}

pub(super) async fn fetch_status_for(
    c: &reqwest::Client,
    rpc: &str,
    cfg: &VaultConfig,
    active_wallet: &str,
) -> Result<VaultStatusView, String> {
    let chain = active_chain();
    assert_cluster(c, rpc, chain.genesis_hash).await?;
    let ms_pk = parse_pubkey(&cfg.multisig).ok_or("bad multisig address")?;
    let active_pk = parse_pubkey(active_wallet).ok_or("bad active wallet")?;
    let usdc_mint_pk = parse_pubkey(chain.usdc_mint).expect("상수");

    let (ms, sl, vault_bal, ata_exists, rent_ata, rent_sys, cluster_now) = tokio::try_join!(
        fetch_multisig(c, rpc, &cfg.multisig),
        fetch_spending_limit(c, rpc, &ms_pk, &cfg.spending_limit),
        async {
            solana::fetch_balances(
                c,
                &solana::BalanceQuery {
                    rpc_url: rpc,
                    owner: &cfg.vault,
                    usdc_mint: chain.usdc_mint,
                    usdc_decimals: chain.usdc_decimals,
                    genesis_hash: chain.genesis_hash,
                },
            )
            .await
            .map_err(|e| crate::balance::describe(e, chain.genesis_hash))
        },
        token_account_exists_safe(
            c,
            rpc,
            chain.genesis_hash,
            active_wallet,
            chain.usdc_mint,
            chain.usdc_decimals,
        ),
        async { Ok(fetch_rent_for(c, rpc, 165).await.unwrap_or(RENT_FALLBACK.ata)) },
        async { Ok(fetch_rent_for(c, rpc, 0).await.unwrap_or(RENT_FALLBACK.sys)) },
        async { Ok::<Option<i64>, String>(fetch_cluster_unix_time(c, rpc).await) },
    )?;

    let (derived_vault, _) = vault_pda(&ms_pk, sl.vault_index).ok_or("vault PDA")?;
    let derived_vault_s = encode_pubkey(&derived_vault);
    if derived_vault_s != cfg.vault {
        return Err(ts!(
            "저장된 금고 주소와 온체인 지출 한도의 금고 인덱스가 다릅니다 — 다시 연결해 주십시오",
            "Saved vault address doesn't match the on-chain spending limit's vault index — reconnect the vault"
        )
        .into());
    }

    let eff_rem = sl.effective_remaining(cluster_now);
    let sol_need = FEE_LAMPORTS + if ata_exists { 0 } else { rent_ata };
    Ok(VaultStatusView {
        config: cfg.clone(),
        threshold: ms.threshold,
        member_count: ms.members.len(),
        members: ms.members.iter().map(|m| encode_pubkey(&m.key)).collect(),
        vault_usdc: solana::format_units(vault_bal.usdc_units, chain.usdc_decimals),
        vault_usdc_units: vault_bal.usdc_units.to_string(),
        vault_sol: solana::format_units(vault_bal.lamports, 9),
        limit_usdc: solana::format_units(sl.amount, chain.usdc_decimals),
        limit_units: sl.amount.to_string(),
        remaining_usdc: solana::format_units(eff_rem, chain.usdc_decimals),
        remaining_units: eff_rem.to_string(),
        period: sl.period.as_str().into(),
        last_reset: sl.last_reset,
        member_authorized: sl.allows_member(&active_pk),
        destination_allowed: sl.allows_destination(&active_pk),
        mint_matches_usdc: sl.mint == usdc_mint_pk,
        budu_ata_exists: ata_exists,
        sol_need_lamports: sol_need,
        rent_exempt_min: rent_sys,
        active_wallet: active_wallet.to_string(),
    })
}

/// 활성 체인·계정에 연결된 금고 설정을 디스크에서 빠르게 읽는다.
#[tauri::command]
pub(crate) fn get_vault_config(expected_wallet: Option<String>) -> Option<VaultConfig> {
    let acct = active_account().ok()?;
    if expected_wallet.as_deref().map(str::trim).is_some_and(|exp| !exp.is_empty() && exp != acct.address) {
        return None;
    }
    read_config_for(acct.index)
}

/// 연결된 금고의 실시간 온체인 잔액·지출 한도·권한 상태를 조회한다.
#[tauri::command]
pub(crate) async fn get_vault_status() -> Result<Option<VaultStatusView>, String> {
    let chain_id = active_chain().chain_id;
    let acct = active_account()?;
    let active_wallet = acct.address;
    with_pinned_chain(chain_id, with_pinned_account(acct.index, async move {
        let Some(cfg) = read_config() else {
            return Ok(None);
        };
        let rpc = effective_rpc();
        let c = client()?;
        fetch_status_for(&c, &rpc, &cfg, &active_wallet).await.map(Some)
    }))
    .await
}

/// 멀티시그 주소로 온체인 지출 한도 계정을 자동 탐색한다(USDC 용 우선 정렬).
#[tauri::command]
pub(crate) async fn discover_vault_spending_limits(
    multisig: String,
    expected_chain_id: u64,
) -> Result<Vec<DiscoveredSpendingLimit>, String> {
    let ms_str = multisig.trim().to_string();
    let ms_pk = parse_pubkey(&ms_str).ok_or_else(|| {
        ts!("올바른 Squads 멀티시그 주소가 아닙니다", "That isn't a valid Squads multisig address").to_string()
    })?;
    if active_chain().chain_id != expected_chain_id {
        return Err(ts!("네트워크가 바뀌었습니다. 다시 시도하십시오.", "The network changed. Try again.").into());
    }
    let active_wallet = active_account().map(|a| a.address)?;
    let active_pk = parse_pubkey(&active_wallet).ok_or("bad active wallet")?;
    with_pinned_chain(expected_chain_id, async move {
        let chain = active_chain();
        let usdc_mint_pk = parse_pubkey(chain.usdc_mint).expect("상수");
        let rpc = effective_rpc();
        let c = client()?;
        assert_cluster(&c, &rpc, chain.genesis_hash).await?;
        let _ms = fetch_multisig(&c, &rpc, &ms_str).await?;
        let (found, now) = tokio::join!(
            discover_spending_limits(&c, &rpc, &ms_str),
            fetch_cluster_unix_time(&c, &rpc),
        );
        let found = found?;
        let mut out: Vec<DiscoveredSpendingLimit> = found
            .into_iter()
            .filter_map(|(addr, sl)| {
                let (v_pk, _) = vault_pda(&ms_pk, sl.vault_index)?;
                let mint_ok = sl.mint == usdc_mint_pk;
                let eff = sl.effective_remaining(now);
                Some(DiscoveredSpendingLimit {
                    address: addr,
                    vault: encode_pubkey(&v_pk),
                    vault_index: sl.vault_index,
                    limit_usdc: if mint_ok { solana::format_units(sl.amount, chain.usdc_decimals) } else { sl.mint_str() },
                    remaining_usdc: if mint_ok { solana::format_units(eff, chain.usdc_decimals) } else { String::new() },
                    period: sl.period.as_str().into(),
                    member_authorized: sl.allows_member(&active_pk),
                    destination_allowed: sl.allows_destination(&active_pk),
                    mint_matches_usdc: mint_ok,
                })
            })
            .collect();
        out.sort_by_key(|x| (!(x.mint_matches_usdc && x.member_authorized && x.destination_allowed), !x.mint_matches_usdc));
        out.truncate(64);
        Ok(out)
    })
    .await
}

/// 기존 Squads v4 멀티시그와 USDC 지출 한도를 온체인 검증 후 활성 체인·계정에 연결한다.
#[tauri::command]
pub(crate) async fn connect_vault(
    multisig: String,
    spending_limit: String,
    label: Option<String>,
    expected_chain_id: u64,
    expected_wallet: String,
) -> Result<VaultStatusView, String> {
    let ms_str = multisig.trim().to_string();
    let sl_str = spending_limit.trim().to_string();
    let ms_pk = parse_pubkey(&ms_str).ok_or_else(|| {
        ts!("올바른 Squads 멀티시그 주소가 아닙니다", "That isn't a valid Squads multisig address").to_string()
    })?;
    if parse_pubkey(&sl_str).is_none() {
        return Err(ts!("올바른 지출 한도(SpendingLimit) 주소가 아닙니다", "That isn't a valid SpendingLimit address").into());
    }
    let _guard = exec::VAULT_LOCK.lock().await;
    if active_chain().chain_id != expected_chain_id {
        return Err(ts!("네트워크가 바뀌었습니다. 다시 시도하십시오.", "The network changed. Try again.").into());
    }
    let acct = active_account()?;
    let active_wallet = acct.address;
    check_expected_wallet(&expected_wallet, &active_wallet)?;
    let active_pk = parse_pubkey(&active_wallet).ok_or("bad active wallet")?;
    with_pinned_chain(expected_chain_id, with_pinned_account(acct.index, async move {
        let chain = active_chain();
        let usdc_mint_pk = parse_pubkey(chain.usdc_mint).expect("상수");
        let rpc = effective_rpc();
        let c = client()?;
        assert_cluster(&c, &rpc, chain.genesis_hash).await?;
        let _ms = fetch_multisig(&c, &rpc, &ms_str).await?;
        let sl = fetch_spending_limit(&c, &rpc, &ms_pk, &sl_str).await?;
        if sl.mint != usdc_mint_pk {
            return Err(ts!("이 지출 한도는 활성 네트워크의 USDC 용이 아닙니다", "That spending limit is not for this network's USDC mint").into());
        }
        if !sl.allows_member(&active_pk) {
            return Err(tf!(
                "현재 부두 지갑({})이 이 지출 한도의 서명자(member)로 등록되어 있지 않습니다",
                "Your active Budu wallet ({}) is not registered as a member of this spending limit",
                active_wallet
            ));
        }
        if !sl.allows_destination(&active_pk) {
            return Err(ts!("이 지출 한도의 허용 수취 주소에 현재 부두 지갑이 포함되어 있지 않습니다", "This spending limit's allowed destinations don't include your active Budu wallet").into());
        }
        let (vault_pk, _) = vault_pda(&ms_pk, sl.vault_index).ok_or("vault PDA")?;
        let cfg = VaultConfig {
            multisig: ms_str,
            spending_limit: sl_str,
            vault: encode_pubkey(&vault_pk),
            vault_index: sl.vault_index,
            label: clean_label(label.as_deref().unwrap_or("")),
            chain_id: chain.chain_id,
        };
        // 전체 상태 조회를 먼저 끝낸 뒤에만 설정 파일을 기록한다(조회 타임아웃 시 디스크가 먼저 바뀌는 어긋남 차단).
        let view = fetch_status_for(&c, &rpc, &cfg, &active_wallet).await?;
        write_config(&cfg)?;
        Ok(view)
    }))
    .await
}

/// 활성 체인·계정의 금고 연결을 해제한다(비즈니스 모드 자체는 유지). 화면이 본 체인·계정·금고와 일치할 때만 지운다.
#[tauri::command]
pub(crate) async fn disconnect_vault(
    expected_chain_id: u64,
    expected_multisig: String,
    expected_spending_limit: String,
    expected_wallet: String,
) -> Result<(), String> {
    let _guard = exec::VAULT_LOCK.lock().await;
    if active_chain().chain_id != expected_chain_id {
        return Err(ts!("네트워크가 바뀌었습니다. 다시 확인해 주십시오.", "The network changed. Please refresh.").into());
    }
    let acct = active_account()?;
    check_expected_wallet(&expected_wallet, &acct.address)?;
    with_pinned_chain(expected_chain_id, with_pinned_account(acct.index, async move {
        if let Some(cfg) = read_config() {
            if cfg.multisig != expected_multisig.trim() || cfg.spending_limit != expected_spending_limit.trim() {
                return Err(ts!("연결된 금고가 이미 바뀌었습니다. 다시 확인해 주십시오.", "The connected vault has changed. Please refresh.").into());
            }
        }
        remove_config()
    }))
    .await
}

/// 활성 체인·계정의 금고 표시 이름을 수정한다.
#[tauri::command]
pub(crate) async fn rename_vault(
    label: String,
    expected_chain_id: u64,
    expected_multisig: String,
    expected_spending_limit: String,
    expected_wallet: String,
) -> Result<VaultConfig, String> {
    let _guard = exec::VAULT_LOCK.lock().await;
    if active_chain().chain_id != expected_chain_id {
        return Err(ts!("네트워크가 바뀌었습니다. 다시 확인해 주십시오.", "The network changed. Please refresh.").into());
    }
    let acct = active_account()?;
    check_expected_wallet(&expected_wallet, &acct.address)?;
    with_pinned_chain(expected_chain_id, with_pinned_account(acct.index, async move {
        rename_config(&label, expected_chain_id, &expected_multisig, &expected_spending_limit)
    }))
    .await
}

/// 최근 금고 충전 기록을 읽는다.
#[tauri::command]
pub(crate) fn get_vault_topups() -> Vec<VaultTopupRecord> {
    read_topups()
}

/// 미확정 금고 충전 기록의 체인 결말을 확인한다.
#[tauri::command]
pub(crate) async fn check_vault_topups() -> bool {
    with_pinned_chain(active_chain().chain_id, with_pinned_account(active_account_index(), reconcile_topups())).await
}

/// 연결된 Squads v4 금고에서 지출 한도를 사용해 활성 부두 지갑으로 USDC 를 충전한다.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn topup_from_vault(
    password: String,
    amount: String,
    expected_chain_id: u64,
    expected_to: String,
    expected_multisig: String,
    expected_spending_limit: String,
    intent_id: Option<String>,
    allow_create_ata: Option<bool>,
    max_sol_need: Option<u64>,
) -> Result<VaultTopupResult, String> {
    exec::topup_from_vault_impl(
        password, amount, expected_chain_id, expected_to, expected_multisig,
        expected_spending_limit, intent_id, allow_create_ata, max_sol_need,
    )
    .await
}

/// 데브넷 전용: Squads v4 테스트 금고 + 일일 USDC 지출 한도를 한 번에 만들고 연결한다.
#[tauri::command]
pub(crate) async fn create_devnet_vault(
    password: String,
    daily_limit_usdc: String,
    label: Option<String>,
    expected_chain_id: u64,
    expected_from: String,
) -> Result<VaultCreateResult, String> {
    create::create_devnet_vault_impl(password, daily_limit_usdc, label, expected_chain_id, expected_from).await
}

#[cfg(test)]
mod tests;
