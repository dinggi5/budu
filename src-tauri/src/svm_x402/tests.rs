use super::*;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::Value;

fn pk(s: &str) -> [u8; 32] {
    parse_pubkey(s).unwrap()
}

fn sign_payment_with_cu(kp: &SolKeypair, t: &PayTerms, cu_limit: u32) -> Result<(Vec<u8>, [u8; 64]), String> {
    let msg = build_message_with_cu(t, cu_limit)?;
    verify_message_with_cu(&msg, t, cu_limit)?;
    finish_signed_tx(kp, &msg)
}

fn golden() -> Vec<Value> {
    let v: Value = serde_json::from_str(include_str!("../svm_x402_golden.json")).unwrap();
    v["cases"].as_array().unwrap().clone()
}

fn terms_of(c: &Value, kp: &SolKeypair) -> PayTerms {
    PayTerms {
        fee_payer: pk(c["fee_payer"].as_str().unwrap()),
        owner: kp.public_key(),
        mint: pk(c["mint"].as_str().unwrap()),
        pay_to: pk(c["pay_to"].as_str().unwrap()),
        amount: c["amount"].as_str().unwrap().parse().unwrap(),
        decimals: c["decimals"].as_u64().unwrap() as u8,
        memo: c["memo"].as_str().unwrap().as_bytes().to_vec(),
        blockhash: pk(c["blockhash"].as_str().unwrap()),
    }
}

/// 🔴 정답지 — 공식 클라이언트(@x402/svm 2.30.0)가 같은 입력으로 만든 트랜잭션과 **서명까지 바이트 단위로 같다**.
/// 32바이트 이하 ASCII 메모는 실전 경로(`sign_payment`) 그대로 일치하고, 비ASCII·긴 메모는 공식 클라이언트가
/// 20,000 CU 고정으로 찍어 온체인에서 실패하므로(실측 100k+ CU) 기본 CU 직렬화 일치와 CU 필드만 상향한 재서명 바이트 일치를 둘 다 확인한다.
#[test]
fn matches_official_client_byte_for_byte() {
    for c in golden() {
        let seed = [c["seed_byte"].as_u64().unwrap() as u8; 32];
        let kp = SolKeypair::from_secret_bytes(&seed);
        let t = terms_of(&c, &kp);
        assert_eq!(kp.address(), c["owner"].as_str().unwrap(), "{}", c["name"]);
        let want = B64.decode(c["transaction_base64"].as_str().unwrap()).unwrap();
        let cu = cu_limit_for_memo(&t.memo).unwrap();
        if cu == CU_LIMIT {
            let (tx, _) = sign_payment(&kp, &t).unwrap();
            assert_eq!(tx, want, "{}", c["name"]);
        } else {
            let (compat_tx, _) = sign_payment_with_cu(&kp, &t, CU_LIMIT).unwrap();
            assert_eq!(compat_tx, want, "{} (wire compat)", c["name"]);
            // 공식 메시지에서 1번 명령의 CU u32 4바이트만 상향값으로 교체·재서명한 바이트와 정확히 일치해야 한다.
            let mut patched_msg = want[1 + 128..].to_vec();
            let old = CU_LIMIT.to_le_bytes();
            let pos = patched_msg.windows(5).position(|w| w[0] == IX_SET_CU_LIMIT && w[1..5] == old).unwrap() + 1;
            patched_msg[pos..pos + 4].copy_from_slice(&cu.to_le_bytes());
            let mut want_scaled = want[..1 + 64].to_vec();
            want_scaled.extend_from_slice(&kp.sign(&patched_msg));
            want_scaled.extend_from_slice(&patched_msg);
            let (tx, _) = sign_payment(&kp, &t).unwrap();
            assert_eq!(tx, want_scaled, "{} (scaled CU exact match)", c["name"]);
        }
    }
}

#[test]
fn cu_limit_scales_for_mandate_and_long_memos() {
    let (_, mut t) = base_terms();
    // 32B 이하 ASCII(난수 메모)는 공식 기본값 유지, 33B는 완만하게 상승
    assert_eq!(cu_limit_for_memo(b"budu-golden-1").unwrap(), CU_LIMIT);
    assert_eq!(cu_limit_for_memo(&[b'a'; 32]).unwrap(), CU_LIMIT);
    assert_eq!(cu_limit_for_memo(&[b'a'; 33]).unwrap(), 20_850);
    // 70B AI 예산 위임장 메모(`budu:<32hex>:<32hex>`) — devnet 실측 26,812 CU 이상 확보
    let mandate_memo = format!("budu:{}:{}", "a".repeat(32), "b".repeat(32)).into_bytes();
    assert_eq!(mandate_memo.len(), 70);
    assert_eq!(cu_limit_for_memo(&mandate_memo).unwrap(), 37_500);
    // 256B ASCII — devnet 실측 91,860 CU 이상 확보
    assert_eq!(cu_limit_for_memo(&[b'x'; MAX_MEMO_BYTES]).unwrap(), 121_200);
    // 비ASCII 한글 메모 — 실측 100k+ CU 확보, 상한(400k) 초과 과대 UTF-8 메모는 서명 전에 거절
    let ko_memo = "부산항 입항 준비 · invoice#42".as_bytes();
    assert_eq!(cu_limit_for_memo(ko_memo).unwrap(), 127_300);
    assert!(cu_limit_for_memo("가".repeat(85).as_bytes()).is_err());

    // 자체 검증기가 위임장 메모 트랜잭션의 CU 다운그레이드(20k)를 거절하는지 확인
    t.memo = mandate_memo;
    let ok_msg = build_message(&t).unwrap();
    verify_message(&ok_msg, &t).unwrap();
    let low_cu_msg = build_message_with_cu(&t, CU_LIMIT).unwrap();
    assert!(verify_message(&low_cu_msg, &t).is_err());

    // 과대 UTF-8 메모는 서명·조립 단계에서 거절
    let mut heavy = t.clone();
    heavy.memo = "가".repeat(85).into_bytes();
    assert!(build_message(&heavy).is_err());
}

