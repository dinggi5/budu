// 화면 표시용 서명 전 시뮬레이션 Tauri 커맨드 3종(비밀번호·서명 키 불필요, replaceRecentBlockhash: true).
//   1. `simulate_x402_payment` — 승인 모달
//   2. `simulate_vault_topup`  — Squads v4 금고 충전 확인 단계
//   3. `simulate_send`         — SOL · USDC · 임의 SPL / Token-2022 송금 확인 단계

use serde_json::json;

use super::*;
use crate::balance::parse_to_addr;
use crate::chain::{active_chain, with_pinned_chain};
use crate::ipc::{ensure_request_account, ensure_request_chain, live_request, same_request, PaymentRequest};
use crate::send::{
    build_verified_token_message, build_verified_transfer_message, check_quoted, client as send_client,
    fetch_rent_strict, not_wallet_msg, parse_sol, parse_token_amount, parse_usdc, sol_fee,
    spl::{ensure_mint_sendable, verify_spl_send},
    wallet_account_exists, Priority, Token, TokenTransfer, FEE_LAMPORTS,
};
use crate::settings::{effective_rpc, redact_urls};
use crate::solana::{self, parse_pubkey, rpc_call, TOKEN_PROGRAM_ID};
use crate::svm_x402;
use crate::vault::build::{build_spending_limit_use_message, verify_spending_limit_use_message, TopupTxParams};
use crate::vault::protocol::vault_pda;
use crate::vault::rpc::{
    assert_cluster, client as vault_client, fetch_rent_for, fetch_spending_limit, token_account_exists_safe,
};
use crate::vault::store::read_config;
use crate::wallet::{active_account, active_account_index, with_pinned_account};

const PREVIEW_BLOCKHASH: [u8; 32] = [1u8; 32];

/// x402 결제 승인 창용 서명 전 시뮬레이션 미리보기.
#[tauri::command]
pub(crate) async fn simulate_x402_payment(id: String, seen: PaymentRequest) -> SimPreview {
    let Some(req) = live_request() else {
        return SimPreview::unavailable(
            ts!("대기 중인 결제 요청이 없습니다", "No pending payment request").into(),
        );
    };
    if req.id != id || !same_request(&seen, &req) {
        return SimPreview::unavailable(
            ts!("결제 요청이 바뀌었습니다 — 창을 다시 확인해 주십시오", "Payment request changed").into(),
        );
    }
    let target_chain = if req.chain_id != 0 { req.chain_id } else { active_chain().chain_id };
    let acct = match active_account() {
        Ok(a) => a,
        Err(e) => return SimPreview::unavailable(e),
    };
    if let Err(e) = ensure_request_chain(&req) {
        return SimPreview::failed(e, None);
    }
    if let Err(e) = ensure_request_account(&req) {
        return SimPreview::failed(e, None);
    }
    with_pinned_chain(
        target_chain,
        with_pinned_account(acct.index, async move {
            let Some(terms) = req.svm.as_ref() else {
                return SimPreview::failed(
                    ts!("솔라나 결제 조건이 비어 있습니다", "Missing Solana payment terms").into(),
                    None,
                );
            };
            let Some(owner_pk) = parse_pubkey(&acct.address) else {
                return SimPreview::unavailable("bad active wallet address".into());
            };
            let mut pay = match crate::x402::resolve_terms(terms, &req.to, &req.amount, owner_pk) {
                Ok(p) => p,
                Err(e) => return SimPreview::failed(e, None),
            };
            let biz_cfg = match crate::biz_privacy::active_biz_privacy_for_payment(&req.biz_meta) {
                Ok(c) => c,
                Err(e) => return SimPreview::failed(e, None),
            };
            let mandate_note = crate::agents::who(&req)
                .ok()
                .and_then(|w| w.mandate.map(|c| c.note));
            if let Err(e) = crate::x402::commit_wallet_memo(
                &mut pay,
                terms,
                mandate_note.as_ref(),
                &req.biz_meta,
                &biz_cfg,
            ) {
                return SimPreview::failed(e, None);
            }
            pay.blockhash = PREVIEW_BLOCKHASH;
            let msg = match svm_x402::build_message(&pay)
                .and_then(|m| svm_x402::verify_message(&m, &pay).map(|()| m))
            {
                Ok(m) => m,
                Err(e) => return SimPreview::failed(e, None),
            };
            let client = match reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
            {
                Ok(c) => c,
                Err(e) => return SimPreview::unavailable(e.to_string()),
            };
            let chain = active_chain();
            let rpc = effective_rpc();
            run_x402_sim(&client, &rpc, chain, &msg, &pay, true).await
        }),
    )
    .await
}

