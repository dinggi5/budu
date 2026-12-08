use super::*;

mod priority;

#[test]
fn only_sure_rpc_errors_mean_not_sent() {
    assert!(surely_rejected(-32002, "Transaction simulation failed: insufficient funds"));
    assert!(surely_rejected(-32003, "Transaction signature verification failure"));
    // 내부 오류·타임아웃은 넘긴 뒤일 수 있다 — «안 나감» 으로 확정하지 않는다.
    assert!(!surely_rejected(-32603, "Internal error"));
    assert!(!surely_rejected(-32000, "timeout"));
    assert!(!surely_rejected(-32005, "Node is unhealthy"));
    // 게이트웨이 재전송으로 «이미 처리됨» — 나간 것.
    assert!(!surely_rejected(-32002, "Transaction simulation failed: This transaction has already been processed"));
    assert!(!surely_rejected(-32002, "AlreadyProcessed"));
}

#[test]
fn parse_sol_units_and_rejects() {
    assert_eq!(parse_sol("1").unwrap(), 1_000_000_000);
    assert_eq!(parse_sol(" 0.5 ").unwrap(), 500_000_000);
    assert_eq!(parse_sol(".000000001").unwrap(), 1);
    assert_eq!(parse_sol("2.").unwrap(), 2_000_000_000);
    for bad in ["", ".", "0", "0.0", "-1", "1e3", "1,5", "0.0000000001", "abc", "18446744074"] {
        assert!(parse_sol(bad).is_err(), "{bad}");
    }
}

const R: Rent = Rent { sys: 650_240, ata: 1_488_440 };

#[test]
fn amount_rules_follow_runtime() {
    let one = 1_000_000_000;
    assert!(check_amounts(one, one, true, &R, FEE_LAMPORTS).is_err(), "수수료 모자람");
    assert!(check_amounts(one, one - FEE_LAMPORTS, true, &R, FEE_LAMPORTS).is_ok(), "전부 보내기(0 남김)");
    assert!(check_amounts(one, one - FEE_LAMPORTS - 1, true, &R, FEE_LAMPORTS).is_err(), "1 lamport 남김 = rent 미달");
    assert!(check_amounts(one, one - FEE_LAMPORTS - R.sys, true, &R, FEE_LAMPORTS).is_ok());
    assert!(check_amounts(one, R.sys - 1, false, &R, FEE_LAMPORTS).is_err(), "새 계정에 최소 미만");
    assert!(check_amounts(one, R.sys, false, &R, FEE_LAMPORTS).is_ok());
    assert!(check_amounts(one, 1, true, &R, FEE_LAMPORTS).is_ok(), "있는 계정엔 1 lamport 도 된다");
}

fn kp() -> SolKeypair {
    SolKeypair::from_secret_bytes(&[7u8; 32])
}

#[test]
fn message_layout_is_a_single_system_transfer() {
    let k = kp();
    let to = parse_pubkey("2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4").unwrap();
    let bh = [9u8; 32];
    let m = build_message(&k.public_key(), &to, 1234, &bh).unwrap();
    assert_eq!(m.len(), 150);
    verify_message(&m, &k.public_key(), &to, 1234, &bh).unwrap();
    // System Program = 32바이트 0.
    assert_eq!(&m[68..100], &[0u8; 32]);
    assert_eq!(&m[138..142], &[2, 0, 0, 0]);
    assert_eq!(u64::from_le_bytes(m[142..150].try_into().unwrap()), 1234);
    // 한 바이트라도 다르면 거절.
    for i in 0..m.len() {
        let mut t = m.clone();
        t[i] ^= 1;
        assert!(verify_message(&t, &k.public_key(), &to, 1234, &bh).is_err(), "바이트 {i}");
    }
    assert!(verify_message(&m, &k.public_key(), &to, 1235, &bh).is_err());
}

#[test]
fn refuses_self_system_and_zero() {
    let k = kp();
    let me = k.public_key();
    assert!(build_message(&me, &me, 1, &[0; 32]).is_err());
    assert!(build_message(&me, &[0u8; 32], 1, &[0; 32]).is_err());
    let to = parse_pubkey("2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4").unwrap();
    assert!(build_message(&me, &to, 0, &[0; 32]).is_err());
}

