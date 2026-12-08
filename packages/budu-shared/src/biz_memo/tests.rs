use super::*;

#[test]
fn rfc7748_x25519_official_test_vector() {
    // RFC 7748 Section 6.1 Alice/Bob 키 교환 정답 벡터.
    let a_sk = [
        0x77, 0x07, 0x6d, 0x0a, 0x73, 0x18, 0xa5, 0x7d, 0x3c, 0x16, 0xc1, 0x72, 0x51, 0xb2, 0x66,
        0x45, 0xdf, 0x4c, 0x2f, 0x87, 0xeb, 0xc0, 0x99, 0x2a, 0xb1, 0x77, 0xfb, 0xa5, 0x1d, 0xb9,
        0x2c, 0x2a,
    ];
    let want_a_pk = [
        0x85, 0x20, 0xf0, 0x09, 0x89, 0x30, 0xa7, 0x54, 0x74, 0x8b, 0x7d, 0xdc, 0xb4, 0x3e, 0xf7,
        0x5a, 0x0d, 0xbf, 0x3a, 0x0d, 0x26, 0x38, 0x1a, 0xf4, 0xeb, 0xa4, 0xa9, 0x8e, 0xaa, 0x9b,
        0x4e, 0x6a,
    ];
    assert_eq!(public_from_secret(&a_sk), want_a_pk);
}

#[test]
fn x25519_seal_open_roundtrip_and_aad_binding() {
    let (pub_s, sec_s) = generate_keypair();
    assert!(pub_s.starts_with(PUB_PREFIX));
    assert!(sec_s.starts_with(SEC_PREFIX));
    assert!(parse_public_key(&sec_s).is_none());
    assert!(parse_secret_key(&pub_s).is_none());
    let pk = parse_public_key(&pub_s).unwrap();
    let sk = parse_secret_key(&sec_s).unwrap();

    let nonce = "0123456789abcdef0123456789abcdef";
    let mhash = "fedcba9876543210fedcba9876543210";
    let pt = r#"{"vessel":"HMM Algeciras","bl":"HDMU260412","invoice":"INV-2026-0881"}"#;
    let ct = seal_x25519(&pk, mhash, nonce, pt).unwrap();
    assert_eq!(open_x25519(&sk, mhash, nonce, &ct).unwrap(), pt);
    // nonce·위임장 해시가 바뀌면 AAD 검증 실패.
    assert!(open_x25519(&sk, "-", nonce, &ct).is_err());
    assert!(open_x25519(&sk, mhash, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &ct).is_err());
    // 다른 키로는 복호화 불가.
    let (_, other_sec) = generate_keypair();
    assert!(open_x25519(&parse_secret_key(&other_sec).unwrap(), mhash, nonce, &ct).is_err());
}

#[test]
fn build_and_parse_hash_and_x25519_memos() {
    let nonce = "0123456789abcdef0123456789abcdef";
    let mandate = r#"{"v":1,"kind":"budu.mandate","id":"m-1"}"#;
    let mhash = mandate_hash(mandate);

    // 1) SHA-256 해시 모드 (위임장 있음 / 없음)
    let hm = build_hash_memo(Some(mandate), nonce, "vessel=HMM Oslo;bl=HDMU-1").unwrap();
    let parsed = parse_budu_memo(&hm).unwrap();
    assert_eq!(parsed.mandate_hash, Some(mhash.as_str()));
    assert_eq!(parsed.nonce, nonce);
    let Some(BizAttachment::Hash(h)) = parsed.biz else { panic!("expected hash") };
    assert_eq!(h, biz_hash(nonce, "vessel=HMM Oslo;bl=HDMU-1").unwrap());
    assert_eq!(crate::agent_shared::parse_mandate_memo(&hm), Some((mhash.as_str(), nonce)));

    let hm_no_m = build_hash_memo(None, nonce, "invoice=INV-1").unwrap();
    let p_no_m = parse_budu_memo(&hm_no_m).unwrap();
    assert_eq!(p_no_m.mandate_hash, None);
    assert_eq!(crate::agent_shared::parse_mandate_memo(&hm_no_m), None);

    // 2) X25519 인라인 모드 (짧은 메타데이터 → 암호문 전체 온체인)
    let (pub_s, sec_s) = generate_keypair();
    let pk = parse_public_key(&pub_s).unwrap();
    let sk = parse_secret_key(&sec_s).unwrap();
    let short_pt = r#"{"vessel":"HMM Oslo","bl":"HDMU-2604"}"#;
    let (xm, overflow) = build_x25519_memo(Some(mandate), nonce, &pk, short_pt).unwrap();
    assert!(overflow.is_none());
    assert!(xm.len() <= MAX_ONCHAIN_BIZ_MEMO_BYTES);
    let px = parse_budu_memo(&xm).unwrap();
    assert_eq!(px.mandate_hash, Some(mhash.as_str()));
    let Some(BizAttachment::EncryptedInline(ct)) = px.biz else { panic!("expected inline") };
    assert_eq!(open_x25519(&sk, &mhash, nonce, ct).unwrap(), short_pt);

    // 3) X25519 대용량 모드 (450B 초과 → 온체인 :xh: 해시 + 번들 암호문)
    let big_pt = "A".repeat(400);
    let (xhm, overflow) = build_x25519_memo(None, nonce, &pk, &big_pt).unwrap();
    let ct_bundle = overflow.expect("large payload should spill to bundle");
    let pxh = parse_budu_memo(&xhm).unwrap();
    assert_eq!(pxh.mandate_hash, None);
    let Some(BizAttachment::EncryptedHash(ch)) = pxh.biz else { panic!("expected xh") };
    assert_eq!(ch, cipher_hash(&ct_bundle));
    assert_eq!(open_x25519(&sk, "-", nonce, &ct_bundle).unwrap(), big_pt);
}