/// Squads v4 금고 충전 확인 단계용 서명 전 시뮬레이션 미리보기.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub(crate) async fn simulate_vault_topup(
    amount: String,
    expected_chain_id: u64,
    expected_to: String,
    expected_multisig: String,
    expected_spending_limit: String,
    allow_create_ata: Option<bool>,
    max_sol_need: Option<u64>,
) -> SimPreview {
    if active_chain().chain_id != expected_chain_id {
        return SimPreview::failed(
            ts!("네트워크 설정이 바뀌었습니다 — 화면을 다시 여십시오", "Network changed — reopen the sheet").into(),
            None,
        );
    }
    let acct = match active_account() {
        Ok(a) => a,
        Err(e) => return SimPreview::unavailable(e),
    };
    if acct.address != expected_to.trim() {
        return SimPreview::failed(
            ts!("활성 계정이 바뀌었습니다 — 화면을 다시 여십시오", "Active account changed — reopen the sheet").into(),
            None,
        );
    }
    with_pinned_chain(
        expected_chain_id,
        with_pinned_account(acct.index, async move {
            let chain = active_chain();
            let units = match parse_usdc(&amount, chain.usdc_decimals) {
                Ok(u) => u,
                Err(e) => return SimPreview::failed(e, None),
            };
            let Some(cfg) = read_config() else {
                return SimPreview::failed(
                    ts!("연결된 회사 금고가 없습니다", "No company vault is connected").into(),
                    None,
                );
            };
            if cfg.multisig != expected_multisig.trim() || cfg.spending_limit != expected_spending_limit.trim() {
                return SimPreview::failed(
                    ts!("연결된 금고가 바뀌었습니다 — 화면을 다시 여십시오", "Connected vault changed").into(),
                    None,
                );
            }
            let (Some(owner_pk), Some(ms_pk), Some(sl_pk), Some(mint_pk)) = (
                parse_pubkey(&acct.address),
                parse_pubkey(&cfg.multisig),
                parse_pubkey(&cfg.spending_limit),
                parse_pubkey(chain.usdc_mint),
            ) else {
                return SimPreview::failed("금고 주소 형식 오류".into(), None);
            };
            let rpc = effective_rpc();
            let c = match vault_client() {
                Ok(c) => c,
                Err(e) => return SimPreview::unavailable(e),
            };
            if let Err(e) = assert_cluster(&c, &rpc, chain.genesis_hash).await {
                return SimPreview::unavailable(e);
            }
            let (sl, rent_ata, ata_exists) = match tokio::try_join!(
                fetch_spending_limit(&c, &rpc, &ms_pk, &cfg.spending_limit),
                fetch_rent_for(&c, &rpc, 165),
                token_account_exists_safe(&c, &rpc, chain.genesis_hash, &acct.address, chain.usdc_mint, chain.usdc_decimals),
            ) {
                Ok(v) => v,
                Err(e) => return SimPreview::unavailable(e),
            };
            let Some((vault_pk, _)) = vault_pda(&ms_pk, sl.vault_index) else {
                return SimPreview::failed("vault PDA 파생 실패".into(), None);
            };
            let allow_ata = allow_create_ata.unwrap_or(false);
            if !ata_exists && !allow_ata {
                return SimPreview::failed(
                    ts!("부두 지갑에 USDC 계좌가 없어 계좌 생성 비용이 추가로 필요합니다.", "Wallet needs a new USDC account — reopen to review fee.").into(),
                    None,
                );
            }
            let sol_need = FEE_LAMPORTS + if ata_exists { 0 } else { rent_ata };
            if let Some(max_need) = max_sol_need {
                if sol_need > max_need {
                    return SimPreview::failed(
                        ts!("예상 수수료보다 실제 비용이 커졌습니다 — 화면을 다시 여십시오.", "Required SOL fee rose above the quote.").into(),
                        None,
                    );
                }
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
                blockhash: PREVIEW_BLOCKHASH,
            };
            let msg = match build_spending_limit_use_message(&params)
                .and_then(|m| verify_spending_limit_use_message(&m, &params).map(|()| m))
            {
                Ok(m) => m,
                Err(e) => return SimPreview::failed(e, None),
            };
            run_vault_topup_sim(&c, &rpc, chain, &msg, &params, sol_need, true).await
        }),
    )
    .await
}

