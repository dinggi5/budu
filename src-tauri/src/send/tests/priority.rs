// 우선순위 수수료 — 단계·수수료 계산, 붙인 메시지의 바이트, 자체 검증.

use super::*;

const TO: &str = "2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4";
/// Compute Budget 프로그램 주소의 32바이트 — base58 을 따로 풀어 적은 값(우리 파싱과 독립인 정답).
const BUDGET_KEY: [u8; 32] = [
    3, 6, 70, 111, 229, 33, 23, 50, 255, 236, 173, 186, 114, 195, 155, 231, 188, 140, 229, 187, 197, 247, 18, 107, 44, 67,
    155, 58, 64, 0, 0, 0,
];

#[test]
fn levels_parse_and_price() {
    for p in [Priority::Off, Priority::Normal, Priority::Fast] {
        assert_eq!(Priority::parse(p.name()), Some(p));
    }
    for bad in ["", "OFF", "turbo", " fast"] {
        assert_eq!(Priority::parse(bad), None, "{bad}");
    }
    // 없음 = 기본 수수료 그대로.
    assert_eq!(sol_fee(Priority::Off), FEE_LAMPORTS);
    assert_eq!(usdc_fee(Priority::Off, true), FEE_LAMPORTS);
    // 더 내는 돈 = 상한 × 가격 ÷ 1,000,000.
    assert_eq!(sol_fee(Priority::Normal), 5_100);
    assert_eq!(sol_fee(Priority::Fast), 7_000);
    assert_eq!(usdc_fee(Priority::Normal, false), 6_000);
    assert_eq!(usdc_fee(Priority::Fast, false), 25_000);
    assert_eq!(usdc_fee(Priority::Normal, true), 9_000);
    assert_eq!(usdc_fee(Priority::Fast, true), 85_000);
    // 나누어떨어지지 않으면 올림(런타임과 같다).
    assert_eq!(Priority::Normal.extra(1), 1);
    assert_eq!(Priority::Normal.extra(21), 2);
    // 가장 비싼 경우도 0.0001 SOL 을 넘지 않는다 — 더 내는 돈이 코드 상수에 묶여 있다.
    assert!(usdc_fee(Priority::Fast, true) < 100_000);
}

#[test]
fn budget_program_key_is_exact() {
    assert_eq!(parse_pubkey(COMPUTE_BUDGET_PROGRAM).unwrap(), BUDGET_KEY);
}

#[test]
fn sol_message_with_priority_is_byte_exact() {
    let me = kp().public_key();
    let to = parse_pubkey(TO).unwrap();
    let bh = [9u8; 32];
    let base = build_message(&me, &to, 1234, &bh).unwrap();
    let m = with_priority(&base, CU_SOL, 1_000_000).unwrap();
    // 기대 바이트를 손으로 적는다 — 붙이는 코드와 독립.
    let mut want = vec![1, 0, 2, 4];
    want.extend_from_slice(&me);
    want.extend_from_slice(&to);
    want.extend_from_slice(&[0u8; 32]); // System Program
    want.extend_from_slice(&BUDGET_KEY);
    want.extend_from_slice(&bh);
    want.push(3); // 명령 3개
    want.extend_from_slice(&[3, 0, 5, 2, 0xd0, 0x07, 0, 0]); // SetComputeUnitLimit(2,000)
    want.extend_from_slice(&[3, 0, 9, 3, 0x40, 0x42, 0x0f, 0, 0, 0, 0, 0]); // SetComputeUnitPrice(1,000,000)
    want.extend_from_slice(&[2, 2, 0, 1, 12, 2, 0, 0, 0]); // System Transfer
    want.extend_from_slice(&1234u64.to_le_bytes());
    assert_eq!(m, want);
    assert_eq!(m.len(), 150 + PRIORITY_EXTRA_LEN);
    verify_priority(&m, &base, CU_SOL, 1_000_000).unwrap();
    // 한 바이트라도 다르면 거절.
    for i in 0..m.len() {
        let mut t = m.clone();
        t[i] ^= 1;
        assert!(verify_priority(&t, &base, CU_SOL, 1_000_000).is_err(), "바이트 {i}");
    }
    // 상한·가격·원래 메시지 가운데 하나만 달라도 거절.
    assert!(verify_priority(&m, &base, CU_SOL + 1, 1_000_000).is_err());
    assert!(verify_priority(&m, &base, CU_SOL, 1_000_001).is_err());
    let other = build_message(&me, &to, 1235, &bh).unwrap();
    assert!(verify_priority(&m, &other, CU_SOL, 1_000_000).is_err());
    assert!(verify_priority(&base, &base, CU_SOL, 1_000_000).is_err(), "안 붙인 메시지");
}

