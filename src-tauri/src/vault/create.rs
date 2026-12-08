// Squads v4 데브넷 테스트 금고 즉시 생성(`create_devnet_vault_impl`).
// 메인넷은 실제 회사 자금 보호를 위해 Squads 공식 앱(다중 서명자·하드웨어 지갑)에서 만든 금고를 연결하도록 강제한다.

use serde::Serialize;
use serde_json::json;
use zeroize::Zeroizing;

use super::build::*;
use super::exec::{app_lock_msg, check_sol_budget, lock_msg, VAULT_LOCK};
use super::protocol::*;
use super::rpc::*;
use super::settle::{send_and_poll, SigStatus};
use super::store::*;
use super::{clean_label, fetch_status_for, VaultStatusView};
use crate::chain::{active_chain, with_pinned_chain};
use crate::i18n::{tf, ts};
use crate::keys::SolKeypair;
use crate::lock::read_lock;
use crate::policy;
use crate::send::{parse_usdc, FEE_LAMPORTS};
use crate::settings::{effective_rpc, redact_urls};
use crate::solana::{self, encode_pubkey, parse_pubkey, rpc_call};
use crate::wallet::{active_account_index, unlock_signer_keep, with_pinned_account};

#[derive(Serialize)]
pub(crate) struct VaultCreateResult {
    pub(crate) signature: String,
    pub(crate) status: String,
    pub(crate) config: VaultConfig,
    pub(crate) view: Option<VaultStatusView>,
}

pub(super) async fn create_devnet_vault_impl(
    password: String,
    daily_limit_usdc: String,
    label: Option<String>,
    expected_chain_id: u64,
    expected_from: String,
) -> Result<VaultCreateResult, String> {
    let password = Zeroizing::new(password);
    if expected_chain_id != policy::SOLANA_DEVNET_ID {
        return Err(ts!(
            "테스트 금고 즉시 생성은 데브넷에서만 지원합니다. 메인넷은 Squads 에서 만든 회사 금고 주소를 연결해 주십시오.",
            "Quick vault creation is only available on Devnet. On Mainnet, connect an existing Squads multisig vault."
        )
        .into());
    }
    let lock_gen = crate::lock::lock_generation();
    if read_lock() {
        return Err(lock_msg());
    }
    if !crate::store::app_lock_held() {
        return Err(app_lock_msg());
    }
    let _fin = crate::updater::try_enter_finance()?;
    let _guard = VAULT_LOCK.lock().await;
    if active_chain().chain_id != policy::SOLANA_DEVNET_ID {
        return Err(ts!(
            "현재 네트워크가 데브넷이 아닙니다. 설정 → 네트워크에서 데브넷으로 바꾼 뒤 시도하십시오.",
            "Switch to Devnet in Settings → Network first."
        )
        .into());
    }
    with_pinned_chain(
        policy::SOLANA_DEVNET_ID,
        with_pinned_account(active_account_index(), async move {
            create_devnet_inner(&password, &daily_limit_usdc, label, expected_from.trim(), lock_gen).await
        }),
    )
    .await
}

