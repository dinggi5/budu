use super::*;
use serde_json::{json, Value};

#[test]
fn pubkey_roundtrip_and_rejects() {
    let k = parse_pubkey(TOKEN_PROGRAM_ID).unwrap();
    assert_eq!(encode_pubkey(&k), TOKEN_PROGRAM_ID);
    assert_eq!(parse_pubkey(&format!("  {TOKEN_PROGRAM_ID}\n")), Some(k));
    assert!(parse_pubkey("").is_none());
    assert!(parse_pubkey("0x036CbD53842c5426634e7929541eC2318f3dCF7e").is_none()); // EVM 주소
    assert!(parse_pubkey("1111").is_none()); // 길이 틀림
    assert!(parse_pubkey("Tokenkeg0").is_none()); // base58 에 없는 글자 0
}

#[test]
fn ata_is_off_curve_and_deterministic() {
    let owner = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk";
    let a = associated_token_address(owner, USDC_MINT_DEVNET).unwrap();
    assert_eq!(a, associated_token_address(owner, USDC_MINT_DEVNET).unwrap());
    assert!(!is_on_curve(&parse_pubkey(&a).unwrap()));
    assert_ne!(a, associated_token_address(owner, USDC_MINT_MAINNET).unwrap());
    assert!(associated_token_address("nope", USDC_MINT_DEVNET).is_none());
    // Token-2022 ATA 는 기존 SPL Token ATA 와 다른 주소여야 한다.
    let a22 = associated_token_address_for_program(owner, USDC_MINT_MAINNET, TOKEN_2022_PROGRAM_ID).unwrap();
    assert_ne!(a22, associated_token_address(owner, USDC_MINT_MAINNET).unwrap());
    assert!(!is_on_curve(&parse_pubkey(&a22).unwrap()));
}

#[test]
fn mint_info_parsing() {
    let spl = json!({
        "value": {
            "owner": TOKEN_PROGRAM_ID,
            "data": {"parsed": {"type": "mint", "info": {"decimals": 6}}}
        }
    });
    assert_eq!(
        parse_mint_info(&spl).unwrap(),
        MintInfo { decimals: 6, program: TOKEN_PROGRAM_ID.into(), ata_space: 165, unsupported_send_reason: None }
    );
    let t22 = json!({
        "value": {
            "owner": TOKEN_2022_PROGRAM_ID,
            "space": 82,
            "data": {"parsed": {"type": "mint", "info": {"decimals": 6}}}
        }
    });
    assert_eq!(
        parse_mint_info(&t22).unwrap(),
        MintInfo { decimals: 6, program: TOKEN_2022_PROGRAM_ID.into(), ata_space: 170, unsupported_send_reason: None }
    );
    // 존재하지 않는 계정 · 민트가 아닌 계정 · 다른 프로그램 거부
    assert!(parse_mint_info(&json!({"value": null})).is_err());
    assert!(parse_mint_info(&json!({"value": {"owner": TOKEN_PROGRAM_ID, "data": {"parsed": {"type": "account", "info": {"decimals": 6}}}}})).is_err());
    assert!(parse_mint_info(&json!({"value": {"owner": "11111111111111111111111111111111", "data": {"parsed": {"type": "mint", "info": {"decimals": 6}}}}})).is_err());
}

