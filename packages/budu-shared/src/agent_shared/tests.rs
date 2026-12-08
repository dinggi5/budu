use super::*;
use ed25519_dalek::{Signer as _, SigningKey};

fn sign(k: &SigningKey, msg: &str) -> SignedNote {
    let m = offchain_message(msg.as_bytes()).unwrap();
    SignedNote {
        message: msg.into(),
        signer: bs58::encode(k.verifying_key().to_bytes()).into_string(),
        sig: bs58::encode(k.sign(&m).to_bytes()).into_string(),
    }
}

/// 공식 크레이트 테스트의 정답 바이트("Test Message", ASCII = 형식 0).
#[test]
fn offchain_matches_official_vector() {
    let got = offchain_message(b"Test Message").unwrap();
    let want: Vec<u8> = vec![
        255, 115, 111, 108, 97, 110, 97, 32, 111, 102, 102, 99, 104, 97, 105, 110, 0, 0, 12, 0, 84, 101, 115, 116, 32,
        77, 101, 115, 115, 97, 103, 101,
    ];
    assert_eq!(got, want);
    // 공식 테스트의 해시(sha256 전체 버퍼)도 같다.
    use sha2::Digest as _;
    let h = bs58::encode(sha2::Sha256::digest(&got)).into_string();
    assert_eq!(h, "HG5JydBGjtjTfD3sSn21ys5NTWPpXzmqifiGC2BVUjkD");
    // UTF-8 → 형식 1, 길이 35.
    let u = offchain_message("Тестовое сообщение".as_bytes()).unwrap();
    assert_eq!((u[17], u[18], u[19]), (1, 35, 0));
    assert_eq!(
        bs58::encode(sha2::Sha256::digest(&u)).into_string(),
        "6GXTveatZQLexkX4WeTpJ3E7uk1UojRXpKp43c4ArSun"
    );
    assert!(offchain_message(b"").is_none());
    assert!(offchain_message(&[0xff, 0xfe]).is_none());
    assert_eq!(offchain_message(&vec![b'a'; 2000]).unwrap()[17], 2);
}

fn mandate(k: &SigningKey, agent_key: &str, sellers: Vec<String>) -> SignedNote {
    let from = bs58::encode(k.verifying_key().to_bytes()).into_string();
    let m = MandateBody {
        v: 1,
        kind: MANDATE_KIND.into(),
        id: "m-1".into(),
        chain_id: 101,
        from,
        signer_role: "wallet".into(),
        agent: "claude-code".into(),
        agent_key: agent_key.into(),
        budget: "200000".into(),
        daily: "0".into(),
        sellers,
        expires_at: 2_000,
        issued_at: 1_000,
        prev: String::new(),
        revoked: false,
    };
    sign(k, &serde_json::to_string(&m).unwrap())
}