async fn create_devnet_inner(
    password: &str,
    daily_limit_usdc: &str,
    label: Option<String>,
    expected_from: &str,
    lock_gen: u64,
) -> Result<VaultCreateResult, String> {
    let chain = active_chain();
    let limit_units = parse_usdc(daily_limit_usdc, chain.usdc_decimals)?;
    let (signer, _phrase) = unlock_signer_keep(password)?;
    let owner = signer.address();
    if owner != expected_from {
        return Err(ts!(
            "화면을 연 뒤 계정이 바뀌었습니다. 다시 시도하십시오.",
            "The active account changed. Please try again."
        )
        .into());
    }
    let rpc = effective_rpc();
    let c = client()?;
    assert_cluster(&c, &rpc, chain.genesis_hash).await?;

    let (pc, rent_ms, rent_sl, rent_ata, rent_sys, sol_val) = tokio::try_join!(
        fetch_program_config(&c, &rpc),
        fetch_rent_for(&c, &rpc, multisig_account_space(1)),
        fetch_rent_for(&c, &rpc, spending_limit_account_space(1, 1)),
        fetch_rent_for(&c, &rpc, 165),
        fetch_rent_for(&c, &rpc, 0),
        async {
            rpc_call(&c, &rpc, "getBalance", json!([owner, {"commitment": "confirmed"}]))
                .await
                .map_err(|e| redact_urls(&e.to_string()))
        },
    )?;
    let my_sol = sol_val
        .pointer("/value")
        .and_then(|v| v.as_u64())
        .ok_or("getBalance format")?;
    let total_need = pc
        .multisig_creation_fee
        .saturating_add(rent_ms)
        .saturating_add(rent_sl)
        .saturating_add(rent_ata)
        .saturating_add(FEE_LAMPORTS * 2);
    check_sol_budget(
        my_sol,
        total_need,
        rent_sys,
        "데브넷 금고 생성에",
        "Creating a Devnet vault",
    )?;

    let create_kp = SolKeypair::generate_ephemeral();
    let mut sl_create_key = [0u8; 32];
    {
        use aes_gcm::aead::rand_core::RngCore;
        aes_gcm::aead::OsRng.fill_bytes(&mut sl_create_key);
    }
    let latest = solana::fetch_latest_blockhash(&c, &rpc, chain.genesis_hash)
        .await
        .map_err(|e| redact_urls(&e))?;
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        return Err(lock_msg());
    }

    let creator_pk = signer.public_key();
    let create_pk = create_kp.public_key();
    let usdc_mint = parse_pubkey(chain.usdc_mint).expect("상수");
    let params = CreateDevnetVaultParams {
        creator: creator_pk,
        create_key: create_pk,
        sl_create_key,
        treasury: pc.treasury,
        usdc_mint,
        daily_limit_units: limit_units,
        period: Period::Day,
        blockhash: latest.blockhash,
    };
    let (tx, sig) = sign_create_devnet_vault(&signer, &create_kp, &params).map_err(|e| {
        tf!(
            "금고 생성 트랜잭션 자체 검증에 실패했습니다 ({e})",
            "Vault creation transaction failed self-check ({e})"
        )
    })?;
    let signature = bs58::encode(sig).into_string();
    let (ms_pk, _) = multisig_pda(&create_pk).ok_or("multisig PDA")?;
    let (vault_pk, _) = vault_pda(&ms_pk, 0).ok_or("vault PDA")?;
    let (sl_pk, _) = spending_limit_pda(&ms_pk, &sl_create_key).ok_or("spending_limit PDA")?;
    let cfg = VaultConfig {
        multisig: encode_pubkey(&ms_pk),
        spending_limit: encode_pubkey(&sl_pk),
        vault: encode_pubkey(&vault_pk),
        vault_index: 0,
        label: clean_label(label.as_deref().unwrap_or("")),
        chain_id: chain.chain_id,
    };

    let st = send_and_poll(&c, &rpc, &tx, &signature).await.map_err(|why| {
        tf!(
            "데브넷 금고 생성이 거절됐습니다 ({why})",
            "Devnet vault creation was refused ({why})"
        )
    })?;
    let status = match st {
        SigStatus::FinalizedOk | SigStatus::ConfirmedOk => "confirmed",
        SigStatus::FinalizedFailed => {
            return Err(ts!(
                "데브넷 금고 생성 트랜잭션이 체인에서 실패했습니다",
                "Devnet vault creation failed on-chain"
            )
            .into());
        }
        _ => "sending",
    };
    if status == "confirmed" {
        write_config(&cfg)?;
    }
    let view = if status == "confirmed" {
        fetch_status_for(&c, &rpc, &cfg, &owner).await.ok()
    } else {
        None
    };
    Ok(VaultCreateResult {
        signature,
        status: status.into(),
        config: cfg,
        view,
    })
}
