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

/// 🔴 상시 안전장치가 프로젝트 예산 길에 **실제로 걸려 있는가** — 판정(`ipc::assess`)이 맞아도 이 길이 안 부르면 소용없다.
/// 걸린 결제는 승인을 시작하기 전에 멈추고(결제 시도 기록 없음), 걸리지 않은 결제는 승인이 시작된다(기록이 남는다).
#[test]
fn job_path_stops_before_approval_on_standing_guard() {
    let _g = crate::ipc::tests::globals();
    let _d = crate::store::test_dir::use_temp("job-guard");
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let site = "https://job-guard.example";
    let req = |id: &str, to: &str, path: &str| {
        let mut r = crate::ipc::tests::req_created(now_secs());
        r.id = id.into();
        r.to = to.into();
        r.amount = "0.02".into();
        r.resource = format!("{site}{path}");
        r.taint_checked = true;
        r
    };
    // 대조군 — 처음 보는 판매자: 문을 지나 승인이 시작된다(이 테스트엔 예산이 없어 서명 없이 끝난다).
    let first = req("jobguard1", "JobGuardAddr1111111111111111111111111111111", "/a");
    crate::ipc::tests::put_pending(&first);
    assert_eq!(rt.block_on(job_approve(first.clone())).err().as_deref(), Some(NEEDS_PASSWORD));
    assert!(crate::ipc::tests::attempt_started("jobguard1"), "걸리는 것이 없으면 승인이 시작된다");
    // 이 판매자에 결제한 적이 있는데 받는 주소가 다르다 — 승인을 시작하기 전에 멈춘다.
    crate::history::log_attempt_for_agent("USDC", &first.to, "0.02", "settled", "", &first.resource, "", "", "");
    let moved = req("jobguard2", "JobGuardAddr2222222222222222222222222222222", "/b");
    crate::ipc::tests::put_pending(&moved);
    assert_eq!(rt.block_on(job_approve(moved)).err().as_deref(), Some(NEEDS_PASSWORD));
    assert!(!crate::ipc::tests::attempt_started("jobguard2"), "판매자 주소 고정이 예산 길을 세운다");
}

/// 🔴 두 길의 서명 전 문(`autopay_held` · `job_held`)에 상시 안전장치가 들어 있는가. 건수 상한은 자율 한도 길만,
/// 금액만 바꾼 반복은 두 길 모두 세운다. 걸리는 것이 없으면 둘 다 연다.
#[test]
fn standing_guards_sit_in_both_pre_sign_gates() {
    let _g = crate::ipc::tests::globals();
    let _d = crate::store::test_dir::use_temp("pre-sign-gates");
    let site = "https://gate-guard.example";
    let seller = "GateGuardAddr111111111111111111111111111111";
    let req = |amount: &str, path: &str| {
        let mut r = crate::ipc::tests::req_created(now_secs());
        r.to = seller.into();
        r.amount = amount.into();
        r.resource = format!("{site}{path}");
        r
    };
    let paid = |amount: &str, path: &str| {
        crate::history::log_attempt_for_agent("USDC", seller, amount, "settled", "", &format!("{site}{path}"), "", "", "")
    };
    let fresh = req("0.01", "/a");
    assert!(!autopay_held(&fresh) && !job_held(&fresh), "처음 보는 판매자 — 두 문 모두 연다");
    // 같은 대상에 금액만 다른 결제 — 두 길 모두.
    paid("0.09", "/report");
    let tweaked = req("0.08", "/report");
    assert!(autopay_held(&tweaked) && job_held(&tweaked));
    // 같은 판매자에게 넷째 결제까지 나간 뒤 — 자율 한도 길만(프로젝트 예산은 총액이 상한이다).
    for (amount, path) in [("0.02", "/b"), ("0.03", "/c"), ("0.04", "/d")] {
        paid(amount, path);
    }
    let fifth = req("0.05", "/e");
    assert!(autopay_held(&fifth) && !job_held(&fifth));
}

#[tokio::test]
async fn job_approve_blocks_tainted_and_legacy_requests() {
    let mut req = crate::ipc::tests::req_created(crate::store::now_secs());
    req.taint_checked = true;
    req.tainted_from = "https://port-a.example".into();
    match job_approve(req.clone()).await {
        Err(err) => assert_eq!(err, NEEDS_PASSWORD),
        Ok(_) => panic!("출처 오염 요청은 프로젝트 예산 자동 승인이 막혀야 한다"),
    }
    req.tainted_from.clear();
    req.taint_checked = false;
    match job_approve(req).await {
        Err(err) => assert_eq!(err, NEEDS_PASSWORD),
        Ok(_) => panic!("출처 검증 없는 구버전 요청은 프로젝트 예산 자동 승인이 막혀야 한다"),
    }
}