#[test]
fn owner_token_balances_sums_aux_accounts_and_preserves_ui_amount() {
    let owner = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk";
    let resp = json!({
        "value": [
            {"account": {"owner": TOKEN_PROGRAM_ID, "data": {"parsed": {"info": {
                "owner": owner, "mint": "MINT_A",
                "tokenAmount": {"amount": "1500000", "uiAmountString": "1.5"}
            }}}}},
            {"account": {"owner": TOKEN_PROGRAM_ID, "data": {"parsed": {"info": {
                "owner": owner, "mint": "MINT_A",
                "tokenAmount": {"amount": "500000", "uiAmountString": "0.5"}
            }}}}},
            {"account": {"owner": TOKEN_2022_PROGRAM_ID, "data": {"parsed": {"info": {
                "owner": owner, "mint": "MINT_SCALED",
                "tokenAmount": {"amount": "10000000", "uiAmountString": "20"}
            }}}}},
            {"account": {"owner": TOKEN_2022_PROGRAM_ID, "data": {"parsed": {"info": {
                "owner": owner, "mint": "MINT_SCALED",
                "tokenAmount": {"amount": "0", "uiAmountString": "0"}
            }}}}}
        ]
    });
    let mut by_mint = std::collections::HashMap::new();
    collect_owner_token_balances(&resp, owner, TOKEN_PROGRAM_ID, &mut by_mint).unwrap();
    collect_owner_token_balances(&resp, owner, TOKEN_2022_PROGRAM_ID, &mut by_mint).unwrap();
    // 보조 계정 2개 합산: 1.5 + 0.5 = 2
    assert_eq!(by_mint.get("MINT_A"), Some(&(2_000_000u128, Some("2".into()), 2usize)));
    // Token-2022 ScaledUiAmount 계정은 빈 보조 계정이 함께 있어도 uiAmountString("20") 보존
    assert_eq!(by_mint.get("MINT_SCALED"), Some(&(10_000_000u128, Some("20".into()), 1usize)));
}

#[test]
fn units_format() {
    assert_eq!(format_units(0, 6), "0.000000");
    assert_eq!(format_units(1_500_000, 6), "1.500000");
    assert_eq!(format_units(10_000, 6), "0.010000");
    assert_eq!(format_units(1_000_000_000, 9), "1.000000000");
    assert_eq!(format_units(u64::MAX, 9), "18446744073.709551615");
    assert_eq!(format_units(7, 0), "7");
}

#[test]
fn rpc_response_parsing() {
    assert_eq!(
        parse_rpc_response(json!({"jsonrpc":"2.0","id":1,"result":"abc"})).unwrap(),
        json!("abc")
    );
    match parse_rpc_response(
        json!({"jsonrpc":"2.0","id":1,"error":{"code":-32602,"message":"bad"}}),
    ) {
        Err(RpcError::Rpc { code, message }) => {
            assert_eq!(code, -32602);
            assert_eq!(message, "bad");
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        parse_rpc_response(json!({"jsonrpc":"2.0","id":1})),
        Err(RpcError::Shape(_))
    ));
    assert_eq!(
        lamports_from(&json!({"context":{"slot":1},"value":2_039_280})).unwrap(),
        2_039_280
    );
    assert!(lamports_from(&json!({"value":"x"})).is_err());
}

fn token_account(owner: &str, mint: &str, prog: &str, dec: u64, amount: &str) -> Value {
    json!({"context":{"slot":1},"value":{
        "owner": prog, "lamports": 2_039_280, "executable": false,
        "data": {"program":"spl-token","space":165,"parsed":{"type":"account","info":{
            "mint": mint, "owner": owner, "state":"initialized", "isNative": false,
            "tokenAmount": {"amount": amount, "decimals": dec, "uiAmountString":"x"}
        }}}
    }})
}

#[test]
fn token_balance_null_is_zero_and_checks_fields() {
    let o = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk";
    let m = USDC_MINT_DEVNET;
    assert_eq!(
        token_units_from(&json!({"context":{"slot":1},"value":null}), o, m, 6).unwrap(),
        0
    );
    assert_eq!(
        token_units_from(&token_account(o, m, TOKEN_PROGRAM_ID, 6, "12000000"), o, m, 6)
            .unwrap(),
        12_000_000
    );
    // 남의 계정·딴 민트·Token-2022·decimals 틀림·amount 깨짐 = 0 이 아니라 오류
    assert!(token_units_from(&token_account(m, m, TOKEN_PROGRAM_ID, 6, "1"), o, m, 6).is_err());
    assert!(token_units_from(&token_account(o, o, TOKEN_PROGRAM_ID, 6, "1"), o, m, 6).is_err());
    assert!(token_units_from(
        &token_account(o, m, "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb", 6, "1"),
        o,
        m,
        6
    )
    .is_err());
    assert!(token_units_from(&token_account(o, m, TOKEN_PROGRAM_ID, 9, "1"), o, m, 6).is_err());
    assert!(token_units_from(&token_account(o, m, TOKEN_PROGRAM_ID, 6, "-1"), o, m, 6).is_err());
    assert!(token_units_from(&json!({"context":{}}), o, m, 6).is_err());
}

