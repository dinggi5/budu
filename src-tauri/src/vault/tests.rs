// Squads v4 금고 단위 테스트 — 식별자·실측 PDA·Borsh 역직렬화·기간 초기화·트랜잭션 조립 및 변조 차단·저장소.

use super::build::*;
use super::protocol::*;
use super::store::*;
use crate::keys::SolKeypair;
use crate::solana::{encode_pubkey, parse_pubkey, USDC_MINT_DEVNET};
use sha2::{Digest, Sha256};

fn anchor_disc(prefix: &str, name: &str) -> [u8; 8] {
    let mut h = Sha256::new();
    h.update(format!("{prefix}:{name}"));
    h.finalize()[..8].try_into().unwrap()
}

#[test]
fn anchor_discriminators_match_sha256() {
    assert_eq!(DISC_ACCOUNT_PROGRAM_CONFIG, anchor_disc("account", "ProgramConfig"));
    assert_eq!(DISC_ACCOUNT_MULTISIG, anchor_disc("account", "Multisig"));
    assert_eq!(DISC_ACCOUNT_SPENDING_LIMIT, anchor_disc("account", "SpendingLimit"));
    assert_eq!(DISC_IX_MULTISIG_CREATE_V2, anchor_disc("global", "multisig_create_v2"));
    assert_eq!(
        DISC_IX_MULTISIG_ADD_SPENDING_LIMIT,
        anchor_disc("global", "multisig_add_spending_limit")
    );
    assert_eq!(DISC_IX_SPENDING_LIMIT_USE, anchor_disc("global", "spending_limit_use"));
    assert_eq!(
        bs58::encode(DISC_ACCOUNT_SPENDING_LIMIT).into_string(),
        SPENDING_LIMIT_DISC_B58
    );
}

#[test]
fn pdas_match_live_squads_v4_onchain_addresses() {
    // 2026-12-07 데브넷·메인넷 실측 ProgramConfig PDA
    let (pc, _) = program_config_pda();
    assert_eq!(encode_pubkey(&pc), "BSTq9w3kZwNwpBXJEvTZz2G9ZTNyKBvoSeXMvwb4cNZr");

    // 2026-12-07 데브넷 실측 Multisig & SpendingLimit PDA
    let ms_ck = parse_pubkey("2ufpiFKSZNfZkzCYjWSCh5nxt7tYPwUudKKG9ErsMzKz").unwrap();
    let (ms, ms_bump) = multisig_pda(&ms_ck).unwrap();
    assert_eq!(encode_pubkey(&ms), "2X7LzPiMtetnNfwKwjXmHG814fEjG28vkzyfBZMv9ZSh");
    assert_eq!(ms_bump, 252);

    let sl_ck = parse_pubkey("CjJxoUt5htLjXrG53FkwVhhyuN3Q9cAqD2cFmyq43HtB").unwrap();
    let (sl, sl_bump) = spending_limit_pda(&ms, &sl_ck).unwrap();
    assert_eq!(encode_pubkey(&sl), "14TedSsLxG4NJCS2DbBZq7JyKuLqvHiLNXJrpVRfFrL");
    assert_eq!(sl_bump, 253);

    // Vault 0 PDA 는 곡선 밖(PDA)이어야 한다.
    let (vault, _) = vault_pda(&ms, 0).unwrap();
    assert!(!crate::solana::is_on_curve(&vault));
}

