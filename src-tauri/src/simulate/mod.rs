// 서명 전 트랜잭션 시뮬레이션(simulateTransaction) — 잔액 변화 검증 및 서명 전 차단.
//
// 원칙: «조립 → 자체 검증 → 시뮬레이션 검증 → 서명».
// 서명 키로 서명하기 전에 미서명 트랜잭션(`sigVerify: false`)을 RPC 로 시뮬레이션해
// 온체인 오류 여부와 추적 계정의 실제 잔액 변화가 승인 조건과 일치하는지 확인한다.

use serde::Serialize;

use crate::chain::ChainConfig;
use crate::i18n::{tf, ts};
use crate::send::TokenTransfer;
use crate::settings::redact_urls;
use crate::solana::{
    associated_token_address, associated_token_address_for_program, encode_pubkey,
    simulate_tx_with_deltas, AccountWatch, WatchKind, TOKEN_PROGRAM_ID,
};
use crate::svm_x402::PayTerms;
use crate::vault::build::TopupTxParams;

mod eval;
pub(crate) mod preview;
pub(crate) use eval::{
    evaluate_sol_send_sim, evaluate_token_send_sim, evaluate_vault_topup_sim, evaluate_x402_sim,
};

/// 화면에 표시하는 시뮬레이션 예상 잔액 변화 1줄.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct SimBalanceChange {
    /// "self" | "vault" | "recipient" | "seller"
    pub(crate) role: String,
    pub(crate) symbol: String,
    /// 부호 있는 표시 문자열(예: "-0.01", "+1", "-0.000005").
    pub(crate) delta: String,
    pub(crate) raw_delta: String,
    pub(crate) decimals: u8,
}

/// 프런트 시뮬레이션 미리보기 및 백엔드 검증 결과.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct SimPreview {
    /// "ok" | "failed" | "mismatch" | "unavailable"
    pub(crate) status: String,
    pub(crate) changes: Vec<SimBalanceChange>,
    pub(crate) units_consumed: Option<u64>,
    pub(crate) error: Option<String>,
}

impl SimPreview {
    pub(crate) fn ok(changes: Vec<SimBalanceChange>, units_consumed: Option<u64>) -> Self {
        Self {
            status: "ok".into(),
            changes,
            units_consumed,
            error: None,
        }
    }

    pub(crate) fn failed(error: String, units_consumed: Option<u64>) -> Self {
        Self {
            status: "failed".into(),
            changes: Vec::new(),
            units_consumed,
            error: Some(error),
        }
    }

    pub(crate) fn mismatch(
        changes: Vec<SimBalanceChange>,
        error: String,
        units_consumed: Option<u64>,
    ) -> Self {
        Self {
            status: "mismatch".into(),
            changes,
            units_consumed,
            error: Some(error),
        }
    }

    pub(crate) fn unavailable(error: String) -> Self {
        Self {
            status: "unavailable".into(),
            changes: Vec::new(),
            units_consumed: None,
            error: Some(error),
        }
    }

    /// 서명 직전 강제 검증용: `ok` 가 아니면 서명을 막는다.
    pub(crate) fn into_sign_guard(self) -> Result<(), String> {
        if self.status == "ok" {
            Ok(())
        } else {
            Err(self.error.unwrap_or_else(|| {
                ts!(
                    "트랜잭션 시뮬레이션 검증에 실패해 서명하지 않았습니다.",
                    "Transaction simulation check failed, so nothing was signed."
                )
                .into()
            }))
        }
    }
}

/// 미서명 트랜잭션 바이트 조립(`[compact_u16(num_sigs), 0x00 * 64 * num_sigs, msg]`).
/// 서명 키 없이 `simulateTransaction(sigVerify: false)` 에 넘긴다.
pub(crate) fn pack_unsigned_tx(num_sigs: usize, msg: &[u8]) -> Vec<u8> {
    let mut tx = Vec::with_capacity(1 + 64 * num_sigs + msg.len());
    crate::send::push_compact_u16(&mut tx, num_sigs);
    for _ in 0..num_sigs {
        tx.extend_from_slice(&[0u8; 64]);
    }
    tx.extend_from_slice(msg);
    tx
}

