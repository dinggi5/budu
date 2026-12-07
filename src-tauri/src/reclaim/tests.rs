use super::*;

const OWNER: &str = "9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWM";
const OTHER: &str = "4Nd1mBQtrMJVYVfKf2PJy9NZUZdTAsp7D4xWLs4gDB4T";
const USDC: &str = solana::USDC_MINT_MAINNET;
const USDT: &str = "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB";
const ACCOUNT: &str = "7UX2i7SucgLMQcfZ75s3VXmZZY4YRUyJN9X1RgfMoDUi";

fn token_account(program: &str, mint: &str, amount: &str) -> Value {
    json!({
        "lamports": 2_039_280u64,
        "owner": program,
        "data": {"program": "spl-token", "parsed": {"type": "account", "info": {
            "mint": mint,
            "owner": OWNER,
            "state": "initialized",
            "isNative": false,
            "tokenAmount": {"amount": amount, "decimals": 6, "uiAmountString": "0"},
        }}},
    })
}

fn patched(mut acct: Value, pointer: &str, value: Value) -> Value {
    *acct.pointer_mut(pointer).expect("경로") = value;
    acct
}

fn with_info(mut acct: Value, key: &str, value: Value) -> Value {
    acct.pointer_mut("/data/parsed/info")
        .and_then(Value::as_object_mut)
        .expect("info")
        .insert(key.into(), value);
    acct
}

fn closable(acct: &Value) -> bool {
    closable_entry(ACCOUNT, acct, OWNER, USDC).is_some()
}

#[test]
fn empty_account_owned_by_wallet_is_closable() {
    let got = closable_entry(ACCOUNT, &token_account(TOKEN_PROGRAM_ID, USDT, "0"), OWNER, USDC).unwrap();
    assert_eq!(
        got,
        EmptyAccount {
            account: ACCOUNT.into(),
            mint: USDT.into(),
            program: TOKEN_PROGRAM_ID.into(),
            lamports: 2_039_280,
        }
    );
    assert!(closable(&token_account(TOKEN_2022_PROGRAM_ID, USDT, "0")));
}

#[test]
fn accounts_that_must_stay_are_not_closable() {
    let base = || token_account(TOKEN_PROGRAM_ID, USDT, "0");
    // 잔액이 남았다.
    assert!(!closable(&token_account(TOKEN_PROGRAM_ID, USDT, "1")));
    // 기본 토큰 USDC 계좌.
    assert!(!closable(&token_account(TOKEN_PROGRAM_ID, USDC, "0")));
    // 토큰 프로그램 계정이 아니다.
    assert!(!closable(&patched(base(), "/owner", json!(crate::send::SYSTEM_PROGRAM))));
    // 주인이 다른 지갑.
    assert!(!closable(&patched(base(), "/data/parsed/info/owner", json!(OTHER))));
    // 동결됨.
    assert!(!closable(&patched(base(), "/data/parsed/info/state", json!("frozen"))));
    // 래핑된 SOL.
    assert!(!closable(&patched(base(), "/data/parsed/info/isNative", json!(true))));
    // 민트 계정(토큰 계정이 아님).
    assert!(!closable(&patched(base(), "/data/parsed/type", json!("mint"))));
    // 닫기 권한이 따로 있다.
    assert!(!closable(&with_info(base(), "closeAuthority", json!(OTHER))));
    // 이미 닫힘(null) · 형식이 다름.
    assert!(!closable(&Value::Null));
    assert!(!closable(&json!({"lamports": 1u64, "owner": TOKEN_PROGRAM_ID, "data": ["", "base64"]})));
    // 계정 주소가 주소 모양이 아니다.
    assert!(closable_entry("not-an-address", &base(), OWNER, USDC).is_none());
}

#[test]
fn token_2022_extensions_gate_closing() {
    let base = || token_account(TOKEN_2022_PROGRAM_ID, USDT, "0");
    let ext = |list: Value| with_info(base(), "extensions", list);
    assert!(closable(&ext(json!([{"extension": "immutableOwner"}]))));
    assert!(closable(&ext(json!([
        {"extension": "immutableOwner"},
        {"extension": "transferFeeAmount", "state": {"withheldAmount": 0}},
    ]))));
    // 수수료가 쌓여 있으면 닫히지 않는다.
    assert!(!closable(&ext(json!([{"extension": "transferFeeAmount", "state": {"withheldAmount": 7}}]))));
    // 확인하지 못한 확장.
    assert!(!closable(&ext(json!([{"extension": "confidentialTransferAccount", "state": {}}]))));
    assert!(!closable(&ext(json!("immutableOwner"))));
}