/// 직접 송금(SOL · USDC · 임의 SPL / Token-2022) 확인 단계용 서명 전 시뮬레이션 미리보기.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub(crate) async fn simulate_send(
    token: String,
    to: String,
    amount: String,
    expected_chain_id: u64,
    expected_from: String,
    allow_create_ata: Option<bool>,
    max_sol_need: Option<u64>,
    mint: Option<String>,
) -> SimPreview {
    if active_chain().chain_id != expected_chain_id {
        return SimPreview::failed(
            ts!("네트워크가 바뀌었습니다 — 시트를 다시 여십시오", "Network changed — reopen the sheet").into(),
            None,
        );
    }
    let acct = match active_account() {
        Ok(a) => a,
        Err(e) => return SimPreview::unavailable(e),
    };
    if acct.address != expected_from.trim() {
        return SimPreview::failed(
            ts!("활성 계정이 바뀌었습니다 — 시트를 다시 여십시오", "Active account changed — reopen the sheet").into(),
            None,
        );
    }
    with_pinned_chain(
        expected_chain_id,
        with_pinned_account(active_account_index(), async move {
            let chain = active_chain();
            let parsed_token = match Token::parse(&token, mint.as_deref(), chain.usdc_mint) {
                Ok(t) => t,
                Err(e) => return SimPreview::failed(e, None),
            };
            let to_addr = match parse_to_addr(&to) {
                Ok(a) => a,
                Err(e) => return SimPreview::failed(e, None),
            };
            let (Some(from_key), Some(to_key)) = (parse_pubkey(&acct.address), parse_pubkey(&to_addr)) else {
                return SimPreview::failed("bad address".into(), None);
            };
            if !solana::is_on_curve(&to_key) {
                return SimPreview::failed(not_wallet_msg(), None);
            }
            let rpc = effective_rpc();
            let c = match send_client() {
                Ok(c) => c,
                Err(e) => return SimPreview::unavailable(e),
            };
            let prio = Priority::current();
            // 실제 송금(`send/execute.rs`)과 동일하게 수신 주소가 일반 지갑 계정(System Program · 실행 불가 · 빈 데이터)인지 검사.
            let to_info = match rpc_call(&c, &rpc, "getAccountInfo", json!([to_addr, {"commitment": "confirmed", "encoding": "base64"}])).await {
                Ok(v) => v,
                Err(e) => return SimPreview::unavailable(rpc_err_msg(&e.to_string())),
            };
            if let Err(e) = wallet_account_exists(&to_info) {
                return SimPreview::failed(e, None);
            }
            match parsed_token {
                Token::Sol => {
                    let units = match parse_sol(&amount) {
                        Ok(u) => u,
                        Err(e) => return SimPreview::failed(e, None),
                    };
                    let fee = sol_fee(prio);
                    if let Err(e) = check_quoted(fee, max_sol_need) {
                        return SimPreview::failed(e, None);
                    }
                    let msg = match build_verified_transfer_message(&from_key, &to_key, units, &PREVIEW_BLOCKHASH, prio) {
                        Ok(m) => m,
                        Err(e) => return SimPreview::failed(e, None),
                    };
                    let cap = max_sol_need.map(|m| m.min(fee)).unwrap_or(fee);
                    run_sol_send_sim(&c, &rpc, chain, &msg, &from_key, &to_key, units, cap, true).await
                }
                Token::Usdc | Token::Spl { .. } => {
                    let (mint_str, symbol, mint_info, units) = match &parsed_token {
                        Token::Usdc => {
                            let units = match parse_usdc(&amount, chain.usdc_decimals) {
                                Ok(u) => u,
                                Err(e) => return SimPreview::failed(e, None),
                            };
                            let info = solana::MintInfo {
                                decimals: chain.usdc_decimals,
                                program: TOKEN_PROGRAM_ID.into(),
                                ata_space: 165,
                                unsupported_send_reason: None,
                            };
                            (chain.usdc_mint.to_string(), "USDC".to_string(), info, units)
                        }
                        Token::Spl { mint, symbol } => {
                            let info = match solana::fetch_mint_info(&c, &rpc, chain.genesis_hash, mint).await {
                                Ok(i) => i,
                                Err(e) => return SimPreview::unavailable(crate::balance::describe(e, chain.genesis_hash)),
                            };
                            if let Err(e) = ensure_mint_sendable(&info) {
                                return SimPreview::failed(e, None);
                            }
                            let units = match parse_token_amount(&amount, info.decimals, symbol) {
                                Ok(u) => u,
                                Err(e) => return SimPreview::failed(e, None),
                            };
                            (mint.clone(), symbol.clone(), info, units)
                        }
                        Token::Sol => unreachable!(),
                    };
                    let rent = match fetch_rent_strict(&c, &rpc).await {
                        Ok(r) => r,
                        Err(e) => return SimPreview::unavailable(redact_urls(&e)),
                    };
                    let allow_ata = allow_create_ata.unwrap_or(false);
                    let plan = match verify_spl_send(
                        &c, &rpc, chain.genesis_hash, &acct.address, &to_addr, &mint_str, &symbol,
                        &mint_info, units, allow_ata, max_sol_need, prio, rent,
                    ).await {
                        Ok(p) => p,
                        Err(e) => return SimPreview::failed(e, None),
                    };
                    let tt = TokenTransfer {
                        from: &from_key,
                        from_account: &plan.source_key,
                        to: &to_key,
                        mint: &plan.mint_key,
                        token_program: &plan.program,
                        decimals: plan.decimals,
                        units,
                        blockhash: &PREVIEW_BLOCKHASH,
                    };
                    let msg = match build_verified_token_message(&tt, allow_ata, prio) {
                        Ok(m) => m,
                        Err(e) => return SimPreview::failed(e, None),
                    };
                    run_token_send_sim(&c, &rpc, chain, &msg, &tt, &symbol, allow_ata, plan.max_sol_debit, true).await
                }
            }
        }),
    )
    .await
}
