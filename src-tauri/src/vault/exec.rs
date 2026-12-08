// Squads v4 온체인 실행 — 금고에서 부두 지갑으로 USDC 충전(`topup_from_vault_impl`).

use serde::Serialize;
use serde_json::json;
use zeroize::Zeroizing;

use super::build::*;
use super::protocol::*;
use super::rpc::*;
use super::settle::{check_topup_dedup, send_and_poll, SigStatus};
use super::store::*;
use crate::chain::{active_chain, with_pinned_chain};
use crate::i18n::{tf, ts};
use crate::lock::read_lock;
use crate::send::{parse_usdc, FEE_LAMPORTS};
use crate::settings::{effective_rpc, redact_urls};
use crate::solana::{self, encode_pubkey, parse_pubkey, rpc_call};
use crate::store::now_secs;
use crate::wallet::{active_account_index, unlock_signer_keep, with_pinned_account};

pub(super) static VAULT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Serialize)]
pub(crate) struct VaultTopupResult {
    pub(crate) signature: String,
    pub(crate) status: String,
}

pub(super) fn lock_msg() -> String {
    ts!(
        "긴급 잠금이 켜져 있어 실행하지 않았습니다. 해제 후 다시 시도하십시오.",
        "Emergency lock is on, so nothing was executed. Turn it off and try again."
    )
    .into()
}

pub(super) fn app_lock_msg() -> String {
    ts!(
        "다른 Budu 가 같은 지갑을 쓰고 있지 않은지 확인하지 못해 실행을 막았습니다. ~/.budu/app.lock 권한을 확인하고 앱을 다시 시작해 주십시오.",
        "Blocked because Budu couldn't confirm it's the only copy using this wallet. Check ~/.budu/app.lock permissions, then restart the app."
    )
    .into()
}

pub(super) fn check_sol_budget(
    sol: u64,
    need: u64,
    rent_sys: u64,
    context_ko: &str,
    context_en: &str,
) -> Result<(), String> {
    if need > sol {
        let need_s = solana::format_units(need, 9);
        let have_s = solana::format_units(sol, 9);
        return Err(tf!(
            "{context_ko} SOL 이 모자랍니다 — {need_s} SOL 이 필요한데 {have_s} SOL 이 있습니다",
            "{context_en} needs {need_s} SOL, and you have {have_s} SOL"
        ));
    }
    let rest = sol - need;
    if rest != 0 && rest < rent_sys {
        let min = solana::format_units(need.saturating_add(rent_sys), 9);
        return Err(tf!(
            "실행 후 남는 SOL 이 너무 적습니다 — 최소 {min} SOL 이 필요합니다",
            "That would leave too little SOL — you need at least {min} SOL"
        ));
    }
    Ok(())
}