#[test]
fn usdc_messages_with_priority_keep_the_original_and_add_two() {
    let me = kp().public_key();
    let to = parse_pubkey(TO).unwrap();
    let mint = usdc_mint();
    let bh = [9u8; 32];
    let cases = [
        (build_usdc_message(&me, &to, &mint, 6, 1_234_567, &bh).unwrap(), CU_USDC_CREATE, 8u8),
        (build_usdc_transfer_only_message(&me, &to, &mint, 6, 1_234_567, &bh).unwrap(), CU_USDC, 5u8),
    ];
    for (base, cu, n) in cases {
        let price = 50_000;
        let m = with_priority(&base, cu, price).unwrap();
        assert_eq!(m.len(), base.len() + PRIORITY_EXTRA_LEN);
        verify_priority(&m, &base, cu, price).unwrap();
        let keys_end = 4 + 32 * n as usize;
        // 헤더: 읽기 전용 비서명 · 계정 수가 하나씩 늘고, 새 계정은 표 맨 끝의 Compute Budget.
        assert_eq!(m[..4], [base[0], base[1], base[2] + 1, n + 1]);
        assert_eq!(m[4..keys_end], base[4..keys_end]);
        assert_eq!(m[keys_end..keys_end + 32], BUDGET_KEY);
        assert_eq!(m[keys_end + 32..keys_end + 64], bh);
        // 명령 둘이 앞에 붙고(프로그램 번호 = 새 계정), 원래 명령은 그대로 뒤에 남는다.
        let at = keys_end + 64;
        assert_eq!(m[at], base[keys_end + 32] + 2);
        assert_eq!(m[at + 1..at + 5], [n, 0, 5, 2]);
        assert_eq!(u32::from_le_bytes(m[at + 5..at + 9].try_into().unwrap()), cu);
        assert_eq!(m[at + 9..at + 13], [n, 0, 9, 3]);
        assert_eq!(u64::from_le_bytes(m[at + 13..at + 21].try_into().unwrap()), price);
        assert_eq!(m[at + 21..], base[keys_end + 33..]);
        for i in 0..m.len() {
            let mut t = m.clone();
            t[i] ^= 1;
            assert!(verify_priority(&t, &base, cu, price).is_err(), "바이트 {i}");
        }
        // 서명 하나 + 메시지가 트랜잭션 크기 한도(1232바이트) 안.
        assert!(1 + 64 + m.len() <= 1232);
    }
}