fn base_terms() -> (SolKeypair, PayTerms) {
    let kp = SolKeypair::from_secret_bytes(&[7u8; 32]);
    let t = terms_of(&golden()[0], &kp);
    (kp, t)
}

#[test]
fn verify_rejects_any_tampering() {
    let (_, t) = base_terms();
    let msg = build_message(&t).unwrap();
    verify_message(&msg, &t).unwrap();
    // 한 바이트라도 바뀌면(블록해시 뒤쪽 명령 영역 전부) 통과하지 못한다 — 데이터·색인·길이 어느 것이든.
    let ix_start = 1 + 3 + 1 + 8 * 32 + 32;
    for i in ix_start..msg.len() {
        let mut bad = msg.clone();
        bad[i] ^= 0x01;
        assert!(verify_message(&bad, &t).is_err(), "바이트 {i} 변조가 통과했다");
    }
    // 조건이 다르면 같은 바이트도 실패
    let mut t2 = t.clone();
    t2.amount += 1;
    assert!(verify_message(&msg, &t2).is_err());
    let mut t3 = t.clone();
    t3.pay_to = pk("2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4");
    assert!(verify_message(&msg, &t3).is_err());
    let mut t4 = t.clone();
    t4.memo = b"other".to_vec();
    assert!(verify_message(&msg, &t4).is_err());
    let mut t5 = t.clone();
    t5.blockhash = [1u8; 32];
    assert!(verify_message(&msg, &t5).is_err());
    // 뒤에 바이트를 붙여도 실패
    let mut longer = msg.clone();
    longer.push(0);
    assert!(verify_message(&longer, &t).is_err());
}

#[test]
fn refuses_overlapping_accounts_and_bad_inputs() {
    let (kp, t) = base_terms();
    let mut self_pay = t.clone();
    self_pay.pay_to = t.owner;
    assert!(build_message(&self_pay).is_err());
    let mut fp_is_me = t.clone();
    fp_is_me.fee_payer = t.owner;
    assert!(build_message(&fp_is_me).is_err());
    let mut zero = t.clone();
    zero.amount = 0;
    assert!(build_message(&zero).is_err());
    let mut long = t.clone();
    long.memo = vec![b'a'; MAX_MEMO_BYTES + 1];
    assert!(build_message(&long).is_err());
    let mut nonutf = t.clone();
    nonutf.memo = vec![0xff, 0xfe];
    assert!(build_message(&nonutf).is_err());
    // 다른 키로는 서명하지 않는다
    let other = SolKeypair::from_secret_bytes(&[8u8; 32]);
    assert!(sign_payment(&other, &t).is_err());
    // 최대 memo 도 크기 안에 든다
    let mut max = t.clone();
    max.memo = vec![b'a'; MAX_MEMO_BYTES];
    assert!(sign_payment(&kp, &max).is_ok());
}

#[test]
fn random_memo_shape() {
    let a = random_memo();
    assert_eq!(a.len(), 32);
    assert!(a.iter().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    assert_ne!(a, random_memo());
}

#[test]
fn compact_u16_roundtrip() {
    for n in [0usize, 1, 127, 128, 255, 16_383, 16_384, 65_535] {
        let mut v = vec![];
        push_compact_u16(&mut v, n);
        assert_eq!(read_compact_u16(&v), Some((n, v.len())), "{n}");
    }
    assert_eq!(read_compact_u16(&[0x80, 0x00]), None); // 비정규
    assert_eq!(read_compact_u16(&[0x80]), None); // 잘림
    assert_eq!(read_compact_u16(&[0xff, 0xff, 0xff]), None);
}

#[test]
fn address_order_matches_collator_rules() {
    assert_eq!(addr_cmp("abc", "ABD"), Ordering::Less); // 1차는 대소문자 무시
    assert_eq!(addr_cmp("abc", "Abc"), Ordering::Less); // 같으면 소문자가 앞
    assert_eq!(addr_cmp("9zz", "Azz"), Ordering::Less); // 숫자 < 글자
    assert_eq!(addr_cmp("ab", "abc"), Ordering::Less);
}