#[test]
fn signed_tx_verifies_with_our_key() {
    let k = kp();
    let to = parse_pubkey("2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4").unwrap();
    let (tx, sig) = sign_transfer(&k, &to, 5, &[1; 32], Priority::Off).unwrap();
    assert_eq!(tx[0], 1);
    assert_eq!(&tx[1..65], &sig);
    assert!(k.verify(&tx[65..], &sig));
}

#[test]
fn status_reading() {
    assert_eq!(status_of(&json!({"value": [null]})), SigStatus::Absent);
    assert_eq!(status_of(&json!({"value": [{"confirmationStatus": "processed", "err": null}]})), SigStatus::Pending);
    assert_eq!(status_of(&json!({"value": [{"confirmationStatus": "confirmed", "err": null}]})), SigStatus::ConfirmedOk);
    assert_eq!(status_of(&json!({"value": [{"confirmationStatus": "finalized", "err": null}]})), SigStatus::FinalizedOk);
    assert_eq!(
        status_of(&json!({"value": [{"confirmationStatus": "finalized", "err": {"InstructionError": [0, "x"]}}]})),
        SigStatus::FinalizedFailed
    );
    assert_eq!(
        status_of(&json!({"value": [{"confirmationStatus": "confirmed", "err": {"InstructionError": [0, "x"]}}]})),
        SigStatus::Pending,
        "confirmed 의 실패는 finalized 까지 기다린다"
    );
    // err 칸이 빠진 응답은 성공으로도 없음으로도 치지 않는다.
    assert_eq!(status_of(&json!({"value": [{"confirmationStatus": "confirmed"}]})), SigStatus::Malformed);
    assert_eq!(status_of(&json!({})), SigStatus::Malformed);
}

#[test]
fn records_round_trip_and_refuse_broken_file() {
    let _d = crate::store::test_dir::use_temp("sol-sends");
    assert!(get_sends().is_empty());
    let row = SolSend {
        ts: 1,
        to: "a".into(),
        token: "SOL".into(),
        units: 2,
        signature: "s".into(),
        status: "sending".into(),
        detail: String::new(),
        valid_until: 9,
        slot: None,
        intent_id: String::new(),
        finalized: false,
        from: String::new(),
        chain_id: 0,
        units_str: String::new(),
        mint: String::new(),
        decimals: 0,
    };
    prepend(row.clone()).unwrap();
    assert!(update("s", "confirmed", "", false).unwrap());
    assert_eq!(get_sends()[0].status, "confirmed");
    assert!(!get_sends()[0].finalized);
    assert!(update("s", "confirmed", "", true).unwrap());
    assert!(get_sends()[0].finalized);
    // finalized 이후에는 늦은 폴링이 상태를 되돌릴 수 없다.
    assert!(!update("s", "expired", "", true).unwrap());
    assert_eq!(get_sends()[0].status, "confirmed");
    fs::write(path().unwrap(), "{broken").unwrap();
    assert!(prepend(row.clone()).is_err(), "깨진 파일은 덮지 않는다 → 보내지도 않는다");
    // «결말 모름» 은 새 송금을 막지 않는다(«보내는 중» 만 막는다).
    fs::remove_file(path().unwrap()).unwrap();
    prepend(SolSend { status: "unknown".into(), ..row.clone() }).unwrap();
    assert!(!has_pending());
    prepend(SolSend { signature: "s2".into(), ..row }).unwrap();
    assert!(has_pending());
}

#[test]
fn old_records_read_as_sol() {
    let old = r#"[{"ts":1,"to":"a","lamports":7,"signature":"s","status":"confirmed","valid_until":9}]"#;
    let v: Vec<SolSend> = serde_json::from_str(old).unwrap();
    assert_eq!(v[0].token, "SOL");
    assert_eq!(v[0].units, 7);
    // 새로 쓰면 units 로 적힌다.
    assert!(serde_json::to_string(&v[0]).unwrap().contains("\"units\":7"));
}

