// 서명 전 시뮬레이션 순수 잔액 변화 판정기 (x402 · Squads 금고 충전 · SOL 송금 · SPL/Token-2022 송금).

use super::{SimBalanceChange, SimPreview};
use crate::i18n::{tf, ts};
use crate::settings::redact_urls;
use crate::solana::{format_signed_units, SimOutcome};

fn change(role: &str, symbol: &str, raw_delta: i128, decimals: u8) -> SimBalanceChange {
    SimBalanceChange {
        role: role.into(),
        symbol: symbol.into(),
        delta: format_signed_units(raw_delta, decimals),
        raw_delta: raw_delta.to_string(),
        decimals,
    }
}

fn onchain_err_msg(err: &str) -> String {
    let clean = redact_urls(err);
    tf!(
        "시뮬레이션에서 트랜잭션이 실패했습니다. 아무것도 서명하지 않았습니다 ({clean})",
        "Transaction simulation failed on-chain, so nothing was signed ({clean})"
    )
}

/// x402 결제 시뮬레이션 판정 — 감시 순서: `[내 SOL, 내 USDC ATA, 판매자 USDC ATA]`.
pub(crate) fn evaluate_x402_sim(outcome: &SimOutcome, amount: u64, decimals: u8) -> SimPreview {
    if let Some(err) = &outcome.err {
        return SimPreview::failed(onchain_err_msg(err), outcome.units_consumed);
    }
    if outcome.deltas.len() != 3 {
        return SimPreview::unavailable("시뮬레이션 계정 수가 맞지 않습니다".into());
    }
    let owner_sol = outcome.deltas[0].lamport_delta;
    let Some(owner_tok) = outcome.deltas[1].token_delta else {
        return SimPreview::unavailable("보내는 토큰 변화량이 비어 있습니다".into());
    };
    let Some(seller_tok) = outcome.deltas[2].token_delta else {
        return SimPreview::unavailable("판매자 토큰 변화량이 비어 있습니다".into());
    };
    let mut changes = vec![
        change("self", "USDC", owner_tok, decimals),
        change("seller", "USDC", seller_tok, decimals),
    ];
    if owner_sol != 0 {
        changes.push(change("self", "SOL", owner_sol, 9));
    }
    let expected = amount as i128;
    if owner_sol != 0 {
        return SimPreview::mismatch(
            changes,
            ts!(
                "시뮬레이션에서 내 SOL 잔액 변화가 감지돼 서명하지 않았습니다(x402 수수료는 페이실리테이터 부담).",
                "Simulation detected an unexpected SOL balance change on your wallet (the facilitator should pay gas)."
            )
            .into(),
            outcome.units_consumed,
        );
    }
    if owner_tok != -expected || seller_tok != expected {
        return SimPreview::mismatch(
            changes,
            ts!(
                "시뮬레이션의 실제 USDC 잔액 변화가 승인 금액과 달라 서명하지 않았습니다.",
                "Simulated USDC balance changes didn't match the approved amount, so nothing was signed."
            )
            .into(),
            outcome.units_consumed,
        );
    }
    SimPreview::ok(changes, outcome.units_consumed)
}

/// Squads v4 금고 충전 시뮬레이션 판정 — 감시 순서: `[내 SOL, 금고 USDC ATA, 내 USDC ATA]`.
pub(crate) fn evaluate_vault_topup_sim(
    outcome: &SimOutcome,
    units: u64,
    decimals: u8,
    max_sol_debit: u64,
) -> SimPreview {
    if let Some(err) = &outcome.err {
        return SimPreview::failed(onchain_err_msg(err), outcome.units_consumed);
    }
    if outcome.deltas.len() != 3 {
        return SimPreview::unavailable("시뮬레이션 계정 수가 맞지 않습니다".into());
    }
    let my_sol = outcome.deltas[0].lamport_delta;
    let Some(vault_tok) = outcome.deltas[1].token_delta else {
        return SimPreview::unavailable("금고 토큰 변화량이 비어 있습니다".into());
    };
    let Some(dest_tok) = outcome.deltas[2].token_delta else {
        return SimPreview::unavailable("받는 토큰 변화량이 비어 있습니다".into());
    };
    let changes = vec![
        change("vault", "USDC", vault_tok, decimals),
        change("self", "USDC", dest_tok, decimals),
        change("self", "SOL", my_sol, 9),
    ];
    let expected = units as i128;
    if vault_tok != -expected || dest_tok != expected {
        return SimPreview::mismatch(
            changes,
            ts!(
                "시뮬레이션의 금고·지갑 USDC 잔액 변화가 요청 금액과 달라 서명하지 않았습니다.",
                "Simulated vault or wallet USDC changes didn't match the requested top-up, so nothing was signed."
            )
            .into(),
            outcome.units_consumed,
        );
    }
    if my_sol > 0 || my_sol.unsigned_abs() > max_sol_debit as u128 {
        return SimPreview::mismatch(
            changes,
            ts!(
                "시뮬레이션에서 예상보다 큰 SOL 차감이 감지돼 서명하지 않았습니다.",
                "Simulation detected a larger SOL deduction than quoted, so nothing was signed."
            )
            .into(),
            outcome.units_consumed,
        );
    }
    SimPreview::ok(changes, outcome.units_consumed)
}