#[test]
fn decode_program_config_and_reject_malformed() {
    let mut raw = Vec::new();
    raw.extend_from_slice(&DISC_ACCOUNT_PROGRAM_CONFIG);
    raw.extend_from_slice(&[1u8; 32]);
    raw.extend_from_slice(&123_456u64.to_le_bytes());
    raw.extend_from_slice(&[2u8; 32]);
    raw.extend_from_slice(&[0u8; 64]);
    let pc = decode_program_config(&raw).unwrap();
    assert_eq!(pc.authority, [1u8; 32]);
    assert_eq!(pc.multisig_creation_fee, 123_456);
    assert_eq!(pc.treasury, [2u8; 32]);

    // 잘못된 식별자·잘림·0 주소 거부
    let mut bad = raw.clone();
    bad[0] ^= 1;
    assert!(decode_program_config(&bad).is_err());
    assert!(decode_program_config(&raw[..40]).is_err());
    let mut zero_tr = raw.clone();
    zero_tr[48..80].fill(0);
    assert!(decode_program_config(&zero_tr).is_err());
}

#[test]
fn decode_multisig_handles_option_and_realloc_padding() {
    for with_rc in [false, true] {
        let mut raw = Vec::new();
        raw.extend_from_slice(&DISC_ACCOUNT_MULTISIG);
        raw.extend_from_slice(&[10u8; 32]); // create_key
        raw.extend_from_slice(&[11u8; 32]); // config_authority
        raw.extend_from_slice(&2u16.to_le_bytes()); // threshold
        raw.extend_from_slice(&45u32.to_le_bytes()); // time_lock
        raw.extend_from_slice(&5u64.to_le_bytes()); // tx_idx
        raw.extend_from_slice(&1u64.to_le_bytes()); // stale_idx
        if with_rc {
            raw.push(1);
            raw.extend_from_slice(&[12u8; 32]);
        } else {
            raw.push(0);
        }
        raw.push(252); // bump
        raw.extend_from_slice(&2u32.to_le_bytes()); // 2 members
        raw.extend_from_slice(&[21u8; 32]);
        raw.push(7);
        raw.extend_from_slice(&[22u8; 32]);
        raw.push(4);
        // realloc 뒤쪽 0 패딩 허용
        raw.extend_from_slice(&[0u8; 330]);

        let ms = decode_multisig(&raw).unwrap();
        assert_eq!(ms.threshold, 2);
        assert_eq!(ms.time_lock, 45);
        assert_eq!(ms.bump, 252);
        assert_eq!(ms.rent_collector, if with_rc { Some([12u8; 32]) } else { None });
        assert_eq!(ms.members.len(), 2);
        assert_eq!(ms.members[0].permissions, 7);
        assert_eq!(ms.members[1].permissions, 4);
    }
}

#[test]
fn decode_spending_limit_and_period_reset() {
    let mut raw = Vec::new();
    raw.extend_from_slice(&DISC_ACCOUNT_SPENDING_LIMIT);
    raw.extend_from_slice(&[1u8; 32]); // multisig
    raw.extend_from_slice(&[2u8; 32]); // create_key
    raw.push(0); // vault_index
    raw.extend_from_slice(&[3u8; 32]); // mint
    raw.extend_from_slice(&10_000_000u64.to_le_bytes()); // amount = 10 USDC
    raw.push(Period::Day.as_u8());
    raw.extend_from_slice(&3_500_000u64.to_le_bytes()); // remaining = 3.5 USDC
    raw.extend_from_slice(&1_700_000_000i64.to_le_bytes()); // last_reset
    raw.push(253); // bump
    raw.extend_from_slice(&1u32.to_le_bytes());
    raw.extend_from_slice(&[4u8; 32]); // member
    raw.extend_from_slice(&1u32.to_le_bytes());
    raw.extend_from_slice(&[4u8; 32]); // destination

    let sl = decode_spending_limit(&raw).unwrap();
    assert_eq!(sl.amount, 10_000_000);
    assert_eq!(sl.remaining_amount, 3_500_000);
    assert!(sl.allows_member(&[4u8; 32]));
    assert!(!sl.allows_member(&[5u8; 32]));
    assert!(sl.allows_destination(&[4u8; 32]));
    assert!(!sl.allows_destination(&[5u8; 32]));

    // Squads 규칙: passed > reset_period (엄격 초과) 일 때만 초기화, 클러스터 시각 미확인(None)은 보수 유지
    assert_eq!(sl.effective_remaining(None), 3_500_000);
    assert_eq!(sl.effective_remaining(Some(1_700_000_000 - 10)), 3_500_000);
    assert_eq!(sl.effective_remaining(Some(1_700_000_000 + 86_400)), 3_500_000);
    assert_eq!(sl.effective_remaining(Some(1_700_000_000 + 86_401)), 10_000_000);

    let mut one_time = sl.clone();
    one_time.period = Period::OneTime;
    assert_eq!(one_time.effective_remaining(Some(1_700_000_000 + 10_000_000)), 3_500_000);
}