#[test]
fn parse_usdc_six_decimals() {
    assert_eq!(parse_usdc("1.5", 6).unwrap(), 1_500_000);
    assert_eq!(parse_usdc("0.000001", 6).unwrap(), 1);
    for bad in ["", "0", "0.0000001", "1e2", "-1"] {
        assert!(parse_usdc(bad, 6).is_err(), "{bad}");
    }
}

#[test]
fn usdc_amount_rules() {
    let sol = 10_000_000; // 0.01 SOL
    assert!(check_usdc_amounts(sol, 1_000_000, 1_000_000, true, 6, &R, FEE_LAMPORTS).is_ok());
    assert!(check_usdc_amounts(sol, 999_999, 1_000_000, true, 6, &R, FEE_LAMPORTS).is_err(), "USDC 모자람");
    assert!(check_usdc_amounts(FEE_LAMPORTS - 1, 1, 1, true, 6, &R, FEE_LAMPORTS).is_err(), "수수료 모자람");
    assert!(check_usdc_amounts(FEE_LAMPORTS, 1, 1, true, 6, &R, FEE_LAMPORTS).is_ok(), "수수료만큼 있으면 0 남김");
    assert!(check_usdc_amounts(FEE_LAMPORTS + R.ata - 1, 1, 1, false, 6, &R, FEE_LAMPORTS).is_err(), "새 계좌 렌트 모자람");
    assert!(check_usdc_amounts(FEE_LAMPORTS + R.ata, 1, 1, false, 6, &R, FEE_LAMPORTS).is_ok());
    assert!(check_usdc_amounts(FEE_LAMPORTS + 1, 1, 1, true, 6, &R, FEE_LAMPORTS).is_err(), "1 lamport 남김 = rent 미달");
    let e = check_usdc_amounts(0, 1, 1, false, 6, &R, FEE_LAMPORTS).unwrap_err();
    assert!(e.contains("0.001493440"), "{e}");
}

fn usdc_mint() -> [u8; 32] {
    parse_pubkey(solana::USDC_MINT_DEVNET).unwrap()
}

#[test]
fn usdc_message_layout_and_byte_flips() {
    let k = kp();
    let to = parse_pubkey("2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4").unwrap();
    let mint = usdc_mint();
    let bh = [9u8; 32];
    let m = build_usdc_message(&k.public_key(), &to, &mint, 6, 1_234_567, &bh).unwrap();
    assert_eq!(m.len(), USDC_MSG_LEN);
    verify_usdc_message(&m, &k.public_key(), &to, &mint, 6, 1_234_567, &bh).unwrap();
    // 계정 표의 ATA 두 개가 shared 파생과 같다.
    let me_s = encode_pubkey(&k.public_key());
    let to_s = encode_pubkey(&to);
    assert_eq!(encode_pubkey(&m[36..68].try_into().unwrap()), solana::associated_token_address(&me_s, solana::USDC_MINT_DEVNET).unwrap());
    assert_eq!(encode_pubkey(&m[68..100].try_into().unwrap()), solana::associated_token_address(&to_s, solana::USDC_MINT_DEVNET).unwrap());
    assert_eq!(u64::from_le_bytes(m[311..319].try_into().unwrap()), 1_234_567);
    for i in 0..m.len() {
        let mut t = m.clone();
        t[i] ^= 1;
        assert!(verify_usdc_message(&t, &k.public_key(), &to, &mint, 6, 1_234_567, &bh).is_err(), "바이트 {i}");
    }
    assert!(verify_usdc_message(&m, &k.public_key(), &to, &mint, 6, 1_234_568, &bh).is_err());
    assert!(verify_usdc_message(&m, &k.public_key(), &to, &mint, 9, 1_234_567, &bh).is_err());
}