#[test]
fn source_evidence_extracts_and_rejects_mismatched_tx_or_hash() {
    let tx = "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";
    let hash = "a".repeat(64);
    let proof_hash = "b".repeat(64);
    let body = serde_json::json!({
        "source": "kma",
        "meta_receipt": {
            "v": 1,
            "verify_url": format!("https://dinggi5.github.io/budu/#tx={tx}&net=devnet"),
            "source_hash": hash,
            "source": "kma",
            "provider": "기상청 API허브 해양관측(sea_obs)",
            "collected_at": "2026-12-08T06:00:00.000Z",
            "raw_captured": true,
            "has_sample": false,
            "attestations": [{ "kind": "zktls", "verifier": "tlsn-v1", "proof_hash": proof_hash }]
        }
    })
    .to_string();
    let ev = extract_source_evidence(&body, tx, crate::policy::SOLANA_DEVNET_ID).expect("valid meta_receipt");
    assert_eq!(ev.source, "kma");
    assert_eq!(ev.source_hash, hash);
    assert!(ev.raw_captured);
    assert!(!ev.has_sample);
    assert_eq!(ev.attestations.len(), 1);
    assert_eq!(ev.attestations[0].kind, "zktls");
    // 체인 불일치(devnet verify_url 을 mainnet 으로 주장) 거부
    assert!(extract_source_evidence(&body, tx, crate::policy::SOLANA_MAINNET_ID).is_none());
    // 추가 파라미터(&p=...)가 붙은 verify_url 거부
    let with_extra = body.replace("&net=devnet", "&net=devnet&p=evilbundle");
    assert!(extract_source_evidence(&with_extra, tx, crate::policy::SOLANA_DEVNET_ID).is_none());
    // 정산 tx 가 다르면 verify_url 위조로 거부
    assert!(extract_source_evidence(&body, "OTHER_TX", crate::policy::SOLANA_DEVNET_ID).is_none());
    // 64자 hex 가 아닌 source_hash 거부
    let bad_hash = body.replace(&hash, "not-a-hash");
    assert!(extract_source_evidence(&bad_hash, tx, crate::policy::SOLANA_DEVNET_ID).is_none());
    // 혼합 브리핑(하위 sources 중 sample 포함) 시 has_sample 자동 감지
    let mixed = serde_json::json!({
        "meta_receipt": {
            "v": 1,
            "verify_url": format!("https://dinggi5.github.io/budu/#tx={tx}"),
            "source_hash": hash,
            "source": "busan-arrival-brief",
            "provider": "KMA · 샘플",
            "collected_at": "2026-12-08T06:00:00.000Z",
            "raw_captured": false,
            "sources": [{ "source": "kma" }, { "source": "sample" }]
        }
    })
    .to_string();
    let mixed_ev = extract_source_evidence(&mixed, tx, crate::policy::SOLANA_MAINNET_ID).expect("mixed brief");
    assert!(mixed_ev.has_sample);
    assert!(!mixed_ev.raw_captured);
    // 최상위 raw_captured 가 생략돼도 하위 sources 중 하나라도 raw_captured:false 면 false 로 전파
    let sub_not_raw = serde_json::json!({
        "meta_receipt": {
            "v": 1,
            "verify_url": format!("https://dinggi5.github.io/budu/#tx={tx}"),
            "source_hash": hash,
            "source": "busan-arrival-brief",
            "provider": "KMA",
            "collected_at": "2026-12-08T06:00:00.000Z",
            "sources": [{ "source": "kma", "raw_captured": true }, { "source": "khoa", "raw_captured": false }]
        }
    })
    .to_string();
    let sub_ev = extract_source_evidence(&sub_not_raw, tx, crate::policy::SOLANA_MAINNET_ID).expect("sub not raw");
    assert!(!sub_ev.raw_captured);
    // settle_tx 가 빈 영수증에 source_evidence 를 붙이면 source_evidence_valid 가 거절
    assert!(!source_evidence_valid(&sub_ev, "", crate::policy::SOLANA_MAINNET_ID));
}

fn receipt(k: &SigningKey, pay_to: &str, mandate: &str) -> SignedNote {
    let r = ReceiptBody {
        v: 1,
        kind: RECEIPT_KIND.into(),
        chain_id: 101,
        payment_sig: "sig".into(),
        settle_tx: String::new(),
        pay_to: pay_to.into(),
        amount: "10000".into(),
        method: "GET".into(),
        url: "https://port.example/wave".into(),
        received_at: 1_500,
        sha256: "ab".repeat(32),
        bytes: 10,
        content_type: "application/json".into(),
        job: "부산 입항".into(),
        mandate: mandate.into(),
        agent: "claude-code".into(),
        source_evidence: None,
    };
    sign(k, &serde_json::to_string(&r).unwrap())
}