#[test]
fn mints_that_start_accounts_frozen_are_detected() {
    let mint = |extensions: Value| {
        json!({
            "lamports": 1u64,
            "owner": TOKEN_2022_PROGRAM_ID,
            "data": {"program": "spl-token-2022", "parsed": {"type": "mint", "info": {
                "decimals": 6,
                "extensions": extensions,
            }}},
        })
    };
    let default_state = |state: &str| json!([{"extension": "defaultAccountState", "state": {"accountState": state}}]);
    assert!(mint_starts_frozen(&mint(default_state("frozen"))));
    assert!(!mint_starts_frozen(&mint(default_state("initialized"))));
    assert!(!mint_starts_frozen(&mint(json!([{"extension": "transferFeeConfig", "state": {}}]))));
    assert!(!mint_starts_frozen(&mint(Value::Null)));
    // 확인하지 못하면 닫지 않는 쪽으로.
    assert!(mint_starts_frozen(&Value::Null));
    assert!(mint_starts_frozen(&mint(json!("defaultAccountState"))));
    assert!(mint_starts_frozen(&mint(json!([{"state": {}}]))));
    assert!(mint_starts_frozen(&token_account(TOKEN_2022_PROGRAM_ID, USDT, "0")));
    assert!(mint_starts_frozen(&patched(mint(json!([])), "/owner", json!(TOKEN_PROGRAM_ID))));
}

#[test]
fn collect_skips_duplicates_and_keeps_only_closable() {
    let resp = json!({"value": [
        {"pubkey": ACCOUNT, "account": token_account(TOKEN_PROGRAM_ID, USDT, "0")},
        {"pubkey": ACCOUNT, "account": token_account(TOKEN_PROGRAM_ID, USDT, "0")},
        {"pubkey": OTHER, "account": token_account(TOKEN_PROGRAM_ID, USDT, "5")},
    ]});
    let mut out = Vec::new();
    collect_closable(&resp, OWNER, USDC, &mut out).unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].account, ACCOUNT);
    assert!(collect_closable(&json!({}), OWNER, USDC, &mut out).is_err());
}

fn key(s: &str) -> [u8; 32] {
    parse_pubkey(s).unwrap()
}

fn target(account: &str, program: &str) -> Target {
    Target {
        account: key(account),
        program: key(program),
    }
}

#[test]
fn close_message_has_the_exact_bytes() {
    let me = key(OWNER);
    let bh = [7u8; 32];
    let targets = [target(ACCOUNT, TOKEN_PROGRAM_ID)];
    let m = build_close_message(&me, &targets, &bh).unwrap();
    let mut want = vec![1, 0, 1, 3];
    want.extend_from_slice(&me);
    want.extend_from_slice(&key(ACCOUNT));
    want.extend_from_slice(&key(TOKEN_PROGRAM_ID));
    want.extend_from_slice(&bh);
    // 명령 1개: 프로그램 = 계정 2, 계정 [1, 0, 0], 데이터 [9 = CloseAccount]
    want.extend_from_slice(&[1, 2, 3, 1, 0, 0, 1, 9]);
    assert_eq!(m, want);
    verify_close_message(&m, &me, &targets, &bh).unwrap();
}

#[test]
fn close_message_mixes_both_token_programs() {
    let me = key(OWNER);
    let bh = [9u8; 32];
    let targets = [
        target(ACCOUNT, TOKEN_2022_PROGRAM_ID),
        target(OTHER, TOKEN_PROGRAM_ID),
    ];
    let m = build_close_message(&me, &targets, &bh).unwrap();
    assert_eq!(m[..4], [1, 0, 2, 5]);
    // 프로그램은 고정 순서(SPL Token → Token-2022)로 계정 표 끝에 온다.
    assert_eq!(m[4 + 32 * 3..4 + 32 * 4], key(TOKEN_PROGRAM_ID));
    assert_eq!(m[4 + 32 * 4..4 + 32 * 5], key(TOKEN_2022_PROGRAM_ID));
    let ix = 4 + 32 * 5 + 32;
    assert_eq!(m[ix..], [2, 4, 3, 1, 0, 0, 1, 9, 3, 3, 2, 0, 0, 1, 9]);
    verify_close_message(&m, &me, &targets, &bh).unwrap();
}