// ATA 정답지 — 데브넷 USDC 실거래(getTransaction 의 postTokenBalances: 소유자 → 토큰 계정)에서 떠 온 쌍.
// 우리 PDA 계산이 체인 위 실제 ATA 와 같아야 잔액 조회(지금)와 TransferChecked 받는 계정이 맞는다.
#[test]
fn ata_matches_devnet_onchain_accounts() {
    for (owner, ata) in [
        ("AYG63YgrKLbp9B23ntcRemU8kSD7rZ7cNFGDo8DbEfTd", "2cDia1Ga9XDBGWVyFmaqiE7FKMDEtcy3xoRCW7B7S4es"),
        ("FLUKaShMGJz2E3yy2kqqvQL3Sk1dWEVGRCa8fVRy93QX", "9k5eMQU6sGaeSBCubw6ykezVFp2stSSnUsJ7YaRPqUkA"),
        ("8sh86hmWL4ka7U44dFn3U72ZagLsAME4iRMwajfgR8QT", "8CvwyW7amb4MB547dqWh633vsKPTiQrmDsKxn3p2Jcn3"),
    ] {
        assert_eq!(associated_token_address(owner, USDC_MINT_DEVNET).unwrap(), ata, "{owner}");
    }
}

#[test]
fn latest_blockhash_parsing_and_signature_shape() {
    let ok = json!({"context":{"slot":1},"value":{"blockhash":"EZ3rST5dvHmbanh75jc4PuLfV96vp9fEYBVeNk4FfM1k","lastValidBlockHeight":291470237u64}});
    let lb = latest_blockhash_from(&ok).unwrap();
    assert_eq!(lb.last_valid_block_height, 291_470_237);
    assert_eq!(lb.slot, 1);
    assert_eq!(encode_pubkey(&lb.blockhash), "EZ3rST5dvHmbanh75jc4PuLfV96vp9fEYBVeNk4FfM1k");
    assert!(latest_blockhash_from(&json!({"value":{"blockhash":"x","lastValidBlockHeight":1}})).is_err());
    assert!(latest_blockhash_from(&json!({"value":{"blockhash":"EZ3rST5dvHmbanh75jc4PuLfV96vp9fEYBVeNk4FfM1k"}})).is_err());
    let sig = bs58::encode([9u8; 64]).into_string();
    assert!(is_signature(&sig));
    assert!(!is_signature(TOKEN_PROGRAM_ID)); // 32바이트 = 주소
    assert!(!is_signature(&format!("0x{}", "ab".repeat(32))));
    assert!(!is_signature("https://evil.example/x"));
    assert!(!is_signature(""));
}

#[test]
fn cluster_names() {
    assert_eq!(cluster_name_of(GENESIS_DEVNET), Some("devnet"));
    assert_eq!(cluster_name_of(GENESIS_MAINNET), Some("mainnet-beta"));
    assert_eq!(cluster_name_of("x"), None);
    // CAIP-2 값 = genesis 앞 32자
    assert_eq!(&GENESIS_DEVNET[..32], "EtWTRABZaYq6iMfeYKouRu166VU2xqa1");
    assert_eq!(&GENESIS_MAINNET[..32], "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp");
}