#[test]
fn receipt_chain_verifies_and_rejects() {
    let wallet = SigningKey::from_bytes(&[1; 32]);
    let agent = SigningKey::from_bytes(&[2; 32]);
    let other = SigningKey::from_bytes(&[3; 32]);
    let ak = bs58::encode(agent.verifying_key().to_bytes()).into_string();
    let m = mandate(&wallet, &ak, vec!["SELLER".into()]);
    assert!(receipt_within(&m, &receipt(&agent, "SELLER", "m-1")).is_ok());
    // 다른 키로 서명한 영수증, 허용 밖 판매자, 다른 위임장 id
    assert_eq!(receipt_within(&m, &receipt(&other, "SELLER", "m-1")).unwrap_err(), "agent key");
    assert_eq!(receipt_within(&m, &receipt(&agent, "ELSE", "m-1")).unwrap_err(), "seller");
    assert_eq!(receipt_within(&m, &receipt(&agent, "SELLER", "m-2")).unwrap_err(), "mandate id");
    // 본문 한 글자만 바꿔도 서명이 깨진다
    let mut bad = m.clone();
    bad.message = bad.message.replace("200000", "900000");
    assert!(parse_mandate(&bad).is_none());
    // 서명자 ≠ from 이면 위임장이 아니다
    let forged = sign(&other, &m.message);
    assert!(parse_mandate(&forged).is_none());
}

#[test]
fn mandate_memo_round_trips_and_rejects_lookalikes() {
    let msg = r#"{"v":1,"kind":"budu.mandate"}"#;
    let nonce = "0123456789abcdef0123456789abcdef";
    let memo = mandate_memo(msg, nonce).unwrap();
    assert_eq!(memo.len(), 70);
    let (h, n) = parse_mandate_memo(&memo).unwrap();
    assert_eq!((h, n), (mandate_hash(msg).as_str(), nonce));
    // 원문 한 글자만 달라도 해시가 다르다
    assert_ne!(mandate_hash(msg), mandate_hash(&msg.replace('1', "2")));
    // 대문자·짧은 난수·접두 없음·칸 하나 더 — 전부 약속이 아니다
    assert!(mandate_memo(msg, &nonce.to_uppercase()).is_none());
    assert!(mandate_memo(msg, "abc").is_none());
    assert!(parse_mandate_memo(nonce).is_none());
    assert!(parse_mandate_memo(&format!("{memo}:x")).is_none());
    assert!(parse_mandate_memo(&memo.replacen("budu:", "BUDU:", 1)).is_none());
}

/// 저장소 뿌리(`docs/ARCHITECTURE.md` 가 있는 곳)의 `docs/test/vector.json` — 두 크레이트의 매니페스트 깊이가 달라 위로 찾는다.
fn vector_path() -> std::path::PathBuf {
    let mut d = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    while !d.join("docs/ARCHITECTURE.md").exists() {
        assert!(d.pop(), "저장소 뿌리를 못 찾음");
    }
    d.join("docs/test/vector.json")
}

/// 웹 검증 페이지와 같은 정답 — `docs/test/vector.json` 을 Rust 도 읽어 같은 결론을 내는지(교차 구현 고정).
#[test]
fn web_verifier_vector_agrees() {
    let path = vector_path();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let m: SignedNote = serde_json::from_value(v["mandate"].clone()).unwrap();
    let r: SignedNote = serde_json::from_value(v["receipt"].clone()).unwrap();
    assert!(parse_mandate(&m).is_some());
    assert!(receipt_within(&m, &r).is_ok());
    assert_eq!(mandate_hash(&m.message), v["mandate_hash"].as_str().unwrap());
    let memo = v["memo"].as_str().unwrap();
    assert_eq!(parse_mandate_memo(memo).unwrap().0, v["mandate_hash"].as_str().unwrap());
    let hdr = offchain_message(m.message.as_bytes()).unwrap();
    assert_eq!(hex(&hdr[..20]), v["mandate_offchain_head_hex"].as_str().unwrap());
}