fn rpc_err_msg(err: &str) -> String {
    let clean = redact_urls(err);
    tf!(
        "트랜잭션 시뮬레이션에 실패해 서명하지 않았습니다 ({clean})",
        "Couldn't simulate the transaction, so nothing was signed ({clean})"
    )
}

// ── RPC 시뮬레이션 실행기 (미리보기 + 서명 직전 강제 공용) ─────────────────────────────────

fn sim_rpc_err_to_preview(e: crate::solana::RpcError) -> SimPreview {
    let msg = rpc_err_msg(&e.to_string());
    if matches!(&e, crate::solana::RpcError::Shape(s) if s.contains("token account")) {
        SimPreview::mismatch(Vec::new(), msg, None)
    } else {
        SimPreview::unavailable(msg)
    }
}

pub(crate) async fn run_x402_sim(
    client: &reqwest::Client,
    rpc: &str,
    chain: ChainConfig,
    msg: &[u8],
    pay: &PayTerms,
    replace_blockhash: bool,
) -> SimPreview {
    let owner_addr = encode_pubkey(&pay.owner);
    let pay_to_addr = encode_pubkey(&pay.pay_to);
    let mint_addr = encode_pubkey(&pay.mint);
    let (Some(owner_ata), Some(seller_ata)) = (
        associated_token_address(&owner_addr, &mint_addr),
        associated_token_address(&pay_to_addr, &mint_addr),
    ) else {
        return SimPreview::unavailable("ATA 파생 실패".into());
    };
    let watches = vec![
        AccountWatch { address: owner_addr, kind: WatchKind::NativeSol },
        AccountWatch {
            address: owner_ata,
            kind: WatchKind::Token { mint: pay.mint, owner: pay.owner, token_program: TOKEN_PROGRAM_ID.into(), allow_missing_pre: false },
        },
        AccountWatch {
            address: seller_ata,
            kind: WatchKind::Token { mint: pay.mint, owner: pay.pay_to, token_program: TOKEN_PROGRAM_ID.into(), allow_missing_pre: false },
        },
    ];
    let unsigned_tx = pack_unsigned_tx(2, msg);
    match simulate_tx_with_deltas(client, rpc, chain.genesis_hash, &unsigned_tx, &watches, replace_blockhash).await {
        Ok(out) => evaluate_x402_sim(&out, pay.amount, pay.decimals),
        Err(e) => sim_rpc_err_to_preview(e),
    }
}