#[test]
fn off_adds_nothing_and_signing_covers_the_added_bytes() {
    let k = kp();
    let me = k.public_key();
    let to = parse_pubkey(TO).unwrap();
    let bh = [1u8; 32];
    let (plain, _) = sign_transfer(&k, &to, 5, &bh, Priority::Off).unwrap();
    assert_eq!(plain[65..], build_message(&me, &to, 5, &bh).unwrap()[..], "없음 = 예전과 같은 메시지");
    let (tx, sig) = sign_transfer(&k, &to, 5, &bh, Priority::Fast).unwrap();
    assert_eq!(tx.len(), plain.len() + PRIORITY_EXTRA_LEN);
    assert!(k.verify(&tx[65..], &sig), "서명이 붙인 명령까지 덮는다");
    verify_priority(&tx[65..], &plain[65..], CU_SOL, Priority::Fast.price()).unwrap();
    // USDC 두 종류는 종류에 맞는 상한으로 서명된다.
    let mint = usdc_mint();
    let p = Priority::Normal;
    let (a, _) = sign_usdc_transfer(&k, &to, &mint, 6, 7, &bh, p).unwrap();
    let (b, _) = sign_usdc_transfer_only(&k, &to, &mint, 6, 7, &bh, p).unwrap();
    let base_a = build_usdc_message(&me, &to, &mint, 6, 7, &bh).unwrap();
    let base_b = build_usdc_transfer_only_message(&me, &to, &mint, 6, 7, &bh).unwrap();
    verify_priority(&a[65..], &base_a, CU_USDC_CREATE, p.price()).unwrap();
    verify_priority(&b[65..], &base_b, CU_USDC, p.price()).unwrap();
    let (off, _) = sign_usdc_transfer_only(&k, &to, &mint, 6, 7, &bh, Priority::Off).unwrap();
    assert_eq!(off[65..], base_b[..]);
}

#[test]
fn refuses_shapes_it_does_not_know() {
    assert!(with_priority(&[], CU_SOL, 1).is_err());
    assert!(with_priority(&[1, 0, 1, 3], CU_SOL, 1).is_err(), "계정 표가 잘린 메시지");
    // 길이 칸이 한 바이트를 넘는(계정 127개) 메시지는 다루지 않는다.
    let mut big = vec![1, 0, 1, 127];
    big.resize(4 + 32 * 127 + 32 + 2, 0);
    assert!(with_priority(&big, CU_SOL, 1).is_err());
    assert!(verify_priority(&[], &[], CU_SOL, 1).is_err());
}

#[test]
fn quoted_cost_is_a_ceiling() {
    assert!(check_quoted(6, None).is_ok(), "견적이 없으면 넘어간다");
    assert!(check_quoted(5, Some(5)).is_ok());
    assert!(check_quoted(4, Some(5)).is_ok(), "싸진 쪽은 보낸다");
    assert!(check_quoted(6, Some(5)).is_err(), "시트에서 본 것보다 비싸지면 멈춘다");
    // 시트를 «없음» 으로 연 뒤 설정이 «빠름» 으로 바뀐 경우.
    assert!(check_quoted(sol_fee(Priority::Fast), Some(sol_fee(Priority::Off))).is_err());
    // 받는 쪽 계좌가 있다고 본 뒤 그대로면 통과, 계좌 만들기 값이 더해지면 멈춘다.
    let p = Priority::Normal;
    let seen = usdc_sol_need(usdc_fee(p, false), true, &R);
    assert!(check_quoted(usdc_sol_need(usdc_fee(p, false), true, &R), Some(seen)).is_ok());
    assert!(check_quoted(usdc_sol_need(usdc_fee(p, true), false, &R), Some(seen)).is_err());
}

#[test]
fn amount_rules_count_the_priority_fee() {
    let one = 1_000_000_000;
    let fee = sol_fee(Priority::Fast);
    assert!(check_amounts(one, one - fee, true, &R, fee).is_ok(), "전부 보내기(0 남김)");
    assert!(check_amounts(one, one - FEE_LAMPORTS, true, &R, fee).is_err(), "기본 수수료만 남기면 모자란다");
    let ufee = usdc_fee(Priority::Fast, true);
    assert!(check_usdc_amounts(ufee + R.ata, 1, 1, false, 6, &R, ufee).is_ok());
    assert!(check_usdc_amounts(ufee + R.ata - 1, 1, 1, false, 6, &R, ufee).is_err());
}

/// 서명 자리를 0 으로 둔 트랜잭션을 서명 검사 없이 시뮬레이션시킨다(라이브 테스트용).
async fn simulate(c: &reqwest::Client, rpc: &str, msg: &[u8]) -> Value {
    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    let mut tx = vec![1u8];
    tx.extend_from_slice(&[0u8; 64]);
    tx.extend_from_slice(msg);
    rpc_call(c, rpc, "simulateTransaction", json!([B64.encode(&tx), {"encoding": "base64", "sigVerify": false, "commitment": "confirmed"}]))
        .await
        .unwrap()
}

