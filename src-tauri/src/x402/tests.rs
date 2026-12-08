use super::*;

const PAYTO: &str = "2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4";
const FEEPAYER: &str = "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5";

fn terms() -> SvmTerms {
    SvmTerms {
        network: caip2_of(crate::chain::SOLANA_DEVNET.genesis_hash),
        asset: solana::USDC_MINT_DEVNET.into(),
        pay_to: PAYTO.into(),
        amount: "10000".into(),
        fee_payer: FEEPAYER.into(),
        memo: Some("inv-1".into()),
    }
}

async fn on_devnet<F: std::future::Future>(f: F) -> F::Output {
    with_pinned_chain(crate::chain::SOLANA_DEVNET.chain_id, f).await
}

#[tokio::test]
async fn resolve_terms_matches_and_rejects() {
    on_devnet(async {
        let owner = [5u8; 32];
        let p = resolve_terms(&terms(), PAYTO, "0.01", owner).unwrap();
        assert_eq!(p.amount, 10_000);
        assert_eq!(p.memo, b"inv-1");
        assert_eq!(p.decimals, 6);
        // 사람이 본 금액·받는 주소와 하나라도 다르면 거절
        assert!(resolve_terms(&terms(), PAYTO, "0.02", owner).is_err());
        assert!(resolve_terms(&terms(), FEEPAYER, "0.01", owner).is_err());
        // 대소문자만 다른 주소도 다른 주소
        assert!(resolve_terms(&terms(), &PAYTO.to_lowercase(), "0.01", owner).is_err());
        for f in [
            |t: &mut SvmTerms| t.network = "solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp".into(),
            |t: &mut SvmTerms| t.asset = solana::USDC_MINT_MAINNET.into(),
            |t: &mut SvmTerms| t.fee_payer = "nope".into(),
            |t: &mut SvmTerms| t.amount = "0".into(),
            |t: &mut SvmTerms| t.amount = "+10000".into(),
            |t: &mut SvmTerms| t.amount = "1e4".into(),
            |t: &mut SvmTerms| t.memo = Some(String::new()),
            |t: &mut SvmTerms| t.memo = Some("a".repeat(MAX_MEMO_BYTES + 1)),
            |t: &mut SvmTerms| t.memo = Some("inv\u{202E}1".into()), // 방향 문자
            |t: &mut SvmTerms| t.memo = Some("inv\n1".into()),       // 제어 문자
            |t: &mut SvmTerms| t.memo = Some(format!("budu:{}:{}", "0".repeat(32), "1".repeat(32))), // 지갑의 약속 자리
        ] {
            let mut t = terms();
            f(&mut t);
            assert!(resolve_terms(&t, PAYTO, "0.01", owner).is_err());
        }
        // 수수료 지불자가 나 자신이면 거절
        let me = parse_pubkey(FEEPAYER).unwrap();
        assert!(resolve_terms(&terms(), PAYTO, "0.01", me).is_err());
        // memo 없으면 난수 hex 32자
        let mut t = terms();
        t.memo = None;
        assert_eq!(resolve_terms(&t, PAYTO, "0.01", owner).unwrap().memo.len(), 32);

        // 위임장 아래 + 판매자 메모 없음 → `budu:<위임장 해시>:<그 난수>`, 서명까지 통과
        let note = crate::agent_shared::SignedNote {
            message: r#"{"v":1,"kind":"budu.mandate","id":"m-1"}"#.into(),
            signer: PAYTO.into(),
            sig: "x".into(),
        };
        let mut p = resolve_terms(&t, PAYTO, "0.01", owner).unwrap();
        let nonce = String::from_utf8(p.memo.clone()).unwrap();
        commit_mandate(&mut p, &t, Some(&note));
        let memo = String::from_utf8(p.memo.clone()).unwrap();
        let (h, n) = crate::agent_shared::parse_mandate_memo(&memo).unwrap();
        assert_eq!((h, n), (crate::agent_shared::mandate_hash(&note.message).as_str(), nonce.as_str()));
        let kp = crate::keys::keypair_for_account(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
            0,
        )
        .unwrap();
        let mut p2 = resolve_terms(&t, PAYTO, "0.01", kp.public_key()).unwrap();
        commit_mandate(&mut p2, &t, Some(&note));
        assert!(svm_x402::sign_payment(&kp, &p2).is_ok());
        // 위임장 없으면 난수 그대로 · 판매자 메모가 있으면 판매자 메모 그대로
        let mut p = resolve_terms(&t, PAYTO, "0.01", owner).unwrap();
        let before = p.memo.clone();
        commit_mandate(&mut p, &t, None);
        assert_eq!(p.memo, before);
        let mut p = resolve_terms(&terms(), PAYTO, "0.01", owner).unwrap();
        commit_mandate(&mut p, &terms(), Some(&note));
        assert_eq!(p.memo, b"inv-1");
    })
    .await;
}