#[test]
fn usdc_refuses_self_zero_and_pda() {
    let k = kp();
    let me = k.public_key();
    let mint = usdc_mint();
    assert!(build_usdc_message(&me, &me, &mint, 6, 1, &[0; 32]).is_err());
    let to = parse_pubkey("2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4").unwrap();
    assert!(build_usdc_message(&me, &to, &mint, 6, 0, &[0; 32]).is_err());
    // ATA 주소(곡선 밖)를 받는 «지갑» 으로 넣으면 거절.
    let ata = parse_pubkey(&solana::associated_token_address(&encode_pubkey(&to), solana::USDC_MINT_DEVNET).unwrap()).unwrap();
    assert!(build_usdc_message(&me, &ata, &mint, 6, 1, &[0; 32]).is_err());
}

#[test]
fn usdc_transfer_only_layout_and_byte_flips() {
    let k = kp();
    let to = parse_pubkey("2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4").unwrap();
    let mint = usdc_mint();
    let bh = [9u8; 32];
    let m = build_usdc_transfer_only_message(&k.public_key(), &to, &mint, 6, 1_234_567, &bh).unwrap();
    assert_eq!(m.len(), USDC_TRANSFER_ONLY_MSG_LEN);
    verify_usdc_transfer_only_message(&m, &k.public_key(), &to, &mint, 6, 1_234_567, &bh).unwrap();
    for i in 0..m.len() {
        let mut t = m.clone();
        t[i] ^= 1;
        assert!(
            verify_usdc_transfer_only_message(&t, &k.public_key(), &to, &mint, 6, 1_234_567, &bh).is_err(),
            "바이트 {i}"
        );
    }
}

#[test]
fn expiry_needs_rpc_history() {
    assert!(!ledger_covers(None, None), "슬롯 없는 옛 기록도 잘라 낸 노드에서 만료로 단정하지 않는다");
    assert!(!ledger_covers(None, Some(100)), "RPC 기록 범위를 모르면 만료 안 함");
    assert!(ledger_covers(Some(100), Some(100)));
    assert!(!ledger_covers(Some(101), Some(100)), "지운 노드의 «없음» 은 안 믿음");
    assert!(!ledger_covers(Some(0), Some(0)), "슬롯을 모르는 새 기록도 안 믿음");
}

const REAL_DEVNET_USDC_ATA: &str = "6yNun9THHtHWrvk9KAVVmtUDpWhQFsAUtStG7j2makHQ";

#[test]
fn ata_matches_a_real_devnet_account() {
    // 데브넷에서 getTokenAccountsByOwner 로 읽은 실제 USDC 계좌(2026-11-27) — 우리 파생과 독립인 정답.
    let owner = parse_pubkey("CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5").unwrap();
    let k = usdc_keys(&owner, &parse_pubkey("2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4").unwrap(), &usdc_mint()).unwrap();
    assert_eq!(encode_pubkey(&k.0[1]), REAL_DEVNET_USDC_ATA);
}

#[test]
fn wallet_account_rule() {
    assert!(!wallet_account_exists(&json!({"value": null})).unwrap());
    assert!(wallet_account_exists(&json!({"value": {"owner": SYSTEM_PROGRAM, "executable": false}})).is_err(), "data 누락 거부");
    assert!(wallet_account_exists(&json!({"value": {"owner": SYSTEM_PROGRAM, "executable": false, "data": ["", "base64"]}})).unwrap());
    assert!(wallet_account_exists(&json!({"value": {"owner": SYSTEM_PROGRAM, "executable": false, "data": ["AQAAAA==", "base64"]}})).is_err(), "nonce 계정");
    assert!(wallet_account_exists(&json!({"value": {"owner": solana::TOKEN_PROGRAM_ID, "executable": false}})).is_err());
    assert!(wallet_account_exists(&json!({"value": {"owner": "BPFLoaderUpgradeab1e11111111111111111111111", "executable": true}})).is_err());
}