/// 정답 파일을 다시 뜬다(키가 고정이라 결과도 고정). `cargo test -- --ignored write_web_vector`.
#[test]
#[ignore]
fn write_web_vector() {
    let wallet = SigningKey::from_bytes(&[11; 32]);
    let agent = SigningKey::from_bytes(&[22; 32]);
    let ak = bs58::encode(agent.verifying_key().to_bytes()).into_string();
    let seller = bs58::encode([33u8; 32]).into_string();
    let m = mandate(&wallet, &ak, vec![seller.clone()]);
    let mut r = receipt(&agent, &seller, "m-1");
    // 영수증의 결제 서명 칸을 진짜 모양(base58 64바이트)으로
    let body = r.message.replace(
        "\"payment_sig\":\"sig\"",
        &format!("\"payment_sig\":\"{}\"", bs58::encode([44u8; 64]).into_string()),
    );
    r = sign(&agent, &body);
    let memo = mandate_memo(&m.message, "0123456789abcdef0123456789abcdef").unwrap();
    let hdr = offchain_message(m.message.as_bytes()).unwrap();
    let v = serde_json::json!({
        "note": "budu web verifier cross-check vector — regenerate with `cargo test -- --ignored write_web_vector`",
        "mandate": m,
        "receipt": r,
        "mandate_hash": mandate_hash(&m.message),
        "memo": memo,
        "mandate_offchain_head_hex": hex(&hdr[..20]),
    });
    let path = vector_path();
    std::fs::write(path, serde_json::to_string_pretty(&v).unwrap() + "\n").unwrap();
}