#[test]
fn parse_owned_token_accounts_filters_zero_frozen_and_detects_ata() {
    let owner = "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5";
    let usdt = "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB";
    let pyusd = "2b1kV6DkPAnxd5ixfnxCpjxmKwqjjaYmCZfHsFu24GXo";
    let usdt_ata = associated_token_address_for_program(owner, usdt, TOKEN_PROGRAM_ID).unwrap();
    let pyusd_ata = associated_token_address_for_program(owner, pyusd, TOKEN_2022_PROGRAM_ID).unwrap();

    let spl_resp = json!({
        "value": [
            {
                "pubkey": usdt_ata,
                "account": {
                    "owner": TOKEN_PROGRAM_ID,
                    "space": 165,
                    "data": {"parsed": {"info": {
                        "owner": owner, "mint": usdt, "state": "initialized",
                        "tokenAmount": {"amount": "2500000", "decimals": 6, "uiAmountString": "2.5"}
                    }}}
                }
            },
            {
                "pubkey": "2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4",
                "account": {
                    "owner": TOKEN_PROGRAM_ID,
                    "space": 165,
                    "data": {"parsed": {"info": {
                        "owner": owner, "mint": usdt, "state": "initialized",
                        "tokenAmount": {"amount": "0", "decimals": 6, "uiAmountString": "0"}
                    }}}
                }
            },
            {
                "pubkey": "3wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4",
                "account": {
                    "owner": TOKEN_PROGRAM_ID,
                    "space": 165,
                    "data": {"parsed": {"info": {
                        "owner": owner, "mint": usdt, "state": "frozen",
                        "tokenAmount": {"amount": "999", "decimals": 6, "uiAmountString": "0.000999"}
                    }}}
                }
            }
        ]
    });
    let spl = parse_owned_token_accounts(&spl_resp, owner, TOKEN_PROGRAM_ID).unwrap();
    assert_eq!(spl.len(), 1);
    assert_eq!(spl[0].mint, usdt);
    assert_eq!(spl[0].raw, 2_500_000);
    assert_eq!(spl[0].display, "2.500000");
    assert!(spl[0].is_ata);

    let t22_resp = json!({
        "value": [{
            "pubkey": pyusd_ata,
            "account": {
                "owner": TOKEN_2022_PROGRAM_ID,
                "space": 170,
                "data": {"parsed": {"info": {
                    "owner": owner, "mint": pyusd, "state": "initialized",
                    // ScaledUiAmount 처럼 uiAmountString 이 raw 와 달라도 format_units(raw, decimals) 를 사용한다.
                    "tokenAmount": {"amount": "1000000", "decimals": 6, "uiAmountString": "2"}
                }}}
            }
        }]
    });
    let t22 = parse_owned_token_accounts(&t22_resp, owner, TOKEN_2022_PROGRAM_ID).unwrap();
    assert_eq!(t22.len(), 1);
    assert_eq!(t22[0].program, TOKEN_2022_PROGRAM_ID);
    assert_eq!(t22[0].display, "1.000000");
    assert!(t22[0].is_ata);
}