// 라이브 — USDC 를 가진 공개 계정(데모 페이실리테이터가 아닌, 데브넷 USDC 보유 지갑)이 필요하다.
// 돈 있는 키가 없으니 서명 검사를 끄고 «보내는 쪽» 을 USDC·SOL 이 있는 공개 주소로 두어 명령 모양만 실행시킨다.
// `BUDU_LIVE_USDC_FROM=<데브넷 USDC·SOL 보유 주소> cargo test -- --ignored live_usdc_send` 로만.
#[tokio::test]
#[ignore]
async fn live_usdc_send_devnet_simulation() {
    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    let rpc = "https://api.devnet.solana.com";
    let c = client().unwrap();
    let from_s = std::env::var("BUDU_LIVE_USDC_FROM").expect("BUDU_LIVE_USDC_FROM");
    let from = parse_pubkey(&from_s).unwrap();
    // 받는 쪽: 새 키(계좌 없음) → CreateIdempotent 가 실제로 계좌를 만드는 갈래까지 돈다.
    // 고정 시드는 남이 이미 써서 계좌가 있을 수 있다(실측: [42;32]) — 매번 새 키.
    let mut seed = [0u8; 32];
    seed[..16].copy_from_slice(&std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos().to_le_bytes());
    let to = SolKeypair::from_secret_bytes(&seed).public_key();
    let mint = usdc_mint();
    let latest = solana::fetch_latest_blockhash(&c, rpc, solana::GENESIS_DEVNET).await.unwrap();
    let msg = build_usdc_message(&from, &to, &mint, 6, 1, &latest.blockhash).unwrap();
    let mut tx = vec![1u8];
    tx.extend_from_slice(&[0u8; 64]);
    tx.extend_from_slice(&msg);
    let v = rpc_call(&c, rpc, "simulateTransaction", json!([B64.encode(&tx), {"encoding": "base64", "sigVerify": false, "commitment": "confirmed"}]))
        .await
        .unwrap();
    eprintln!("{v}");
    assert!(v.pointer("/value/err").is_some_and(Value::is_null), "USDC 송금 명령이 실패: {v}");
    // 새 계좌 렌트를 우리가 냈다: 보내는 쪽 SOL 이 수수료 + 실측 ata rent 만큼 줄었다.
    let pre = v.pointer("/value/preBalances/0").and_then(Value::as_u64).unwrap();
    let post = v.pointer("/value/postBalances/0").and_then(Value::as_u64).unwrap();
    let rent = fetch_rent(&c, rpc).await;
    assert_ne!(rent, RENT_FALLBACK, "실측 rent 를 못 읽음");
    assert_eq!(pre - post, usdc_sol_need(FEE_LAMPORTS, false, &rent), "{v}");
}

// 라이브 — 데브넷 RPC 에 손 직렬화한 송금을 시뮬레이션시킨다. `cargo test -- --ignored live_sol_send` 로만.
// 데브넷 RPC 에어드롭이 닫혀(410) 새 키를 채울 수 없다 → 돈이 있는 공개 계정(데모 페이실리테이터)을 «보내는 쪽» 으로 두고
// 서명 검사 없이(sigVerify false) 실행시켜 명령 모양을, 우리 키로 서명한 것은 서명 검사를 켜고 돌려 서명·메시지 바이트를 본다.
#[tokio::test]
#[ignore]
async fn live_sol_send_devnet_simulation() {
    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    let rpc = "https://api.devnet.solana.com";
    let c = client().unwrap();
    let funded = parse_pubkey("CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5").unwrap();
    let to = parse_pubkey("2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4").unwrap();
    let latest = solana::fetch_latest_blockhash(&c, rpc, solana::GENESIS_DEVNET).await.unwrap();
    // ① 명령 실행 — 서명 자리는 0, 검사 끔.
    let msg = build_message(&funded, &to, RENT_FALLBACK.sys, &latest.blockhash).unwrap();
    let mut tx = vec![1u8];
    tx.extend_from_slice(&[0u8; 64]);
    tx.extend_from_slice(&msg);
    let v = rpc_call(&c, rpc, "simulateTransaction", json!([B64.encode(&tx), {"encoding": "base64", "sigVerify": false, "commitment": "confirmed"}]))
        .await
        .unwrap();
    eprintln!("① {v}");
    assert!(v.pointer("/value/err").is_some_and(Value::is_null), "송금 명령이 실패: {v}");
    // ② 우리 키 서명 — 검사 켬. 그 키의 계정 상태 때문에 실행은 다른 이유로 멈출 수 있지만(실측: InvalidAccountForFee),
    //    서명·메시지 바이트가 틀리면 그보다 먼저 «SignatureFailure»/서명 검사 오류로 거절된다 — 그것만 없으면 된다.
    let k = kp();
    let (tx2, _) = sign_transfer(&k, &to, RENT_FALLBACK.sys, &latest.blockhash, Priority::Off).unwrap();
    let v2 = rpc_call(&c, rpc, "simulateTransaction", json!([B64.encode(&tx2), {"encoding": "base64", "sigVerify": true, "commitment": "confirmed"}]))
        .await;
    eprintln!("② {v2:?}");
    let text = format!("{v2:?}");
    assert!(v2.is_ok(), "{text}");
    assert!(!text.contains("SignatureFailure") && !text.to_lowercase().contains("signature verification"), "서명 검사에서 걸림: {text}");
}