#[test]
fn spending_limit_use_build_verify_and_tamper_detection() {
    let kp = SolKeypair::from_secret_bytes(&[7u8; 32]);
    let (ms, _) = multisig_pda(&[8u8; 32]).unwrap();
    let (vault, _) = vault_pda(&ms, 0).unwrap();
    let (sl, _) = spending_limit_pda(&ms, &[9u8; 32]).unwrap();
    let mint = parse_pubkey(USDC_MINT_DEVNET).unwrap();

    for create_dest_ata in [false, true] {
        let p = TopupTxParams {
            multisig: ms,
            spending_limit: sl,
            vault,
            member_and_dest: kp.public_key(),
            mint,
            decimals: 6,
            units: 2_500_000,
            create_dest_ata,
            blockhash: [42u8; 32],
        };
        let msg = build_spending_limit_use_message(&p).unwrap();
        assert!(verify_spending_limit_use_message(&msg, &p).is_ok());

        // 금액 변조 → 자체 검증 거부
        let mut wrong_amt = TopupTxParams { units: 2_500_001, ..p };
        assert!(verify_spending_limit_use_message(&msg, &wrong_amt).is_err());
        wrong_amt.units = 2_500_000;

        // 블록해시 변조 → 거부
        let mut wrong_bh = TopupTxParams { blockhash: [99u8; 32], ..wrong_amt };
        assert!(verify_spending_limit_use_message(&msg, &wrong_bh).is_err());
        wrong_bh.blockhash = [42u8; 32];

        // 서명 라운드트립 성공 + 서명 검증 통과
        let (tx, sig) = sign_spending_limit_use(&kp, &wrong_bh).unwrap();
        assert_eq!(tx[0], 1);
        assert_eq!(&tx[1..65], &sig);
        assert_eq!(&tx[65..], &msg);
        assert!(kp.verify(&msg, &sig));
    }
}

#[test]
fn create_devnet_vault_build_verify_and_dual_sign() {
    let creator = SolKeypair::from_secret_bytes(&[1u8; 32]);
    let create_kp = SolKeypair::from_secret_bytes(&[2u8; 32]);
    let treasury = SolKeypair::from_secret_bytes(&[3u8; 32]).public_key();
    let mint = parse_pubkey(USDC_MINT_DEVNET).unwrap();
    let p = CreateDevnetVaultParams {
        creator: creator.public_key(),
        create_key: create_kp.public_key(),
        sl_create_key: [55u8; 32],
        treasury,
        usdc_mint: mint,
        daily_limit_units: 10_000_000,
        period: Period::Day,
        blockhash: [77u8; 32],
    };
    let msg = build_create_devnet_vault_message(&p).unwrap();
    assert!(verify_create_devnet_vault_message(&msg, &p).is_ok());

    let (tx, sig0) = sign_create_devnet_vault(&creator, &create_kp, &p).unwrap();
    assert_eq!(tx[0], 2);
    assert_eq!(&tx[1..65], &sig0);
    let sig1: [u8; 64] = tx[65..129].try_into().unwrap();
    assert!(creator.verify(&msg, &sig0));
    assert!(create_kp.verify(&msg, &sig1));
    assert_eq!(&tx[129..], &msg);

    // 한도 변조 → 자체 검증 거부
    let bad = CreateDevnetVaultParams { daily_limit_units: 99_000_000, ..p };
    assert!(verify_create_devnet_vault_message(&msg, &bad).is_err());

    // multisig_create_v2 의 threshold(오프셋 41..43) 변조 → 자체 검증 거부
    let disc_pos = msg
        .windows(DISC_IX_MULTISIG_CREATE_V2.len())
        .position(|w| w == DISC_IX_MULTISIG_CREATE_V2)
        .unwrap();
    let mut bad_threshold = msg.clone();
    bad_threshold[disc_pos + 41] ^= 0x02;
    assert!(verify_create_devnet_vault_message(&bad_threshold, &p).is_err());

    // multisig_add_spending_limit 의 vault_index(오프셋 40) 변조 → 자체 검증 거부
    let sl_pos = msg
        .windows(DISC_IX_MULTISIG_ADD_SPENDING_LIMIT.len())
        .position(|w| w == DISC_IX_MULTISIG_ADD_SPENDING_LIMIT)
        .unwrap();
    let mut bad_vi = msg.clone();
    bad_vi[sl_pos + 40] = 1;
    assert!(verify_create_devnet_vault_message(&bad_vi, &p).is_err());
}

