use super::*;
use crate::solana::{SimOutcome, SimulatedAccountDelta};

fn sol_delta(addr: &str, delta: i128) -> SimulatedAccountDelta {
    SimulatedAccountDelta {
        address: addr.into(),
        pre_lamports: 10_000_000,
        post_lamports: (10_000_000i128 + delta).max(0) as u64,
        lamport_delta: delta,
        pre_token_units: None,
        post_token_units: None,
        token_delta: None,
    }
}

fn tok_delta(addr: &str, delta: i128) -> SimulatedAccountDelta {
    SimulatedAccountDelta {
        address: addr.into(),
        pre_lamports: 2_039_280,
        post_lamports: 2_039_280,
        lamport_delta: 0,
        pre_token_units: Some(5_000_000),
        post_token_units: Some((5_000_000i128 + delta).max(0) as u64),
        token_delta: Some(delta),
    }
}

#[test]
fn pack_unsigned_tx_prepends_zero_signatures() {
    let msg = vec![0x80, 2, 1, 4, 0xaa, 0xbb];
    let tx = pack_unsigned_tx(2, &msg);
    assert_eq!(tx.len(), 1 + 128 + msg.len());
    assert_eq!(tx[0], 2);
    assert!(tx[1..129].iter().all(|&b| b == 0));
    assert_eq!(&tx[129..], &msg[..]);
}

#[test]
fn evaluate_x402_sim_passes_exact_match_and_blocks_extra_sol_or_token_debit() {
    let ok_out = SimOutcome {
        err: None,
        units_consumed: Some(15_200),
        logs: vec![],
        deltas: vec![
            sol_delta("owner", 0),
            tok_delta("owner_ata", -10_000),
            tok_delta("seller_ata", 10_000),
        ],
    };
    let preview = evaluate_x402_sim(&ok_out, 10_000, 6);
    assert_eq!(preview.status, "ok");
    assert_eq!(preview.changes.len(), 2);
    assert_eq!(preview.changes[0].delta, "-0.01");
    assert_eq!(preview.changes[1].delta, "+0.01");
    assert!(preview.into_sign_guard().is_ok());

    // 내 SOL 이 5000 lamports 빠지면 mismatch 차단
    let sol_drain = SimOutcome {
        err: None,
        units_consumed: Some(15_200),
        logs: vec![],
        deltas: vec![
            sol_delta("owner", -5_000),
            tok_delta("owner_ata", -10_000),
            tok_delta("seller_ata", 10_000),
        ],
    };
    let bad = evaluate_x402_sim(&sol_drain, 10_000, 6);
    assert_eq!(bad.status, "mismatch");
    assert!(bad.into_sign_guard().is_err());

    // 승인 금액보다 많이 빠져나가면 mismatch 차단
    let extra_tok = SimOutcome {
        err: None,
        units_consumed: Some(15_200),
        logs: vec![],
        deltas: vec![
            sol_delta("owner", 0),
            tok_delta("owner_ata", -20_000),
            tok_delta("seller_ata", 20_000),
        ],
    };
    assert_eq!(evaluate_x402_sim(&extra_tok, 10_000, 6).status, "mismatch");
}

#[test]
fn evaluate_vault_topup_sim_checks_vault_wallet_and_sol_fee_bounds() {
    let ok = SimOutcome {
        err: None,
        units_consumed: Some(42_000),
        logs: vec![],
        deltas: vec![
            sol_delta("member", -5_000),
            tok_delta("vault_ata", -1_000_000),
            tok_delta("dest_ata", 1_000_000),
        ],
    };
    let p = evaluate_vault_topup_sim(&ok, 1_000_000, 6, 5_000);
    assert_eq!(p.status, "ok");
    assert_eq!(p.changes[0].role, "vault");
    assert_eq!(p.changes[0].delta, "-1");
    assert_eq!(p.changes[1].role, "self");
    assert_eq!(p.changes[1].delta, "+1");
    assert_eq!(p.changes[2].delta, "-0.000005");

    // 견적 수수료(5000)보다 큰 SOL 차감(예: 예상치 못한 rent)은 mismatch
    let over_sol = SimOutcome {
        err: None,
        units_consumed: Some(42_000),
        logs: vec![],
        deltas: vec![
            sol_delta("member", -2_044_280),
            tok_delta("vault_ata", -1_000_000),
            tok_delta("dest_ata", 1_000_000),
        ],
    };
    assert_eq!(evaluate_vault_topup_sim(&over_sol, 1_000_000, 6, 5_000).status, "mismatch");

    // ATA 생성 포함 견적이면 통과
    assert_eq!(evaluate_vault_topup_sim(&over_sol, 1_000_000, 6, 2_044_280).status, "ok");
}

#[test]
fn evaluate_sol_and_token_send_sim_catch_mismatch_and_onchain_error() {
    let ok_sol = SimOutcome {
        err: None,
        units_consumed: Some(150),
        logs: vec![],
        deltas: vec![sol_delta("from", -1_005_000), sol_delta("to", 1_000_000)],
    };
    assert_eq!(evaluate_sol_send_sim(&ok_sol, 1_000_000, 5_000).status, "ok");

    let over_fee = SimOutcome {
        err: None,
        units_consumed: Some(150),
        logs: vec![],
        deltas: vec![sol_delta("from", -1_050_000), sol_delta("to", 1_000_000)],
    };
    assert_eq!(evaluate_sol_send_sim(&over_fee, 1_000_000, 5_000).status, "mismatch");

    // Token-2022 전송 수수료 등으로 받는 쪽이 덜 받으면 mismatch 로 차단
    let fee_cut = SimOutcome {
        err: None,
        units_consumed: Some(12_000),
        logs: vec![],
        deltas: vec![
            sol_delta("from", -5_000),
            tok_delta("from_ata", -1_000_000),
            tok_delta("to_ata", 990_000),
        ],
    };
    assert_eq!(evaluate_token_send_sim(&fee_cut, "PYUSD", 1_000_000, 6, 5_000).status, "mismatch");

    // 온체인 오류는 failed 로 차단
    let failed = SimOutcome {
        err: Some("InsufficientFundsForRent".into()),
        units_consumed: Some(500),
        logs: vec![],
        deltas: vec![],
    };
    let res = evaluate_token_send_sim(&failed, "USDC", 1_000_000, 6, 5_000);
    assert_eq!(res.status, "failed");
    assert!(res.into_sign_guard().is_err());
}
