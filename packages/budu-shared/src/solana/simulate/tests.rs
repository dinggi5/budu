use super::*;

fn token_account_b64(mint: [u8; 32], owner: [u8; 32], amount: u64, state: u8) -> String {
    let mut raw = vec![0u8; 165];
    raw[0..32].copy_from_slice(&mint);
    raw[32..64].copy_from_slice(&owner);
    raw[64..72].copy_from_slice(&amount.to_le_bytes());
    raw[108] = state;
    B64.encode(raw)
}

fn acct_json(lamports: u64, owner: &str, b64: &str) -> Value {
    json!({
        "lamports": lamports,
        "owner": owner,
        "executable": false,
        "data": [b64, "base64"],
    })
}

#[test]
fn format_signed_units_handles_zero_pos_neg() {
    assert_eq!(format_signed_units(0, 6), "0");
    assert_eq!(format_signed_units(-10_000, 6), "-0.01");
    assert_eq!(format_signed_units(1_500_000, 6), "+1.5");
    assert_eq!(format_signed_units(2_000_000, 6), "+2");
    assert_eq!(format_signed_units(-5_000, 9), "-0.000005");
    assert_eq!(format_signed_units(42, 0), "+42");
}

#[test]
fn parse_simulate_result_computes_deltas_and_enforces_same_slot() {
    let mint = [7u8; 32];
    let src_owner = [1u8; 32];
    let dst_owner = [2u8; 32];
    let watches = vec![
        AccountWatch { address: encode_pubkey(&src_owner), kind: WatchKind::NativeSol },
        AccountWatch {
            address: encode_pubkey(&[3u8; 32]),
            kind: WatchKind::Token { mint, owner: src_owner, token_program: TOKEN_PROGRAM_ID.into(), allow_missing_pre: false },
        },
        AccountWatch {
            address: encode_pubkey(&[4u8; 32]),
            kind: WatchKind::Token { mint, owner: dst_owner, token_program: TOKEN_PROGRAM_ID.into(), allow_missing_pre: true },
        },
    ];
    let pre = vec![
        acct_json(10_000_000, "11111111111111111111111111111111", ""),
        acct_json(2_039_280, TOKEN_PROGRAM_ID, &token_account_b64(mint, src_owner, 5_000_000, 1)),
        Value::Null,
    ];
    let sim = json!({
        "context": { "slot": 42000 },
        "value": {
            "err": null,
            "unitsConsumed": 24100,
            "logs": ["Program log: ok"],
            "accounts": [
                acct_json(7_955_720, "11111111111111111111111111111111", ""),
                acct_json(2_039_280, TOKEN_PROGRAM_ID, &token_account_b64(mint, src_owner, 4_000_000, 1)),
                acct_json(2_039_280, TOKEN_PROGRAM_ID, &token_account_b64(mint, dst_owner, 1_000_000, 1)),
            ]
        }
    });
    let out = parse_simulate_result_with_slots(Some(42000), &pre, &sim, &watches).unwrap();
    assert!(out.err.is_none());
    assert_eq!(out.units_consumed, Some(24100));
    assert_eq!(out.deltas[0].lamport_delta, -2_044_280);
    assert_eq!(out.deltas[1].token_delta, Some(-1_000_000));
    assert_eq!(out.deltas[2].token_delta, Some(1_000_000));
    assert_eq!(out.deltas[2].lamport_delta, 2_039_280);

    // 서로 다른 슬롯이면 거절(fail-closed)
    assert!(parse_simulate_result_with_slots(Some(41999), &pre, &sim, &watches).is_err());
    assert!(parse_simulate_result_with_slots(None, &pre, &sim, &watches).is_err());
}

#[test]
fn parse_simulate_result_rejects_post_null_token_account_and_surfaces_onchain_err() {
    let mint = [7u8; 32];
    let owner = [1u8; 32];
    let watches = vec![AccountWatch {
        address: encode_pubkey(&[3u8; 32]),
        kind: WatchKind::Token { mint, owner, token_program: TOKEN_PROGRAM_ID.into(), allow_missing_pre: false },
    }];
    let pre = vec![acct_json(2_039_280, TOKEN_PROGRAM_ID, &token_account_b64(mint, owner, 1_000_000, 1))];
    // 사후 계좌가 null(폐쇄/누락)이면 정상 전액 송금으로 착각하지 않고 거절해야 한다
    let post_null = json!({
        "context": { "slot": 100 },
        "value": { "err": null, "unitsConsumed": 5000, "accounts": [null] }
    });
    assert!(parse_simulate_result_with_slots(Some(100), &pre, &post_null, &watches).is_err());

    // 사전 계좌가 null 인 송신 계좌도 거절
    assert!(parse_account_snapshot(&Value::Null, &watches[0].kind, false).is_err());

    // 온체인 실패는 슬롯 일치 여부와 무관하게 err 반환
    let failed = json!({
        "context": { "slot": 101 },
        "value": {
            "err": {"InstructionError": [2, {"Custom": 1}]},
            "accounts": null,
            "unitsConsumed": 9000,
            "logs": ["Program log: Error: insufficient funds"]
        }
    });
    let out = parse_simulate_result_with_slots(Some(100), &pre, &failed, &watches).unwrap();
    assert!(out.err.as_deref().unwrap().contains("InstructionError"));
    assert!(out.deltas.is_empty());
}

#[test]
fn parse_account_snapshot_rejects_wrong_mint_owner_program_and_frozen() {
    let mint = [7u8; 32];
    let owner = [1u8; 32];
    let kind = WatchKind::Token { mint, owner, token_program: TOKEN_PROGRAM_ID.into(), allow_missing_pre: false };
    assert!(parse_account_snapshot(&acct_json(1, TOKEN_2022_PROGRAM_ID, &token_account_b64(mint, owner, 10, 1)), &kind, true).is_err());
    assert!(parse_account_snapshot(&acct_json(1, TOKEN_PROGRAM_ID, &token_account_b64([9u8; 32], owner, 10, 1)), &kind, true).is_err());
    assert!(parse_account_snapshot(&acct_json(1, TOKEN_PROGRAM_ID, &token_account_b64(mint, [9u8; 32], 10, 1)), &kind, true).is_err());
    assert!(parse_account_snapshot(&acct_json(1, TOKEN_PROGRAM_ID, &token_account_b64(mint, owner, 10, 2)), &kind, true).is_err());
    assert!(parse_account_snapshot(&acct_json(1, TOKEN_PROGRAM_ID, &B64.encode([0u8; 80])), &kind, true).is_err());
}