fn spent(v: &Value) -> u64 {
    let at = |k: &str| v.pointer(k).and_then(Value::as_u64).unwrap();
    at("/value/preBalances/0") - at("/value/postBalances/0")
}

// 라이브 — 우선순위 수수료를 붙인 송금을 데브넷 RPC 에 시뮬레이션시켜 ① 명령이 받아들여지는지 ② 쓰는 연산량이 상한의
// 절반 안인지 ③ 나가는 SOL 이 계산한 수수료와 같은지 본다. `cargo test -- --ignored live_priority` 로만.
#[tokio::test]
#[ignore]
async fn live_priority_sol_send_devnet_simulation() {
    let rpc = "https://api.devnet.solana.com";
    let c = client().unwrap();
    let funded = parse_pubkey("CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5").unwrap();
    let to = parse_pubkey(TO).unwrap();
    let latest = solana::fetch_latest_blockhash(&c, rpc, solana::GENESIS_DEVNET).await.unwrap();
    let base = build_message(&funded, &to, RENT_FALLBACK.sys, &latest.blockhash).unwrap();
    for p in [Priority::Normal, Priority::Fast] {
        let v = simulate(&c, rpc, &with_priority(&base, CU_SOL, p.price()).unwrap()).await;
        eprintln!("{p:?} {v}");
        assert!(v.pointer("/value/err").is_some_and(Value::is_null), "송금 명령이 실패: {v}");
        let used = v.pointer("/value/unitsConsumed").and_then(Value::as_u64).unwrap();
        assert!(used * 2 <= CU_SOL as u64, "연산량 {used} — 상한 {CU_SOL} 의 절반을 넘는다");
        assert_eq!(spent(&v), RENT_FALLBACK.sys + sol_fee(p), "{v}");
    }
}

// 라이브 — USDC. `BUDU_LIVE_USDC_FROM=<데브넷 USDC·SOL 보유 주소> cargo test -- --ignored live_priority_usdc` 로만.
// 받는 쪽은 매번 새 키(계좌 없음)라 계좌 만들기까지 도는 가장 무거운 갈래다. 로그에 프로그램별 연산량이 찍힌다.
#[tokio::test]
#[ignore]
async fn live_priority_usdc_send_devnet_simulation() {
    let rpc = "https://api.devnet.solana.com";
    let c = client().unwrap();
    let from = parse_pubkey(&std::env::var("BUDU_LIVE_USDC_FROM").expect("BUDU_LIVE_USDC_FROM")).unwrap();
    let mut seed = [0u8; 32];
    seed[..16].copy_from_slice(&std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos().to_le_bytes());
    let to = SolKeypair::from_secret_bytes(&seed).public_key();
    let latest = solana::fetch_latest_blockhash(&c, rpc, solana::GENESIS_DEVNET).await.unwrap();
    let base = build_usdc_message(&from, &to, &usdc_mint(), 6, 1, &latest.blockhash).unwrap();
    let p = Priority::Fast;
    let v = simulate(&c, rpc, &with_priority(&base, CU_USDC_CREATE, p.price()).unwrap()).await;
    eprintln!("{v}");
    assert!(v.pointer("/value/err").is_some_and(Value::is_null), "USDC 송금 명령이 실패: {v}");
    let used = v.pointer("/value/unitsConsumed").and_then(Value::as_u64).unwrap();
    assert!(used * 2 <= CU_USDC_CREATE as u64, "연산량 {used} — 상한 {CU_USDC_CREATE} 의 절반을 넘는다");
    let rent = fetch_rent(&c, rpc).await;
    assert_ne!(rent, RENT_FALLBACK, "실측 rent 를 못 읽음");
    assert_eq!(spent(&v), usdc_sol_need(usdc_fee(p, true), false, &rent), "{v}");
}