#[test]
fn config_and_topup_store_roundtrip() {
    let _dir = crate::store::test_dir::use_temp("vault-store");
    let chain_id = crate::chain::active_chain().chain_id;
    // 파일 이름에 `.json` 이 중복되지 않아야 한다(`vault.json` 또는 `vault-101.json`).
    let path_str = config_path().unwrap().to_string_lossy().to_string();
    assert!(!path_str.ends_with(".json.json"), "이중 확장자: {path_str}");
    assert!(path_str.ends_with(".json"), "{path_str}");

    let (ms, _) = multisig_pda(&[33u8; 32]).unwrap();
    let (vault, _) = vault_pda(&ms, 0).unwrap();
    let (sl, _) = spending_limit_pda(&ms, &[34u8; 32]).unwrap();
    let cfg = VaultConfig {
        multisig: encode_pubkey(&ms),
        spending_limit: encode_pubkey(&sl),
        vault: encode_pubkey(&vault),
        vault_index: 0,
        label: "부산항 금고".into(),
        chain_id,
    };
    assert!(read_config().is_none());
    write_config(&cfg).unwrap();
    assert_eq!(read_config().unwrap(), cfg);

    // 디스크의 vault 주소가 파생 PDA 와 다르면 거부한다.
    let mut bad_cfg = cfg.clone();
    bad_cfg.vault = encode_pubkey(&[99u8; 32]);
    write_config(&bad_cfg).unwrap();
    assert!(read_config().is_none());
    write_config(&cfg).unwrap();

    // 금고 표시 이름 수정 검증(다른 금고·체인 불일치는 거부)
    let renamed = rename_config("새 운영 금고", chain_id, &cfg.multisig, &cfg.spending_limit).unwrap();
    assert_eq!(renamed.label, "새 운영 금고");
    assert_eq!(read_config().unwrap().label, "새 운영 금고");
    assert!(rename_config("x", chain_id + 1, &cfg.multisig, &cfg.spending_limit).is_err());
    assert!(rename_config("x", chain_id, "wrong", &cfg.spending_limit).is_err());

    prepend_topup(VaultTopupRecord {
        ts: 100,
        vault: cfg.vault.clone(),
        to: encode_pubkey(&[1u8; 32]),
        units: 1_000_000,
        units_str: "1000000".into(),
        signature: "sig1".into(),
        status: "sending".into(),
        detail: String::new(),
        valid_until: 500,
        slot: Some(400),
        intent_id: "intent-1".into(),
        multisig: cfg.multisig.clone(),
        spending_limit: cfg.spending_limit.clone(),
        finalized: false,
        chain_id,
    })
    .unwrap();
    assert!(has_pending_topup());
    assert!(update_topup("sig1", "confirmed", "", false).unwrap());
    // confirmed 상태는 finalized 전이라도 expired·unknown 으로 되돌아가지 않는다.
    assert!(!update_topup("sig1", "expired", "", true).unwrap());
    assert!(!update_topup("sig1", "unknown", "", false).unwrap());
    assert!(update_topup("sig1", "confirmed", "", true).unwrap());
    assert!(!has_pending_topup());
    // 종결된 기록은 덮어쓰지 않는다
    assert!(!update_topup("sig1", "failed", "late", true).unwrap());
    assert_eq!(read_topups()[0].status, "confirmed");

    remove_config().unwrap();
    assert!(read_config().is_none());
}