#[test]
fn verify_rejects_any_tampering() {
    let me = key(OWNER);
    let bh = [7u8; 32];
    let targets = [target(ACCOUNT, TOKEN_PROGRAM_ID), target(OTHER, TOKEN_PROGRAM_ID)];
    let m = build_close_message(&me, &targets, &bh).unwrap();
    verify_close_message(&m, &me, &targets, &bh).unwrap();
    // 어느 바이트든 하나만 바뀌어도 서명 전에 멈춘다.
    for i in 0..m.len() {
        let mut bad = m.clone();
        bad[i] ^= 1;
        assert!(verify_close_message(&bad, &me, &targets, &bh).is_err(), "byte {i}");
    }
    // 다른 계정 · 다른 블록해시 · 다른 서명자로 승인한 것과도 맞지 않는다.
    assert!(verify_close_message(&m, &me, &targets[..1], &bh).is_err());
    assert!(verify_close_message(&m, &me, &targets, &[8u8; 32]).is_err());
    assert!(verify_close_message(&m, &key(USDT), &targets, &bh).is_err());
    let mut longer = m.clone();
    longer.push(0);
    assert!(verify_close_message(&longer, &me, &targets, &bh).is_err());
}

#[test]
fn build_rejects_bad_target_lists() {
    let me = key(OWNER);
    let bh = [1u8; 32];
    assert!(build_close_message(&me, &[], &bh).is_err());
    // 내 지갑 · 토큰 프로그램 자체는 닫을 계정이 될 수 없다.
    assert!(build_close_message(&me, &[target(OWNER, TOKEN_PROGRAM_ID)], &bh).is_err());
    assert!(build_close_message(&me, &[target(TOKEN_PROGRAM_ID, TOKEN_PROGRAM_ID)], &bh).is_err());
    // 토큰 프로그램이 아닌 프로그램.
    assert!(build_close_message(&me, &[target(ACCOUNT, crate::send::SYSTEM_PROGRAM)], &bh).is_err());
    // 같은 계정 두 번.
    let twice = [target(ACCOUNT, TOKEN_PROGRAM_ID), target(ACCOUNT, TOKEN_PROGRAM_ID)];
    assert!(build_close_message(&me, &twice, &bh).is_err());
    // 상한.
    let many: Vec<Target> = (0..=MAX_CLOSE as u8)
        .map(|i| Target {
            account: [i + 1; 32],
            program: key(TOKEN_PROGRAM_ID),
        })
        .collect();
    assert!(build_close_message(&me, &many, &bh).is_err());
    assert!(build_close_message(&me, &many[..MAX_CLOSE], &bh).is_ok());
}

#[test]
fn signed_close_fits_in_one_transaction() {
    let kp = SolKeypair::from_secret_bytes(&[3u8; 32]);
    let mut targets: Vec<Target> = (0..MAX_CLOSE as u8)
        .map(|i| Target {
            account: [i + 1; 32],
            program: key(if i % 2 == 0 { TOKEN_PROGRAM_ID } else { TOKEN_2022_PROGRAM_ID }),
        })
        .collect();
    let (tx, sig) = sign_close(&kp, &targets, &[5u8; 32]).unwrap();
    // 솔라나 트랜잭션 크기 상한(1232바이트) 안.
    assert!(tx.len() <= 1232, "{}", tx.len());
    assert_eq!(tx[0], 1);
    assert_eq!(tx[1..65], sig);
    assert!(kp.verify(&tx[65..], &sig));
    targets.truncate(1);
    assert!(sign_close(&kp, &targets, &[5u8; 32]).is_ok());
}

#[test]
fn fee_check_follows_the_rent_rule() {
    const MIN: u64 = 890_880;
    // 수수료를 내고 0 이 남거나 rent 면제 최소 이상이 남아야 한다.
    assert!(check_fee(FEE_LAMPORTS, MIN).is_ok());
    assert!(check_fee(FEE_LAMPORTS + MIN, MIN).is_ok());
    assert!(check_fee(0, MIN).is_err());
    assert!(check_fee(FEE_LAMPORTS - 1, MIN).is_err());
    assert!(check_fee(FEE_LAMPORTS + 1, MIN).is_err());
    assert!(check_fee(FEE_LAMPORTS + MIN - 1, MIN).is_err());
}

#[test]
fn account_list_input_is_validated() {
    assert!(parse_accounts(&[]).is_err());
    assert!(parse_accounts(&["nope".into()]).is_err());
    assert!(parse_accounts(&[ACCOUNT.into(), format!(" {ACCOUNT} ")]).is_err());
    assert_eq!(parse_accounts(&[format!(" {ACCOUNT} "), OTHER.into()]).unwrap(), vec![ACCOUNT, OTHER]);
    let many: Vec<String> = (0..=MAX_CLOSE as u8).map(|i| solana::encode_pubkey(&[i + 1; 32])).collect();
    assert!(parse_accounts(&many).is_err());
}