/// 연결된 Squads v4 금고에서 지출 한도(SpendingLimit)를 사용해 활성 부두 지갑으로 USDC 를 충전한다.
#[allow(clippy::too_many_arguments)]
pub(super) async fn topup_from_vault_impl(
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
    let password = Zeroizing::new(password);
    let lock_gen = crate::lock::lock_generation();
    if read_lock() {
        return Err(lock_msg());
    }
    if !crate::store::app_lock_held() {
        return Err(app_lock_msg());
    }
    let _fin = crate::updater::try_enter_finance()?;
    let _guard = VAULT_LOCK.lock().await;
    if active_chain().chain_id != expected_chain_id {
        return Err(ts!(
            "충전 화면을 연 뒤 네트워크 설정이 바뀌었습니다. 충전하지 않았습니다 — 화면을 다시 여십시오.",
            "The network changed after you opened this sheet. Nothing was executed — reopen it."
        )
        .into());
    }
    with_pinned_chain(
        expected_chain_id,
        with_pinned_account(active_account_index(), async move {
            topup_inner(
                &password,
                &amount,
                expected_to.trim(),
                expected_multisig.trim(),
                expected_spending_limit.trim(),
                intent_id.as_deref().unwrap_or("").trim(),
                allow_create_ata.unwrap_or(false),
                max_sol_need,
                lock_gen,
            )
            .await
        }),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn topup_inner(
    password: &str,
    amount: &str,
    expected_to: &str,
    expected_multisig: &str,
    expected_spending_limit: &str,
    intent_id: &str,
    allow_create_ata: bool,
    max_sol_need: Option<u64>,
    lock_gen: u64,
) -> Result<VaultTopupResult, String> {
    let chain = active_chain();
    let units = parse_usdc(amount, chain.usdc_decimals)?;
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        return Err(lock_msg());
    }
    let Some(cfg) = read_config() else {
        return Err(ts!("연결된 회사 금고가 없습니다", "No company vault is connected").into());
    };
    if cfg.multisig != expected_multisig || cfg.spending_limit != expected_spending_limit {
        return Err(ts!(
            "화면을 연 뒤 연결된 금고가 바뀌었습니다. 화면을 다시 여십시오.",
            "The connected vault changed after you opened this sheet. Reopen it."
        )
        .into());
    }
    if let Some((signature, status)) = check_topup_dedup(&cfg, expected_to, units, intent_id).await? {
        return Ok(VaultTopupResult { signature, status });
    }

    let (signer, _phrase) = unlock_signer_keep(password)?;
    let owner = signer.address();
    if owner != expected_to {
        return Err(ts!(
            "화면을 연 뒤 계정이 바뀌었습니다. 충전하지 않았습니다 — 화면을 다시 여십시오.",
            "The active account changed after you opened this sheet. Reopen it."
        )
        .into());
    }
    let owner_pk = signer.public_key();
    let ms_pk = parse_pubkey(&cfg.multisig).ok_or("bad multisig")?;
    let sl_pk = parse_pubkey(&cfg.spending_limit).ok_or("bad spending_limit")?;
    let mint_pk = parse_pubkey(chain.usdc_mint).expect("상수");

    let rpc = effective_rpc();
    let c = client()?;
    assert_cluster(&c, &rpc, chain.genesis_hash).await?;

    let (ms, sl, rent_sys, rent_ata, ata_exists, my_sol_val, cluster_now) = tokio::try_join!(
        fetch_multisig(&c, &rpc, &cfg.multisig),
        fetch_spending_limit(&c, &rpc, &ms_pk, &cfg.spending_limit),
        fetch_rent_for(&c, &rpc, 0),
        fetch_rent_for(&c, &rpc, 165),
        token_account_exists_safe(&c, &rpc, chain.genesis_hash, &owner, chain.usdc_mint, chain.usdc_decimals),
        async {
            rpc_call(&c, &rpc, "getBalance", json!([owner, {"commitment": "confirmed"}]))
                .await
                .map_err(|e| redact_urls(&e.to_string()))
        },
        async { Ok::<Option<i64>, String>(fetch_cluster_unix_time(&c, &rpc).await) },
    )?;
    let _ = ms;
    if sl.mint != mint_pk {
        return Err(ts!("이 지출 한도는 USDC 용이 아닙니다", "This spending limit is not for USDC").into());
    }
    if !sl.allows_member(&owner_pk) {
        return Err(ts!(
            "현재 부두 지갑이 이 금고의 지출 한도 서명자로 등록되어 있지 않습니다",
            "This Budu wallet is not an authorized member of this spending limit"
        )
        .into());
    }
    if !sl.allows_destination(&owner_pk) {
        return Err(ts!(
            "이 지출 한도는 현재 부두 지갑 주소로의 충전을 허용하지 않습니다",
            "This spending limit doesn't allow transfers to this Budu wallet"
        )
        .into());
    }
    let (vault_pk, _) = vault_pda(&ms_pk, sl.vault_index).ok_or("vault PDA")?;
    let vault_addr = encode_pubkey(&vault_pk);
    if vault_addr != cfg.vault {
        return Err(ts!("금고 주소가 지출 한도와 어긋납니다", "Vault address mismatch").into());
    }

    let vault_bal = solana::fetch_balances(
        &c,
        &solana::BalanceQuery {
            rpc_url: &rpc,
            owner: &vault_addr,
            usdc_mint: chain.usdc_mint,
            usdc_decimals: chain.usdc_decimals,
            genesis_hash: chain.genesis_hash,
        },
    )
    .await
    .map_err(|e| crate::balance::describe(e, chain.genesis_hash))?;

    if units > vault_bal.usdc_units {
        let have = solana::format_units(vault_bal.usdc_units, chain.usdc_decimals);
        let want = solana::format_units(units, chain.usdc_decimals);
        return Err(tf!(
            "금고 USDC 잔액이 모자랍니다 — {want} USDC 를 충전하려는데 금고에 {have} USDC 가 있습니다",
            "Not enough USDC in the vault — requested {want} USDC, vault has {have} USDC"
        ));
    }
    let eff_rem = sl.effective_remaining(cluster_now);
    if units > eff_rem {
        let rem = solana::format_units(eff_rem, chain.usdc_decimals);
        let want = solana::format_units(units, chain.usdc_decimals);
        return Err(tf!(
            "온체인 지출 한도가 모자랍니다 — {want} USDC 를 요청했는데 남은 한도가 {rem} USDC 입니다",
            "Exceeds the on-chain spending limit — requested {want} USDC, remaining limit is {rem} USDC"
        ));
    }
    if !ata_exists && !allow_create_ata {
        return Err(ts!(
            "부두 지갑에 USDC 계좌가 없어 계좌 생성 비용(SOL)이 추가로 필요합니다. 화면을 다시 열어 수수료를 확인하십시오.",
            "This wallet has no USDC account yet, so opening one requires extra SOL rent. Reopen the sheet to review the fee."
        )
        .into());
    }
    let sol_need = FEE_LAMPORTS + if ata_exists { 0 } else { rent_ata };
    if let Some(max_need) = max_sol_need {
        if sol_need > max_need {
            return Err(ts!(
                "확인 화면에서 본 수수료보다 실제 비용이 커져 충전하지 않았습니다 — 화면을 다시 여십시오.",
                "Required SOL fee rose above the quoted amount — reopen the sheet to review."
            )
            .into());
        }
    }
    let my_sol = my_sol_val
        .pointer("/value")
        .and_then(|v| v.as_u64())
        .ok_or("getBalance format")?;
    check_sol_budget(my_sol, sol_need, rent_sys, "금고 충전 수수료로", "Vault top-up")?;

    let latest = solana::fetch_latest_blockhash(&c, &rpc, chain.genesis_hash)
        .await
        .map_err(|e| redact_urls(&e))?;
    if latest.slot == 0 || latest.last_valid_block_height == 0 {
        return Err(ts!("블록해시 슬롯·만료 높이 누락", "Missing blockhash slot or expiry").into());
    }
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        return Err(lock_msg());
    }

    let params = TopupTxParams {
        multisig: ms_pk,
        spending_limit: sl_pk,
        vault: vault_pk,
        member_and_dest: owner_pk,
        mint: mint_pk,
        decimals: chain.usdc_decimals,
        units,
        create_dest_ata: !ata_exists,
        blockhash: latest.blockhash,
    };
    let msg = build_spending_limit_use_message(&params)
        .and_then(|m| verify_spending_limit_use_message(&m, &params).map(|()| m))
        .map_err(|e| {
            tf!(
                "충전 트랜잭션 자체 검증에 실패해 서명하지 않았습니다 ({e})",
                "The top-up transaction failed its self-check, so nothing was signed ({e})"
            )
        })?;
    crate::simulate::verify_vault_topup_before_sign(&c, &rpc, chain, &msg, &params, sol_need).await?;
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        return Err(lock_msg());
    }
    let (tx, sig) = crate::send::sign_message(&signer, msg).map_err(|e| {
        tf!(
            "충전 트랜잭션 서명에 실패했습니다 ({e})",
            "Failed to sign the top-up transaction ({e})"
        )
    })?;
    let signature = bs58::encode(sig).into_string();

    let pre_err: Option<String> = {
        let _gate = crate::lock::lock_gate();
        if read_lock() || crate::lock::lock_generation() != lock_gen {
            Some(lock_msg())
        } else {
            match prepend_topup(VaultTopupRecord {
                ts: now_secs(),
                vault: vault_addr,
                to: owner,
                units,
                units_str: units.to_string(),
                signature: signature.clone(),
                status: "sending".into(),
                detail: String::new(),
                valid_until: latest.last_valid_block_height,
                slot: Some(latest.slot),
                intent_id: intent_id.to_string(),
                multisig: cfg.multisig.clone(),
                spending_limit: cfg.spending_limit.clone(),
                finalized: false,
                chain_id: chain.chain_id,
            }) {
                Ok(()) => None,
                Err(in_place) => {
                    let msg = String::from(ts!(
                        "충전 기록을 저장하지 못해 실행하지 않았습니다 — 디스크 공간을 확인하십시오.",
                        "Couldn't save the top-up record, so nothing was sent — check disk space."
                    ));
                    if in_place {
                        let _ = update_topup(&signature, "failed", &msg, true);
                    }
                    Some(msg)
                }
            }
        }
    };
    if let Some(msg) = pre_err {
        return Err(msg);
    }
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        let _ = update_topup(&signature, "failed", &lock_msg(), true);
        return Err(lock_msg());
    }

    match send_and_poll(&c, &rpc, &tx, &signature).await {
        Err(why) => {
            let _ = update_topup(&signature, "failed", &why, true);
            Err(tf!(
                "네트워크가 금고 충전을 거절했습니다. 아무것도 움직이지 않았습니다 ({why})",
                "The network refused the vault top-up. Nothing moved ({why})"
            ))
        }
        Ok(st) => {
            let (status, fin) = match st {
                SigStatus::FinalizedOk => ("confirmed", true),
                SigStatus::ConfirmedOk => ("confirmed", false),
                SigStatus::FinalizedFailed => ("failed", true),
                _ => ("sending", false),
            };
            let _ = update_topup(&signature, status, "", fin);
            Ok(VaultTopupResult {
                signature,
                status: status.into(),
            })
        }
    }
}