#[test]
fn token2022_mint_extensions_compute_exact_ata_space_and_reject_unsafe() {
    let make_mint = |exts: serde_json::Value| {
        json!({
            "value": {
                "owner": TOKEN_2022_PROGRAM_ID,
                "data": {"parsed": {"type": "mint", "info": {
                    "decimals": 6,
                    "extensions": exts
                }}}
            }
        })
    };

    // PYUSD 스타일: 0 bps transferFeeConfig + null transferHook + metadataPointer + permanentDelegate
    let pyusd = parse_mint_info(&make_mint(json!([
        {"extension": "permanentDelegate", "state": {"delegate": "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5"}},
        {"extension": "metadataPointer", "state": {}},
        {"extension": "transferFeeConfig", "state": {
            "olderTransferFee": {"transferFeeBasisPoints": 0, "maximumFee": 0},
            "newerTransferFee": {"transferFeeBasisPoints": 0, "maximumFee": 0}
        }},
        {"extension": "transferHook", "state": {"programId": null}}
    ])))
    .unwrap();
    assert_eq!(pyusd.ata_space, 187); // 165 + 1 + 4(ImmutableOwner) + 12(TransferFeeAmount) + 5(TransferHookAccount)
    assert_eq!(pyusd.unsupported_send_reason, None);

    // 확장 없는 기본 Token-2022 민트(space == 82): 165 + 1 + 4 = 170
    let plain_t22 = parse_mint_info(&json!({
        "value": {
            "owner": TOKEN_2022_PROGRAM_ID,
            "space": 82,
            "data": {"parsed": {"type": "mint", "info": {"decimals": 6, "extensions": []}}}
        }
    })).unwrap();
    assert_eq!(plain_t22.ata_space, 170);
    assert_eq!(plain_t22.unsupported_send_reason, None);

    // Agave 가 TLV 해석 실패로 extensions 를 생략한 확장 민트(space > 82): fail-closed 차단
    let unparsed_t22 = parse_mint_info(&json!({
        "value": {
            "owner": TOKEN_2022_PROGRAM_ID,
            "space": 250,
            "data": {"parsed": {"type": "mint", "info": {"decimals": 6}}}
        }
    })).unwrap();
    assert!(unparsed_t22.unsupported_send_reason.as_deref().unwrap_or("").contains("unparsed"));

    // Pausable(paused=false) + defaultAccountState(initialized): PausableAccount TLV(4바이트) 포함 174바이트
    let pausable_ok = parse_mint_info(&make_mint(json!([
        {"extension": "pausable", "state": {"paused": false}},
        {"extension": "defaultAccountState", "state": {"accountState": "initialized"}}
    ]))).unwrap();
    assert_eq!(pausable_ok.ata_space, 174);
    assert_eq!(pausable_ok.unsupported_send_reason, None);

    // 송금 불가 확장들: 활성 수수료 · 활성/손상 훅 · 배율 · 이자 · 비전송 · 동결 · 일시정지 · 알 수 없는 확장
    for (exts, expected_substr) in [
        (json!([{"extension": "scaledUiAmount", "state": {"multiplier": "2"}}]), "scaledUiAmount"),
        (json!([{"extension": "interestBearingConfig", "state": {"currentRate": 500}}]), "interestBearingConfig"),
        (json!([{"extension": "nonTransferable", "state": {}}]), "nonTransferable"),
        (json!([{"extension": "transferFeeConfig", "state": {
            "olderTransferFee": {"transferFeeBasisPoints": 0, "maximumFee": 0},
            "newerTransferFee": {"transferFeeBasisPoints": 50, "maximumFee": 5000}
        }}]), "transferFeeConfig"),
        (json!([{"extension": "transferHook", "state": {"programId": "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5"}}]), "transferHook"),
        (json!([{"extension": "transferHook", "state": {"programId": ""}}]), "transferHook"),
        (json!([{"extension": "transferHook"}]), "transferHook"),
        (json!([{"extension": "defaultAccountState", "state": {"accountState": "frozen"}}]), "defaultAccountState"),
        (json!([{"extension": "pausable", "state": {"paused": true}}]), "pausable"),
        (json!([{"extension": "brandNewFutureExt", "state": {}}]), "brandNewFutureExt"),
    ] {
        let info = parse_mint_info(&make_mint(exts)).unwrap();
        let reason = info.unsupported_send_reason.expect("should reject unsafe extension");
        assert!(reason.contains(expected_substr), "expected {expected_substr} in {reason}");
    }
}

#[test]
fn token2022_destination_memo_transfer_is_rejected() {
    let owner = "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5";
    let mint = "2b1kV6DkPAnxd5ixfnxCpjxmKwqjjaYmCZfHsFu24GXo";
    let acct = |exts: serde_json::Value| {
        json!({
            "owner": TOKEN_2022_PROGRAM_ID,
            "space": 175,
            "data": {"parsed": {"info": {
                "owner": owner, "mint": mint, "state": "initialized",
                "tokenAmount": {"amount": "0", "decimals": 6},
                "extensions": exts
            }}}
        })
    };
    assert!(parse_token_account_exists(
        &acct(json!([{"extension": "immutableOwner"}, {"extension": "memoTransfer", "state": {"requireIncomingTransferMemos": false}}])),
        owner, mint, 6, TOKEN_2022_PROGRAM_ID
    ).unwrap());
    let err = parse_token_account_exists(
        &acct(json!([{"extension": "memoTransfer", "state": {"requireIncomingTransferMemos": true}}])),
        owner, mint, 6, TOKEN_2022_PROGRAM_ID
    ).unwrap_err();
    assert!(err.contains("memo"));
    // 해석 실패·미지원 수신자 확장 및 space > 165 확장 생략 계정은 fail-closed 거부
    assert!(parse_token_account_exists(
        &acct(json!([{"extension": "unparseableExtension"}])),
        owner, mint, 6, TOKEN_2022_PROGRAM_ID
    ).is_err());
    assert!(parse_token_account_exists(
        &json!({
            "owner": TOKEN_2022_PROGRAM_ID,
            "space": 180,
            "data": {"parsed": {"info": {
                "owner": owner, "mint": mint, "state": "initialized",
                "tokenAmount": {"amount": "0", "decimals": 6}
            }}}
        }),
        owner, mint, 6, TOKEN_2022_PROGRAM_ID
    ).is_err());
}