#[test]
fn vault_file_chain_id_matches_only_canonical_names() {
    assert_eq!(vault_file_chain_id("vault.json"), Some(crate::policy::SOLANA_DEVNET_ID));
    assert_eq!(vault_file_chain_id("vault-a1.json"), Some(crate::policy::SOLANA_DEVNET_ID));
    assert_eq!(vault_file_chain_id("vault-a12.json"), Some(crate::policy::SOLANA_DEVNET_ID));
    assert_eq!(vault_file_chain_id("vault-101.json"), Some(crate::policy::SOLANA_MAINNET_ID));
    assert_eq!(vault_file_chain_id("vault-101-a1.json"), Some(crate::policy::SOLANA_MAINNET_ID));

    for bad in [
        "vault_topups.json",
        "vault_topups-101-a1.json",
        "vault-a0.json",
        "vault-a01.json",
        "vault-103.json",
        "vault-103-a1.json",
        "vault-101-a0.json",
        "vault-101-a01.json",
        "vault-999.json",
        "vault-999-a1.json",
        "vault.json.bak",
        "vault-backup.json",
    ] {
        assert_eq!(vault_file_chain_id(bad), None, "should reject {bad}");
    }
}

#[tokio::test]
async fn vault_config_is_isolated_per_account_with_account0_compat() {
    use crate::chain::with_pinned_chain;
    use crate::policy::{SOLANA_DEVNET_ID, SOLANA_MAINNET_ID};
    use crate::wallet::with_pinned_account;

    let _dir = crate::store::test_dir::use_temp("vault-per-account");
    let make_cfg = |seed_ms: u8, seed_sl: u8, label: &str, chain_id: u64| {
        let (ms, _) = multisig_pda(&[seed_ms; 32]).unwrap();
        let (vault, _) = vault_pda(&ms, 0).unwrap();
        let (sl, _) = spending_limit_pda(&ms, &[seed_sl; 32]).unwrap();
        VaultConfig {
            multisig: encode_pubkey(&ms),
            spending_limit: encode_pubkey(&sl),
            vault: encode_pubkey(&vault),
            vault_index: 0,
            label: label.into(),
            chain_id,
        }
    };

    // 계정 0은 기존 파일명(`vault.json` · `vault-101.json`) 유지, 계정 1+은 `-a1` 분리.
    let p_dev_0 = with_pinned_chain(SOLANA_DEVNET_ID, with_pinned_account(0, async { config_path().unwrap() })).await;
    let p_dev_1 = with_pinned_chain(SOLANA_DEVNET_ID, with_pinned_account(1, async { config_path().unwrap() })).await;
    let p_main_0 = with_pinned_chain(SOLANA_MAINNET_ID, with_pinned_account(0, async { config_path().unwrap() })).await;
    let p_main_1 = with_pinned_chain(SOLANA_MAINNET_ID, with_pinned_account(1, async { config_path().unwrap() })).await;
    assert_eq!(p_dev_0.file_name().unwrap(), "vault.json");
    assert_eq!(p_dev_1.file_name().unwrap(), "vault-a1.json");
    assert_eq!(p_main_0.file_name().unwrap(), "vault-101.json");
    assert_eq!(p_main_1.file_name().unwrap(), "vault-101-a1.json");

    let cfg0 = make_cfg(41, 42, "메인 계정 금고", SOLANA_MAINNET_ID);
    let cfg1 = make_cfg(51, 52, "서브 계정 금고", SOLANA_MAINNET_ID);
    assert!(!has_any_vault());

    // 계정 0에 금고 저장 -> 계정 1에서는 보이지 않아야 한다.
    with_pinned_chain(SOLANA_MAINNET_ID, with_pinned_account(0, async {
        write_config(&cfg0).unwrap();
        assert_eq!(read_config().unwrap(), cfg0);
    }))
    .await;
    assert!(has_any_vault());
    with_pinned_chain(SOLANA_MAINNET_ID, with_pinned_account(1, async {
        assert!(read_config().is_none());
        write_config(&cfg1).unwrap();
        assert_eq!(read_config().unwrap(), cfg1);
    }))
    .await;

    // 계정 1의 이름 수정이 계정 0을 덮어쓰지 않아야 한다.
    with_pinned_chain(SOLANA_MAINNET_ID, with_pinned_account(1, async {
        let r = rename_config("서브 운영 금고", SOLANA_MAINNET_ID, &cfg1.multisig, &cfg1.spending_limit).unwrap();
        assert_eq!(r.label, "서브 운영 금고");
    }))
    .await;
    with_pinned_chain(SOLANA_MAINNET_ID, with_pinned_account(0, async {
        assert_eq!(read_config().unwrap().label, "메인 계정 금고");
    }))
    .await;

    // 계정 0 금고 삭제 후에도 계정 1 금고는 유지되고 has_any_vault() 는 true 여야 한다.
    with_pinned_chain(SOLANA_MAINNET_ID, with_pinned_account(0, async {
        remove_config().unwrap();
        assert!(read_config().is_none());
    }))
    .await;
    assert!(has_any_vault());
    with_pinned_chain(SOLANA_MAINNET_ID, with_pinned_account(1, async {
        assert_eq!(read_config().unwrap().label, "서브 운영 금고");
        remove_config().unwrap();
        assert!(read_config().is_none());
    }))
    .await;
    assert!(!has_any_vault());

    assert!(check_expected_wallet("walletA", "walletA").is_ok());
    assert!(check_expected_wallet(" walletA ", "walletA").is_ok());
    assert!(check_expected_wallet("", "walletA").is_err());
    assert!(check_expected_wallet("   ", "walletA").is_err());
    assert!(check_expected_wallet("walletB", "walletA").is_err());
}