/// 🔴 **데브넷 실결제**. 네트워크·데모 판매자가 필요해 무시해 둔다:
///   `cd budu-port && npm start` 를 띄운 뒤
///   `cargo test --lib live_devnet_x402_payment -- --ignored --nocapture`
/// 지갑 = 공개 테스트 니모닉(abandon ×11 about)의 첫 계정(데브넷 USDC 0.24 남짓). ~/.budu 를 건드리지 않으려고 정책 껍데기
/// (한도·내역 파일) 대신 같은 순수 함수들(resolve_terms → 블록해시 → sign_payment)을 그대로 부른다.
#[tokio::test]
#[ignore]
async fn live_devnet_x402_payment() {
    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    use serde_json::{json, Value};
    let url = std::env::var("BUDU_PORT_URL").unwrap_or("http://localhost:4021/busan-arrival-brief".into());
    let http = reqwest::Client::new();
    let r = http.get(&url).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 402);
    let pr: Value = serde_json::from_slice(
        &B64.decode(r.headers()["payment-required"].to_str().unwrap()).unwrap(),
    )
    .unwrap();
    let req = pr["accepts"][0].clone();
    let terms = SvmTerms {
        network: req["network"].as_str().unwrap().into(),
        asset: req["asset"].as_str().unwrap().into(),
        pay_to: req["payTo"].as_str().unwrap().into(),
        amount: req["amount"].as_str().unwrap().into(),
        fee_payer: req["extra"]["feePayer"].as_str().unwrap().into(),
        memo: None,
    };
    let kp = crate::keys::keypair_for_account(
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
        0,
    )
    .unwrap();
    let signed_tx = on_devnet(async {
        let chain = active_chain();
        let mut pay = resolve_terms(&terms, &terms.pay_to, "0.06", kp.public_key()).unwrap();
        let lb = solana::fetch_latest_blockhash(&http, chain.default_rpc, chain.genesis_hash)
            .await
            .unwrap();
        pay.blockhash = lb.blockhash;
        svm_x402::sign_payment(&kp, &pay).unwrap()
    })
    .await;
    let (tx, sig) = signed_tx;
    let ours = bs58::encode(sig).into_string();
    let envelope = json!({"x402Version":2,"resource":pr["resource"],"accepted":req,
        "payload":{"transaction":B64.encode(&tx)}});
    let paid = http
        .get(&url)
        .header("PAYMENT-SIGNATURE", B64.encode(envelope.to_string()))
        .send()
        .await
        .unwrap();
    let status = paid.status().as_u16();
    let settle = paid
        .headers()
        .get("payment-response")
        .map(|h| String::from_utf8(B64.decode(h.to_str().unwrap()).unwrap()).unwrap());
    let body = paid.text().await.unwrap();
    println!("HTTP {status}\nPAYMENT-RESPONSE {settle:?}\nbody {body}\nours {ours}");
    assert_eq!(status, 200, "{body}");
    let settle: Value = serde_json::from_str(&settle.unwrap()).unwrap();
    assert_eq!(settle["success"], true);
    let txid = settle["transaction"].as_str().unwrap().to_string();
    // 판매자가 준 tx id 를 믿지 않고 체인에서 그 tx 의 signatures[1] 이 우리 서명인지 본다.
    let mut found = Value::Null;
    for _ in 0..20 {
        let v = solana::rpc_call(
            &http,
            crate::chain::SOLANA_DEVNET.default_rpc,
            "getTransaction",
            json!([txid, {"commitment":"confirmed","encoding":"json","maxSupportedTransactionVersion":0}]),
        )
        .await
        .unwrap();
        if !v.is_null() {
            found = v;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    println!("explorer https://explorer.solana.com/tx/{txid}?cluster=devnet");
    assert_eq!(found["transaction"]["signatures"][1], json!(ours));
    assert_eq!(found["meta"]["err"], Value::Null);
}

#[test]
fn caip2_is_genesis_prefix() {
    assert_eq!(caip2_of(solana::GENESIS_DEVNET), "solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1");
    assert_eq!(caip2_of(solana::GENESIS_MAINNET), "solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp");
}

#[tokio::test]
async fn commit_wallet_memo_handles_sha256_x25519_overflow_and_seller_memo() {
    on_devnet(async {
        let kp = crate::keys::keypair_for_account(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
            0,
        )
        .unwrap();
        let owner = kp.public_key();
        let mut t = terms();
        t.memo = None;
        let note = crate::agent_shared::SignedNote {
            message: r#"{"v":1,"kind":"budu.mandate","id":"m-1"}"#.into(),
            signer: PAYTO.into(),
            sig: "x".into(),
        };
        let mhash = crate::agent_shared::mandate_hash(&note.message);

        // 1) SHA-256 모드 — 온체인 :h:<sha256>, 서명 통과
        let sha_cfg = crate::biz_privacy::BizPrivacyConfig {
            mode: crate::biz_privacy::MODE_SHA256.into(),
            pubkey: String::new(),
        };
        let mut p = resolve_terms(&t, PAYTO, "0.01", owner).unwrap();
        let nonce = String::from_utf8(p.memo.clone()).unwrap();
        let overflow = commit_wallet_memo(&mut p, &t, Some(&note), r#"{"po":"PO-1"}"#, &sha_cfg).unwrap();
        assert!(overflow.is_none());
        let memo_str = String::from_utf8(p.memo.clone()).unwrap();
        let parsed = budu_shared::biz_memo::parse_budu_memo(&memo_str).unwrap();
        assert_eq!(parsed.mandate_hash, Some(mhash.as_str()));
        assert_eq!(parsed.nonce, nonce);
        assert!(matches!(parsed.biz, Some(budu_shared::biz_memo::BizAttachment::Hash(_))));
        assert!(svm_x402::sign_payment(&kp, &p).is_ok());

        // 2) X25519 인라인 모드 — 온체인 :x:<enc_b64>, 서명 통과, 감사 비밀키로 복호화 일치
        let (pub_s, sec_s) = budu_shared::biz_memo::generate_keypair();
        let sk = budu_shared::biz_memo::parse_secret_key(&sec_s).unwrap();
        let x_cfg = crate::biz_privacy::BizPrivacyConfig {
            mode: crate::biz_privacy::MODE_X25519.into(),
            pubkey: pub_s,
        };
        let mut p2 = resolve_terms(&t, PAYTO, "0.01", owner).unwrap();
        let nonce2 = String::from_utf8(p2.memo.clone()).unwrap();
        let overflow2 = commit_wallet_memo(&mut p2, &t, Some(&note), r#"{"vessel":"HMM Oslo"}"#, &x_cfg).unwrap();
        assert!(overflow2.is_none());
        let memo2 = String::from_utf8(p2.memo.clone()).unwrap();
        let parsed2 = budu_shared::biz_memo::parse_budu_memo(&memo2).unwrap();
        let Some(budu_shared::biz_memo::BizAttachment::EncryptedInline(ct)) = parsed2.biz else {
            panic!("expected inline x25519 memo");
        };
        assert_eq!(
            budu_shared::biz_memo::open_x25519(&sk, &mhash, &nonce2, ct).unwrap(),
            r#"{"vessel":"HMM Oslo"}"#
        );
        assert!(svm_x402::sign_payment(&kp, &p2).is_ok());

        // 3) X25519 120B 경계(256B 메모 상한 초과) → 온체인 :xh:<sha256> + 번들 암호문, build_message·서명 통과
        for big in ["X".repeat(120), "Y".repeat(380)] {
            let mut p3 = resolve_terms(&t, PAYTO, "0.01", owner).unwrap();
            let nonce3 = String::from_utf8(p3.memo.clone()).unwrap();
            let overflow3 = commit_wallet_memo(&mut p3, &t, None, &big, &x_cfg).unwrap().unwrap();
            let memo3 = String::from_utf8(p3.memo.clone()).unwrap();
            assert!(memo3.len() <= MAX_MEMO_BYTES);
            let parsed3 = budu_shared::biz_memo::parse_budu_memo(&memo3).unwrap();
            let Some(budu_shared::biz_memo::BizAttachment::EncryptedHash(ch)) = parsed3.biz else {
                panic!("expected xh memo");
            };
            assert_eq!(ch, budu_shared::biz_memo::cipher_hash(&overflow3));
            assert_eq!(budu_shared::biz_memo::open_x25519(&sk, "-", &nonce3, &overflow3).unwrap(), big);
            let msg = svm_x402::build_message(&p3).unwrap();
            svm_x402::verify_message(&msg, &p3).unwrap();
            assert!(svm_x402::sign_payment(&kp, &p3).is_ok());
        }

        // 4) X25519 공개키 오류·알 수 없는 모드·판매자 메모+SHA-256 은 서명 전에 닫힌 쪽으로 거부
        let bad_cfg = crate::biz_privacy::BizPrivacyConfig {
            mode: crate::biz_privacy::MODE_X25519.into(),
            pubkey: "not-a-key".into(),
        };
        let mut p4 = resolve_terms(&t, PAYTO, "0.01", owner).unwrap();
        assert!(commit_wallet_memo(&mut p4, &t, None, "po=1", &bad_cfg).is_err());
        let mut p5 = resolve_terms(&terms(), PAYTO, "0.01", owner).unwrap();
        assert!(commit_wallet_memo(&mut p5, &terms(), None, "po=1", &bad_cfg).is_err());
        let unknown_cfg = crate::biz_privacy::BizPrivacyConfig { mode: "rot13".into(), pubkey: String::new() };
        let mut p5b = resolve_terms(&t, PAYTO, "0.01", owner).unwrap();
        assert!(commit_wallet_memo(&mut p5b, &t, None, "po=1", &unknown_cfg).is_err());
        // 판매자 메모 + SHA-256 모드는 해시를 기록할 자리가 없으므로 거절
        let mut p5c = resolve_terms(&terms(), PAYTO, "0.01", owner).unwrap();
        assert!(commit_wallet_memo(&mut p5c, &terms(), None, "po=1", &sha_cfg).is_err());

        // 5) 판매자 메모 + X25519 — 온체인 메모 유지, 서명 후 payment_sig 로 묶은 번들 암호문 생성(실패 시 Err 전파)
        let mut p6 = resolve_terms(&terms(), PAYTO, "0.01", owner).unwrap();
        assert!(commit_wallet_memo(&mut p6, &terms(), Some(&note), "po=99", &x_cfg).unwrap().is_none());
        assert_eq!(p6.memo, b"inv-1");
        let seller_ct = seal_seller_biz_cipher(&terms(), "po=99", &x_cfg, "PAYSIG123").unwrap().unwrap();
        assert_eq!(budu_shared::biz_memo::open_x25519(&sk, "-", "PAYSIG123", &seller_ct).unwrap(), "po=99");
        assert!(seal_seller_biz_cipher(&terms(), "po=99", &sha_cfg, "PAYSIG123").is_err());
        assert!(seal_seller_biz_cipher(&terms(), "po=99", &bad_cfg, "PAYSIG123").is_err());
    })
    .await;
}
