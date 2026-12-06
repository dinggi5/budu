use super::*;

/// 기록을 잘라 낸 RPC 의 «없음» 은 만료로 믿지 않는다.
#[test]
fn expiry_needs_ledger_coverage() {
    assert!(ledger_covers(Some(100), 150));
    assert!(ledger_covers(Some(150), 150));
    assert!(!ledger_covers(Some(200), 150), "노드 기록이 서명 슬롯보다 뒤에서 시작");
    assert!(!ledger_covers(None, 150), "못 읽었으면 미룬다");
    assert!(!ledger_covers(None, 0), "슬롯 0(모름)은 원장 범위 증명 불가");
    assert!(covered(Seen::Cutoff, Some(999), 150), "서명 슬롯보다 이른 tx 까지 봤으면 노드 원장과 무관");
    assert!(!covered(Seen::Exhausted, Some(999), 150));
    assert!(!covered(Seen::Partial, Some(0), 150));
}

// finalized 확정 결과만 캐시하고 제네시스 해시로 구분한다.
#[test]
fn seen_cache_respects_genesis() {
    let tx = "seen-cache-test-tx";
    seen_put("gen-dev", tx, ("ours".into(), false));
    assert_eq!(seen_get("gen-dev", tx), Some(("ours".into(), false)));
    assert_eq!(seen_get("gen-main", tx), None);
}

#[test]
fn second_signature_and_failure_are_read() {
    let ok = json!({"transaction": {"signatures": ["FEE", "OURS"]}, "meta": {"err": null}});
    assert_eq!(second_sig_of(&ok, "FEE"), Some(("OURS".into(), false)));
    // 요청한 tx id 와 signatures[0] 이 다르면 거부.
    assert_eq!(second_sig_of(&ok, "OTHER"), None);
    // meta 나 meta.err 가 빠지면 성공으로 오판하지 않고 None.
    assert_eq!(second_sig_of(&json!({"transaction": {"signatures": ["FEE", "OURS"]}}), "FEE"), None);
    assert_eq!(second_sig_of(&json!({"transaction": {"signatures": ["FEE", "OURS"]}, "meta": {}}), "FEE"), None);
    let bad = json!({"transaction": {"signatures": ["FEE", "OURS"]}, "meta": {"err": {"InstructionError": [2, "Custom"]}}});
    assert_eq!(second_sig_of(&bad, "FEE"), Some(("OURS".into(), true)));
    // 서명이 하나뿐인 tx(입금 등)는 「우리 것 아님」 — 빈 서명으로 읽혀 캐시된다(판정을 막지 않는다).
    assert_eq!(second_sig_of(&json!({"transaction": {"signatures": ["FEE"]}, "meta": {"err": null}}), "FEE"), Some((String::new(), false)));
    assert_eq!(second_sig_of(&json!({"transaction": {}}), ""), None);
}

/// 🔴 만료 판정 실물: 서명만 하고 **아무 데도 안 보낸** 결제는 마지막 유효 높이가 확정된 뒤 `Expired` 로 닫힌다.
/// 그 전에는 None(판정 보류)이어야 한다. 1~2분 걸린다.
/// `cargo test --lib live_unsent_signature_expires -- --ignored --nocapture`
#[tokio::test]
#[ignore]
async fn live_unsent_signature_expires() {
    use crate::policy::SvmTerms;
    let c = reqwest::Client::new();
    let chain = crate::chain::SOLANA_DEVNET;
    let rpc = chain.default_rpc;
    let kp = crate::keys::keypair_for_account(
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
        0,
    )
    .unwrap();
    let terms = SvmTerms {
        network: crate::x402::caip2_of(chain.genesis_hash),
        asset: solana::USDC_MINT_DEVNET.into(),
        pay_to: "2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4".into(),
        amount: "10000".into(),
        fee_payer: "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5".into(),
        memo: None,
    };
    let (sig, lvh, slot) = with_pinned_chain(chain.chain_id, async {
        let mut pay = crate::x402::resolve_terms(&terms, &terms.pay_to, "0.01", kp.public_key()).unwrap();
        let lb = solana::fetch_latest_blockhash(&c, rpc, chain.genesis_hash).await.unwrap();
        pay.blockhash = lb.blockhash;
        let (_tx, sig) = crate::svm_x402::sign_payment(&kp, &pay).unwrap();
        (bs58::encode(sig).into_string(), lb.last_valid_block_height, lb.slot)
    })
    .await;
    let e = HistoryEntry {
        ts: crate::store::now_secs(),
        status: "signed".into(),
        detail: sig.clone(),
        from: kp.address(),
        valid_until: lvh,
        sign_slot: slot,
        amount: "0.01".into(),
        ..Default::default()
    };
    let height = || async {
        rpc_call(&c, rpc, "getBlockHeight", json!([{"commitment": "finalized"}]))
            .await
            .unwrap()
            .as_u64()
            .unwrap()
    };
    let h0 = height().await;
    let min_ledger = rpc_call(&c, rpc, "minimumLedgerSlot", json!([])).await.ok().and_then(|v| v.as_u64());
    println!("signed {sig}\nvalid until {lvh}, finalized now {h0}");
    assert_eq!(judge(&c, rpc, chain.genesis_hash, solana::USDC_MINT_DEVNET, &e, h0, min_ledger).await, None, "만료 전엔 보류");
    let mut verdict = None;
    for _ in 0..40 {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        let h = height().await;
        if h > lvh + EXPIRY_MARGIN {
            verdict = judge(&c, rpc, chain.genesis_hash, solana::USDC_MINT_DEVNET, &e, h, min_ledger).await;
            println!("finalized {h} > {lvh} → {verdict:?}");
            if verdict.is_some() {
                break;
            }
        }
    }
    assert_eq!(verdict, Some(Verdict::Expired));
}

/// 🔴 데브넷 실물: 판매자 tx id 의 signatures[1] 이 그때 저장한 우리 서명과 같고, 성공으로 읽힌다.
/// `cargo test --lib live_confirm_reads_devnet_payment -- --ignored --nocapture`
#[tokio::test]
#[ignore]
async fn live_confirm_reads_devnet_payment() {
    let c = reqwest::Client::new();
    let rpc = crate::chain::SOLANA_DEVNET.default_rpc;
    let gen = crate::chain::SOLANA_DEVNET.genesis_hash;
    // 실결제 — 판매자가 준 tx id.
    let tx = "5fe1Q947rzY4FZqwn5Ztwf2yc9rBzzpm63DstCzH4Rv4QzSHFMMZ1PvHfg3tMPqWCFJoNigjoV4NJTxdRTTfV5ur";
    let got = fetch_tx(&c, rpc, gen, tx, "confirmed").await.unwrap().unwrap();
    println!("signatures[1] = {}  failed = {}", got.0, got.1);
    assert!(!got.1);
    assert!(solana::is_signature(&got.0));
    // 그 서명을 우리 것으로 두고 ATA 목록에서 다시 찾는다(테스트 지갑 = abandon×11 about 계정 0).
    let owner = crate::keys::keypair_for_account(
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
        0,
    )
    .unwrap()
    .address();
    let ata = solana::associated_token_address(&owner, solana::USDC_MINT_DEVNET).unwrap();
    let (txs, seen) = list_ata(&c, rpc, &ata, 0, "finalized").await.unwrap(); // slot 모름 → 끝까지
    println!("ATA {ata}: {} txs, seen={seen:?}", txs.len());
    let found = find_ours(&c, rpc, gen, &txs, &got.0, "finalized").await;
    println!("found = {found:?}");
    assert!(matches!(found, Ok(Some((ref t, false))) if t == tx));
}