// 라이브 — 데브넷 Squads v4 에 `multisig_create_v2 + multisig_add_spending_limit + 금고 USDC ATA`
// 3명령 트랜잭션을 시뮬레이션한다 (`cargo test -- --ignored live_devnet_create_vault`).
#[tokio::test]
#[ignore]
async fn live_devnet_create_vault_simulation() {
    use super::rpc::{client, fetch_program_config};
    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    use serde_json::{json, Value};

    let rpc = "https://api.devnet.solana.com";
    let c = client().unwrap();
    let pc = fetch_program_config(&c, rpc).await.unwrap();
    let creator = parse_pubkey("CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5").unwrap();
    let create_kp = SolKeypair::generate_ephemeral();
    let sl_ck = SolKeypair::generate_ephemeral().public_key();
    let mint = parse_pubkey(USDC_MINT_DEVNET).unwrap();
    let latest = crate::solana::fetch_latest_blockhash(&c, rpc, crate::solana::GENESIS_DEVNET)
        .await
        .unwrap();

    let p = CreateDevnetVaultParams {
        creator,
        create_key: create_kp.public_key(),
        sl_create_key: sl_ck,
        treasury: pc.treasury,
        usdc_mint: mint,
        daily_limit_units: 10_000_000,
        period: Period::Day,
        blockhash: latest.blockhash,
    };
    let msg = build_create_devnet_vault_message(&p).unwrap();
    verify_create_devnet_vault_message(&msg, &p).unwrap();
    let mut tx = vec![2u8];
    tx.extend_from_slice(&[0u8; 128]);
    tx.extend_from_slice(&msg);

    let v = crate::solana::rpc_call(
        &c,
        rpc,
        "simulateTransaction",
        json!([B64.encode(&tx), {"encoding": "base64", "sigVerify": false, "commitment": "confirmed"}]),
    )
    .await
    .unwrap();
    eprintln!("create_devnet_vault sim: {v}");
    assert!(
        v.pointer("/value/err").is_some_and(Value::is_null),
        "Squads v4 데브넷 금고 생성 시뮬레이션 실패: {v}"
    );
}