#[test]
fn deterministic_web_cross_vector() {
    // JS `docs/test/verify.test.mjs` 와 같은 고정 입력·암호문으로 Rust ↔ WebCrypto 바이트 일치를 고정한다.
    let recipient_sk = [
        0x77, 0x07, 0x6d, 0x0a, 0x73, 0x18, 0xa5, 0x7d, 0x3c, 0x16, 0xc1, 0x72, 0x51, 0xb2, 0x66,
        0x45, 0xdf, 0x4c, 0x2f, 0x87, 0xeb, 0xc0, 0x99, 0x2a, 0xb1, 0x77, 0xfb, 0xa5, 0x1d, 0xb9,
        0x2c, 0x2a,
    ];
    let ephemeral_sk = [
        0x5d, 0xab, 0x08, 0x7e, 0x62, 0x4a, 0x8a, 0x4b, 0x79, 0xe1, 0x7f, 0x8b, 0x83, 0x80, 0x0e,
        0xe6, 0x6f, 0x3b, 0xb1, 0x29, 0x26, 0x18, 0xb6, 0xfd, 0x1c, 0x2f, 0x8b, 0x27, 0xff, 0x88,
        0xe0, 0xeb,
    ];
    let iv = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c];
    let recipient_pk = public_from_secret(&recipient_sk);
    let mtag = "fedcba9876543210fedcba9876543210";
    let nonce = "0123456789abcdef0123456789abcdef";
    let pt = r#"{"po":"PO-2026-0412","vessel":"HMM 부산"}"#;
    let ct = seal_x25519_with(&recipient_pk, mtag, nonce, pt, &ephemeral_sk, &iv).unwrap();
    let sec_s = format_secret_key(&recipient_sk);
    let pub_s = format_public_key(&recipient_pk);
    let bhash = biz_hash(nonce, pt).unwrap();
    let chash = cipher_hash(&ct);
    assert_eq!(pub_s, "budu-x25519-pub:hSDwCYkwp1R0i33ctD73Wg2_Og0mOBr066SpjqqbTmo");
    assert_eq!(sec_s, "budu-x25519-sec:dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo");
    assert_eq!(
        ct,
        "3p7bfXt9wbTTW2HC7OQ1Nz-DQ8hbeGdNrfx-FG-IK08BAgMEBQYHCAkKCwy37aAEgS2Y1It9XlFdEsq-F0Y-oJwpsvd48Bkh3h-JcRKzbFM2cTe7E9jd2U1ORXcZuRXQUpSaAg9Gjg"
    );
    assert_eq!(bhash, "7d9f3b00ca81a6f0f59f92e9fc6e2b157216c49b7c7d890ea60b7ce333e15d78");
    assert_eq!(chash, "2d5f1ab51b6035c495b7f0cb50d5e7919d2b132e5d35cd8468d9e916bf39a25f");
    assert_eq!(open_x25519(&recipient_sk, mtag, nonce, &ct).unwrap(), pt);
}

#[test]
fn rejects_low_order_public_keys_and_validates_biz_meta_strictly() {
    // 저위수 Curve25519 점(0, 1, p-1 등)은 저장·서명 전에 parse_public_key 에서 즉시 거절한다.
    let mut low1 = [0u8; 32];
    low1[0] = 1;
    let mut p_minus_1 = [0xffu8; 32];
    p_minus_1[0] = 0xec;
    p_minus_1[31] = 0x7f;
    for low in [[0u8; 32], low1, p_minus_1] {
        assert!(parse_public_key(&format_public_key(&low)).is_none());
    }
    // 비정규 X25519 공개키(상위 비트 255 설정 또는 >= p)도 영구 복호화 불가를 막기 위해 거절한다.
    let (pub_s, _) = generate_keypair();
    let mut non_canon_hi = parse_public_key(&pub_s).unwrap();
    non_canon_hi[31] |= 0x80;
    assert!(parse_public_key(&format_public_key(&non_canon_hi)).is_none());
    let mut eq_p = [0xffu8; 32];
    eq_p[0] = 0xed;
    eq_p[31] = 0x7f;
    assert!(parse_public_key(&format_public_key(&eq_p)).is_none());

    // 예쁘게 정렬된 JSON(줄바꿈·탭 포함)은 원문 바이트 그대로 보존한다.
    let pretty = "{\n\t\"po\": \"PO-1\",\n\t\"vessel\": \"HMM 부산\"\n}";
    assert_eq!(validate_biz_meta(pretty).unwrap(), pretty);
    assert_eq!(validate_biz_meta("   \n\t ").unwrap(), "");
    // 상한(2048B) 초과 · 공백 전용 초과 · BiDi · \r · 제어문자는 조용히 자르지 않고 거절한다.
    assert!(validate_biz_meta(&"a".repeat(MAX_BIZ_PLAINTEXT_BYTES + 1)).is_err());
    assert!(validate_biz_meta(&" ".repeat(MAX_BIZ_PLAINTEXT_BYTES + 1)).is_err());
    assert!(validate_biz_meta("\u{000C}").is_err());
    assert!(validate_biz_meta("po=1\r\n").is_err());
    assert!(validate_biz_meta("po=\u{202E}123").is_err());
    assert!(validate_biz_meta("po=1\u{0000}2").is_err());
}