#[test]
fn request_signature_covers_every_field() {
    let k = SigningKey::from_bytes(&[7; 32]);
    let svm = crate::policy::SvmTerms {
        network: "solana:x".into(),
        asset: "A".into(),
        pay_to: "P".into(),
        amount: "10000".into(),
        fee_payer: "F".into(),
        memo: None,
    };
    let f = ReqFields {
        id: "1",
        created: 10,
        kind: "x402-svm",
        token: "USDC",
        to: "P",
        amount: "0.01",
        memo: "m",
        resource: "https://a/b",
        chain_id: 101,
        account: 0,
        from: "ME",
        job: "j",
        svm: Some(&svm),
        tainted_from: "",
        taint_checked: false,
        biz_meta: "",
    };
    let a = AgentSig {
        id: "claude-code".into(),
        pubkey: bs58::encode(k.verifying_key().to_bytes()).into_string(),
        sig: bs58::encode(k.sign(&request_signing_bytes(&f).unwrap()).to_bytes()).into_string(),
    };
    assert!(verify_request(&f, &a));
    let changed = [
        ReqFields { amount: "0.02", ..f },
        ReqFields { to: "Q", ..f },
        ReqFields { job: "k", ..f },
        ReqFields { chain_id: 103, ..f },
        ReqFields { svm: None, ..f },
        ReqFields { tainted_from: "https://evil.example", ..f },
        ReqFields { taint_checked: true, ..f },
        ReqFields { taint_checked: true, tainted_from: "https://evil.example", ..f },
    ];
    for c in &changed {
        assert!(!verify_request(c, &a));
    }
    // 1.4.2+ 깨끗한 요청(taint_checked: true, tainted_from: "")도 구버전 서명과 바이트가 달라야 한다.
    let clean_v2 = ReqFields { taint_checked: true, ..f };
    let clean_sig = AgentSig {
        id: "claude-code".into(),
        pubkey: bs58::encode(k.verifying_key().to_bytes()).into_string(),
        sig: bs58::encode(k.sign(&request_signing_bytes(&clean_v2).unwrap()).to_bytes()).into_string(),
    };
    assert!(verify_request(&clean_v2, &clean_sig));
    assert!(!verify_request(&f, &clean_sig));
    assert!(!verify_request(&ReqFields { tainted_from: "https://evil.example", ..clean_v2 }, &clean_sig));

    // tainted_from 이 서명된 요청에서 출처를 지우거나 taint_checked 를 뒤집으면 서명 검증이 실패해야 한다.
    let tf = ReqFields { taint_checked: true, tainted_from: "https://source.example", ..f };
    let ta = AgentSig {
        id: "claude-code".into(),
        pubkey: bs58::encode(k.verifying_key().to_bytes()).into_string(),
        sig: bs58::encode(k.sign(&request_signing_bytes(&tf).unwrap()).to_bytes()).into_string(),
    };
    assert!(verify_request(&tf, &ta));
    assert!(!verify_request(&f, &ta));
    assert!(!verify_request(&clean_v2, &ta));
    assert!(!verify_request(&ReqFields { taint_checked: false, ..tf }, &ta));
    assert!(!verify_request(&ReqFields { tainted_from: "https://other.example", ..tf }, &ta));
    // biz_meta 변경·제거도 서명이 막는다.
    let bm = ReqFields { taint_checked: true, biz_meta: r#"{"vessel":"HMM Oslo"}"#, ..f };
    let bmsg = request_signing_bytes(&bm).unwrap();
    let ba = AgentSig {
        id: "claude-code".into(),
        pubkey: bs58::encode(k.verifying_key().to_bytes()).into_string(),
        sig: bs58::encode(k.sign(&bmsg).to_bytes()).into_string(),
    };
    assert!(verify_request(&bm, &ba));
    assert!(!verify_request(&ReqFields { biz_meta: "", ..bm }, &ba));
    assert!(!verify_request(&ReqFields { biz_meta: r#"{"vessel":"Other"}"#, ..bm }, &ba));
    // 칸 경계를 옮겨도 같은 바이트가 되지 않는다("ab"+"c" ≠ "a"+"bc")
    let x = request_message(&ReqFields { memo: "ab", resource: "c", ..f });
    let y = request_message(&ReqFields { memo: "a", resource: "bc", ..f });
    assert_ne!(x, y);
}

#[test]
fn receipt_within_checks_budget_daily_and_issued_at() {
    let wallet = SigningKey::from_bytes(&[11u8; 32]);
    let agent = SigningKey::from_bytes(&[22u8; 32]);
    let wallet_pk = bs58::encode(wallet.verifying_key().to_bytes()).into_string();
    let agent_pk = bs58::encode(agent.verifying_key().to_bytes()).into_string();
    let sign = |k: &SigningKey, pk: &str, json: String| SignedNote {
        signer: pk.into(),
        message: json.clone(),
        sig: bs58::encode(k.sign(&offchain_message(json.as_bytes()).unwrap()).to_bytes()).into_string(),
    };
    let mandate = MandateBody {
        v: 1,
        kind: MANDATE_KIND.into(),
        id: "m-1".into(),
        chain_id: 103,
        from: wallet_pk.clone(),
        signer_role: "wallet".into(),
        agent: "codex".into(),
        agent_key: agent_pk.clone(),
        budget: "2000000".into(),
        daily: "1500000".into(),
        sellers: vec!["Seller111".into()],
        expires_at: 2_000,
        issued_at: 1_000,
        prev: String::new(),
        revoked: false,
    };
    let m_note = sign(&wallet, &wallet_pk, serde_json::to_string(&mandate).unwrap());
    let make_r = |amount: &str, received_at: u64| {
        let rb = ReceiptBody {
            v: 1,
            kind: RECEIPT_KIND.into(),
            chain_id: 103,
            payment_sig: "psig".into(),
            settle_tx: "stx".into(),
            pay_to: "Seller111".into(),
            amount: amount.into(),
            method: "GET".into(),
            url: "https://seller.example/a".into(),
            received_at,
            sha256: "00".repeat(32),
            bytes: 10,
            content_type: "application/json".into(),
            job: String::new(),
            mandate: "m-1".into(),
            agent: "codex".into(),
            source_evidence: None,
        };
        sign(&agent, &agent_pk, serde_json::to_string(&rb).unwrap())
    };
    assert!(receipt_within(&m_note, &make_r("1500000", 1_000)).is_ok());
    assert_eq!(receipt_within(&m_note, &make_r("2000001", 1_000)).unwrap_err(), "budget");
    assert_eq!(receipt_within(&m_note, &make_r("1500001", 1_000)).unwrap_err(), "daily");
    assert_eq!(receipt_within(&m_note, &make_r("1000000", 399)).unwrap_err(), "before");
    assert_eq!(receipt_within(&m_note, &make_r("1000000", 2_601)).unwrap_err(), "expired");
}