// 라이브 — 데브넷 실존 USDC SpendingLimit 에서 `spending_limit_use` (필요 시 ATA 생성 포함)를 시뮬레이션한다.
// `cargo test -- --ignored live_devnet_spending_limit_use`
#[tokio::test]
#[ignore]
async fn live_devnet_spending_limit_use_simulation() {
    use super::rpc::{client, fetch_multisig, fetch_spending_limit};
    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    use serde_json::{json, Value};

    let rpc = "https://api.devnet.solana.com";
    let c = client().unwrap();
    let ms_s = std::env::var("BUDU_LIVE_VAULT_MS")
        .unwrap_or_else(|_| "8yRzwLfXnvxgDrjUyK8VuEgfTqcetU5HvTvYGAoWEwmy".into());
    let sl_s = std::env::var("BUDU_LIVE_VAULT_SL")
        .unwrap_or_else(|_| "1uGRVn6w2jZKDafjnWZwM1rfzpThATV6zPiZbZ2N3rH".into());
    let ms_pk = parse_pubkey(&ms_s).unwrap();
    let sl_pk = parse_pubkey(&sl_s).unwrap();

    let _ms = fetch_multisig(&c, rpc, &ms_s).await.unwrap();
    let sl = fetch_spending_limit(&c, rpc, &ms_pk, &sl_s).await.unwrap();
    let (vault_pk, _) = vault_pda(&ms_pk, sl.vault_index).unwrap();
    let member = sl.members[0];
    let mint = parse_pubkey(USDC_MINT_DEVNET).unwrap();
    let latest = crate::solana::fetch_latest_blockhash(&c, rpc, crate::solana::GENESIS_DEVNET)
        .await
        .unwrap();

    let p = TopupTxParams {
        multisig: ms_pk,
        spending_limit: sl_pk,
        vault: vault_pk,
        member_and_dest: member,
        mint,
        decimals: 6,
        units: 1,
        create_dest_ata: true,
        blockhash: latest.blockhash,
    };
    let msg = build_spending_limit_use_message(&p).unwrap();
    verify_spending_limit_use_message(&msg, &p).unwrap();
    let mut tx = vec![1u8];
    tx.extend_from_slice(&[0u8; 64]);
    tx.extend_from_slice(&msg);

    let v = crate::solana::rpc_call(
        &c,
        rpc,
        "simulateTransaction",
        json!([B64.encode(&tx), {"encoding": "base64", "sigVerify": false, "commitment": "confirmed"}]),
    )
    .await
    .unwrap();
    eprintln!("spending_limit_use sim: {v}");
    let logs = v
        .pointer("/value/logs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    assert!(
        logs.contains("Instruction: SpendingLimitUse"),
        "Squads SpendingLimitUse 명령이 진입하지 못함: {v}"
    );
    // 잔액이 실제로 있는 금고면 err == null, 잔액 0 인 공개 금고여도 SPL Token TransferChecked(insufficient funds)까지 도달해야 한다.
    let err_null = v.pointer("/value/err").is_some_and(Value::is_null);
    let reached_transfer = logs.contains("Instruction: TransferChecked");
    assert!(
        err_null || reached_transfer,
        "Squads SpendingLimitUse 검증 단계에서 실패: {v}"
    );
}