#[test]
fn token_2022_and_aux_source_message_verify() {
    let k = kp();
    let from = k.public_key();
    let to = parse_pubkey("2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4").unwrap();
    let mint = parse_pubkey("2b1kV6DkPAnxd5ixfnxCpjxmKwqjjaYmCZfHsFu24GXo").unwrap();
    let aux_src = parse_pubkey("CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5").unwrap();
    let bh = [7u8; 32];
    let tx = TokenTransfer {
        from: &from,
        from_account: &aux_src,
        to: &to,
        mint: &mint,
        token_program: solana::TOKEN_2022_PROGRAM_ID,
        decimals: 6,
        units: 500_000,
        blockhash: &bh,
    };
    let m1 = build_token_message(&tx).unwrap();
    assert_eq!(m1.len(), USDC_MSG_LEN);
    verify_token_message(&m1, &tx).unwrap();
    // 프로그램이 Classic SPL 이면 검증 실패.
    let wrong_prog = TokenTransfer { token_program: solana::TOKEN_PROGRAM_ID, ..tx };
    assert!(verify_token_message(&m1, &wrong_prog).is_err());

    let m2 = build_token_transfer_only_message(&tx).unwrap();
    assert_eq!(m2.len(), USDC_TRANSFER_ONLY_MSG_LEN);
    verify_token_transfer_only_message(&m2, &tx).unwrap();
    assert!(sign_token_transfer(&k, &tx, true, Priority::Normal).is_ok());
    assert!(sign_token_transfer(&k, &tx, false, Priority::Fast).is_ok());
}

#[test]
fn token_parse_and_source_account_selection() {
    let usdc = solana::USDC_MINT_MAINNET;
    let usdt = "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB";
    assert_eq!(Token::parse("SOL", None, usdc).unwrap(), Token::Sol);
    assert_eq!(Token::parse("USDC", None, usdc).unwrap(), Token::Usdc);
    assert_eq!(Token::parse("USDC", Some(usdc), usdc).unwrap(), Token::Usdc);
    assert_eq!(
        Token::parse("USDT", Some(usdt), usdc).unwrap(),
        Token::Spl { mint: usdt.into(), symbol: "USDT".into() }
    );
    assert!(Token::parse("SPL", Some("bad-mint"), usdc).is_err());

    let ata = solana::OwnedTokenAccount {
        account: "ata".into(), mint: usdt.into(), program: solana::TOKEN_PROGRAM_ID.into(),
        decimals: 6, raw: 100, display: "0.0001".into(), is_ata: true,
    };
    let aux = solana::OwnedTokenAccount {
        account: "aux".into(), mint: usdt.into(), program: solana::TOKEN_PROGRAM_ID.into(),
        decimals: 6, raw: 500, display: "0.0005".into(), is_ata: false,
    };
    assert_eq!(spl::pick_source_for_amount(&[ata.clone(), aux.clone()], 50).unwrap().account, "ata");
    assert_eq!(spl::pick_source_for_amount(&[ata, aux], 250).unwrap().account, "aux");
}
