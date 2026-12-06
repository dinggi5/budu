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
    let url = std::env::var("BUDU_PORT_URL").unwrap_or("http://localhost:4021/wave".into());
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
        let mut pay = resolve_terms(&terms, &terms.pay_to, "0.01", kp.public_key()).unwrap();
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