pub(crate) async fn run_vault_topup_sim(
    client: &reqwest::Client,
    rpc: &str,
    chain: ChainConfig,
    msg: &[u8],
    p: &TopupTxParams,
    max_sol_debit: u64,
    replace_blockhash: bool,
) -> SimPreview {
    let member_addr = encode_pubkey(&p.member_and_dest);
    let vault_addr = encode_pubkey(&p.vault);
    let mint_addr = encode_pubkey(&p.mint);
    let (Some(vault_ata), Some(dest_ata)) = (
        associated_token_address(&vault_addr, &mint_addr),
        associated_token_address(&member_addr, &mint_addr),
    ) else {
        return SimPreview::unavailable("ATA 파생 실패".into());
    };
    let watches = vec![
        AccountWatch { address: member_addr, kind: WatchKind::NativeSol },
        AccountWatch {
            address: vault_ata,
            kind: WatchKind::Token { mint: p.mint, owner: p.vault, token_program: TOKEN_PROGRAM_ID.into(), allow_missing_pre: false },
        },
        AccountWatch {
            address: dest_ata,
            kind: WatchKind::Token { mint: p.mint, owner: p.member_and_dest, token_program: TOKEN_PROGRAM_ID.into(), allow_missing_pre: p.create_dest_ata },
        },
    ];
    let unsigned_tx = pack_unsigned_tx(1, msg);
    match simulate_tx_with_deltas(client, rpc, chain.genesis_hash, &unsigned_tx, &watches, replace_blockhash).await {
        Ok(out) => evaluate_vault_topup_sim(&out, p.units, p.decimals, max_sol_debit),
        Err(e) => sim_rpc_err_to_preview(e),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_sol_send_sim(
    client: &reqwest::Client,
    rpc: &str,
    chain: ChainConfig,
    msg: &[u8],
    from: &[u8; 32],
    to: &[u8; 32],
    units: u64,
    max_fee: u64,
    replace_blockhash: bool,
) -> SimPreview {
    let watches = vec![
        AccountWatch { address: encode_pubkey(from), kind: WatchKind::NativeSol },
        AccountWatch { address: encode_pubkey(to), kind: WatchKind::NativeSol },
    ];
    let unsigned_tx = pack_unsigned_tx(1, msg);
    match simulate_tx_with_deltas(client, rpc, chain.genesis_hash, &unsigned_tx, &watches, replace_blockhash).await {
        Ok(out) => evaluate_sol_send_sim(&out, units, max_fee),
        Err(e) => sim_rpc_err_to_preview(e),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_token_send_sim(
    client: &reqwest::Client,
    rpc: &str,
    chain: ChainConfig,
    msg: &[u8],
    tt: &TokenTransfer<'_>,
    symbol: &str,
    allow_create_ata: bool,
    max_sol_debit: u64,
    replace_blockhash: bool,
) -> SimPreview {
    let to_addr = encode_pubkey(tt.to);
    let mint_addr = encode_pubkey(tt.mint);
    let Some(to_ata) = associated_token_address_for_program(&to_addr, &mint_addr, tt.token_program) else {
        return SimPreview::unavailable("ATA 파생 실패".into());
    };
    let watches = vec![
        AccountWatch { address: encode_pubkey(tt.from), kind: WatchKind::NativeSol },
        AccountWatch {
            address: encode_pubkey(tt.from_account),
            kind: WatchKind::Token { mint: *tt.mint, owner: *tt.from, token_program: tt.token_program.into(), allow_missing_pre: false },
        },
        AccountWatch {
            address: to_ata,
            kind: WatchKind::Token { mint: *tt.mint, owner: *tt.to, token_program: tt.token_program.into(), allow_missing_pre: allow_create_ata },
        },
    ];
    let unsigned_tx = pack_unsigned_tx(1, msg);
    match simulate_tx_with_deltas(client, rpc, chain.genesis_hash, &unsigned_tx, &watches, replace_blockhash).await {
        Ok(out) => evaluate_token_send_sim(&out, symbol, tt.units, tt.decimals, max_sol_debit),
        Err(e) => sim_rpc_err_to_preview(e),
    }
}

/// 서명 직전 강제 시뮬레이션 — x402 결제.
pub(crate) async fn verify_x402_before_sign(
    client: &reqwest::Client,
    rpc: &str,
    chain: ChainConfig,
    msg: &[u8],
    pay: &PayTerms,
) -> Result<(), String> {
    run_x402_sim(client, rpc, chain, msg, pay, false).await.into_sign_guard()
}

/// 서명 직전 강제 시뮬레이션 — Squads v4 금고 충전.
pub(crate) async fn verify_vault_topup_before_sign(
    client: &reqwest::Client,
    rpc: &str,
    chain: ChainConfig,
    msg: &[u8],
    p: &TopupTxParams,
    max_sol_debit: u64,
) -> Result<(), String> {
    run_vault_topup_sim(client, rpc, chain, msg, p, max_sol_debit, false)
        .await
        .into_sign_guard()
}

/// 서명 직전 강제 시뮬레이션 — 직접 SOL 송금.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn verify_sol_send_before_sign(
    client: &reqwest::Client,
    rpc: &str,
    chain: ChainConfig,
    msg: &[u8],
    from: &[u8; 32],
    to: &[u8; 32],
    units: u64,
    max_fee: u64,
) -> Result<(), String> {
    run_sol_send_sim(client, rpc, chain, msg, from, to, units, max_fee, false)
        .await
        .into_sign_guard()
}

/// 서명 직전 강제 시뮬레이션 — 직접 USDC / SPL / Token-2022 송금.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn verify_token_send_before_sign(
    client: &reqwest::Client,
    rpc: &str,
    chain: ChainConfig,
    msg: &[u8],
    tt: &TokenTransfer<'_>,
    symbol: &str,
    allow_create_ata: bool,
    max_sol_debit: u64,
) -> Result<(), String> {
    run_token_send_sim(client, rpc, chain, msg, tt, symbol, allow_create_ata, max_sol_debit, false)
        .await
        .into_sign_guard()
}

#[cfg(test)]
mod tests;