/// 직접 SOL 송금 시뮬레이션 판정 — 감시 순서: `[내 SOL, 받는 쪽 SOL]`.
pub(crate) fn evaluate_sol_send_sim(outcome: &SimOutcome, units: u64, max_fee: u64) -> SimPreview {
    if let Some(err) = &outcome.err {
        return SimPreview::failed(onchain_err_msg(err), outcome.units_consumed);
    }
    if outcome.deltas.len() != 2 {
        return SimPreview::unavailable("시뮬레이션 계정 수가 맞지 않습니다".into());
    }
    let from_sol = outcome.deltas[0].lamport_delta;
    let to_sol = outcome.deltas[1].lamport_delta;
    let changes = vec![
        change("self", "SOL", from_sol, 9),
        change("recipient", "SOL", to_sol, 9),
    ];
    let expected = units as i128;
    let max_debit = (units as u128).saturating_add(max_fee as u128);
    if to_sol != expected || from_sol > -expected || from_sol.unsigned_abs() > max_debit {
        return SimPreview::mismatch(
            changes,
            ts!(
                "시뮬레이션의 SOL 잔액 변화가 승인한 송금 금액·수수료와 달라 서명하지 않았습니다.",
                "Simulated SOL balance changes didn't match the approved transfer and fee, so nothing was signed."
            )
            .into(),
            outcome.units_consumed,
        );
    }
    SimPreview::ok(changes, outcome.units_consumed)
}

/// 직접 USDC / SPL / Token-2022 송금 시뮬레이션 판정 — 감시 순서: `[내 SOL, 내 토큰 계좌, 받는 쪽 ATA]`.
pub(crate) fn evaluate_token_send_sim(
    outcome: &SimOutcome,
    symbol: &str,
    units: u64,
    decimals: u8,
    max_sol_debit: u64,
) -> SimPreview {
    if let Some(err) = &outcome.err {
        return SimPreview::failed(onchain_err_msg(err), outcome.units_consumed);
    }
    if outcome.deltas.len() != 3 {
        return SimPreview::unavailable("시뮬레이션 계정 수가 맞지 않습니다".into());
    }
    let from_sol = outcome.deltas[0].lamport_delta;
    let Some(from_tok) = outcome.deltas[1].token_delta else {
        return SimPreview::unavailable("보내는 토큰 변화량이 비어 있습니다".into());
    };
    let Some(to_tok) = outcome.deltas[2].token_delta else {
        return SimPreview::unavailable("받는 토큰 변화량이 비어 있습니다".into());
    };
    let changes = vec![
        change("self", symbol, from_tok, decimals),
        change("recipient", symbol, to_tok, decimals),
        change("self", "SOL", from_sol, 9),
    ];
    let expected = units as i128;
    if from_tok != -expected || to_tok != expected {
        return SimPreview::mismatch(
            changes,
            tf!(
                "시뮬레이션의 {symbol} 잔액 변화가 승인한 금액과 달라 서명하지 않았습니다.",
                "Simulated {symbol} balance changes didn't match the approved amount, so nothing was signed."
            ),
            outcome.units_consumed,
        );
    }
    if from_sol > 0 || from_sol.unsigned_abs() > max_sol_debit as u128 {
        return SimPreview::mismatch(
            changes,
            ts!(
                "시뮬레이션에서 예상보다 큰 SOL 수수료 차감이 감지돼 서명하지 않았습니다.",
                "Simulation detected a larger SOL deduction than quoted, so nothing was signed."
            )
            .into(),
            outcome.units_consumed,
        );
    }
    SimPreview::ok(changes, outcome.units_consumed)
}
