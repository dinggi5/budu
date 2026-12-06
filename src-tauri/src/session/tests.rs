use super::*;

// 자율 한도 판정: USDC 표시 + 한도>0 + 금액≤한도 일 때만 자율 가능.
#[test]
fn within_auto_limit_gating() {
    let one = u128::from(1_000_000u64); // 1 USDC
    let two = u128::from(2_000_000u64); // 2 USDC
                                        // 한도 2, 금액 1 → 자율 가능
    assert!(within_auto_limit("USDC", one, two));
    // 한도 2, 금액 정확히 2 → 가능(이하 포함)
    assert!(within_auto_limit("USDC", two, two));
    // 한도 1, 금액 2 → 초과 → 사람 승인 필요
    assert!(!within_auto_limit("USDC", two, one));
    // 한도 0 = 자율 꺼짐 → 항상 불가
    assert!(!within_auto_limit("USDC", one, 0));
    // ETH 송금은 자율 대상 아님(USDC만)
    assert!(!within_auto_limit("ETH", one, two));
}

// 자동 잠금(분) → 초 환산. 0이면 유휴 잠금 안 함.
#[test]
fn auto_lock_secs_converts_minutes() {
    let mut s = Settings {
        auto_lock_mins: "30".into(),
        ..Default::default()
    };
    assert_eq!(auto_lock_secs(&s), 1800);
    s.auto_lock_mins = "0".into();
    assert_eq!(auto_lock_secs(&s), 0); // 명시적 0 = 사용자가 끈 것 → 존중
    s.auto_lock_mins = "쓰레기".into(); // 깨진 값 → 기본 30분(잠금이 조용히 꺼지면 안 됨)
    assert_eq!(auto_lock_secs(&s), 1800);
}

/// 자동 경로(작업 예산·자율 세션)의 future 도 작게 — `ipc::future_size_guard` 와 같은 이유.
#[test]
fn auto_futures_stay_small() {
    let req = crate::ipc::tests::req_created(0);
    let n = std::mem::size_of_val(&job_approve(req.clone()));
    assert!(n < 16 * 1024, "job_approve future = {n} bytes");
    let n = std::mem::size_of_val(&job_work(&req));
    assert!(n < 16 * 1024, "job_work future = {n} bytes");
}
