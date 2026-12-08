use super::*;

const SELLER: &str = "2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4";
const OTHER: &str = "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5";
const ME: &str = "AqynRZwvVqUPRwRJXvm6odUb3t93fDjnWe3p6BeuUFxD";

fn req(job: &str, to: &str, amount: &str) -> crate::ipc::PaymentRequest {
    crate::ipc::PaymentRequest {
        id: "1".into(),
        token: "USDC".into(),
        to: to.into(),
        amount: amount.into(),
        memo: String::new(),
        created: now_secs(),
        kind: crate::policy::KIND_X402.into(),
        resource: String::new(),
        chain_id: 103,
        account: 0,
        from: ME.into(),
        lease: true,
        svm: None,
        job: job.into(),
        tainted_from: String::new(),
        taint_checked: true,
        biz_meta: String::new(),
        agent: None,
    }
}

#[test]
fn tainted_or_legacy_request_never_uses_project_budget() {
    let _l = test_lock();
    let _d = crate::store::test_dir::use_temp("job-tainted");
    clear();
    open("0.20");
    let clean = req("오슬로호", SELLER, "0.01");
    assert!(covers(&clean));
    let mut tainted = clean.clone();
    tainted.tainted_from = "https://port-a.example".into();
    assert!(!covers(&tainted));
    assert!(claim(&tainted).is_none());
    let mut legacy = clean;
    legacy.taint_checked = false;
    assert!(!covers(&legacy), "출처 검증 없는 구버전 요청은 프로젝트 예산을 못 쓴다");
    assert!(claim(&legacy).is_none());
    clear();
}

fn open(budget: &str) {
    let b = check_budget("오슬로호", budget, "0.01").unwrap();
    after_human_approval("오슬로호", 103, ME, SELLER, "0.01", "SIG0", Some(b), Some(Zeroizing::new("k".into())), Some(None), None);
}

/// 🔴 시나리오 3~6: 예산을 연 작업의 같은 판매자·예산 안 결제만 덮고, 다른 판매자·다른 작업·예산 초과·다른 체인은 사람에게.
#[test]
fn grant_covers_only_same_job_seller_and_budget() {
    let _l = test_lock();
    let _d = crate::store::test_dir::use_temp("job-covers"); // 실제 ~/.budu 설정을 읽지 않게
    clear();
    assert!(!covers(&req("오슬로호", SELLER, "0.01")), "예산을 열기 전엔 아무것도 안 덮는다");
    open("0.20");
    assert!(covers(&req("오슬로호", SELLER, "0.01")));
    assert!(covers(&req(" 오슬로호 ", SELLER, "0.01")), "이름표는 정리한 값으로 비교");
    assert!(!covers(&req("오슬로호", OTHER, "0.01")), "처음 보는 판매자");
    assert!(!covers(&req("다른 작업", SELLER, "0.01")));
    assert!(!covers(&req("", SELLER, "0.01")));
    assert!(!covers(&req("오슬로호", SELLER, "0.20")), "이미 0.01 썼으니 0.20 은 넘는다");
    let mut r = req("오슬로호", SELLER, "0.01");
    r.chain_id = 101;
    assert!(!covers(&r), "다른 체인");
    r.chain_id = 0;
    assert!(!covers(&r), "체인 각인 없는 옛 요청");
    let mut r = req("오슬로호", SELLER, "0.01");
    r.from = OTHER.into();
    assert!(!covers(&r), "다른 계정");
    clear();
}

/// 예산은 서명 전에 떼고, 안 나갔으면 돌려준다 — 둘이 겹쳐도 예산을 넘지 않는다.
#[test]
fn claim_reserves_and_release_returns() {
    let _l = test_lock();
    let _d = crate::store::test_dir::use_temp("job-claim"); // 실제 ~/.budu 설정을 읽지 않게
    clear();
    open("0.07");
    let (_, a) = claim(&req("오슬로호", SELLER, "0.05")).unwrap();
    assert_eq!(a.units, 50_000);
    attach(a, "SIG1");
    assert!(claim(&req("오슬로호", SELLER, "0.02")).is_none(), "0.01+0.05+0.02 = 0.08 은 넘는다");
    let (_, c) = claim(&req("오슬로호", SELLER, "0.01")).unwrap();
    assert!(claim(&req("오슬로호", SELLER, "0.000001")).is_none(), "다 썼다");
    release_claim(c); // 서명이 안 나갔다
    let v = job_status().unwrap();
    assert_eq!((v.spent.as_str(), v.budget.as_str(), v.left.as_str()), ("0.06", "0.07", "0.01"));
    // 만료된 서명은 한 번만, 이 예산에 넣은 것만 돌려준다.
    release_signature("SIG1");
    release_signature("SIG1");
    release_signature("SIG-남의-것");
    assert_eq!(job_status().unwrap().spent, "0.01");
    clear();
    assert!(job_status().is_none());
}

/// «이 결제만» 승인은 같은 작업의 사용액에만 더하고 판매자는 안 더한다. 새 작업에 예산을 열면 앞의 것은 닫힌다.
#[test]
fn human_only_payment_counts_but_does_not_add_seller() {
    let _l = test_lock();
    let _d = crate::store::test_dir::use_temp("job-human"); // 실제 ~/.budu 설정을 읽지 않게
    clear();
    open("0.20");
    after_human_approval("오슬로호", 103, ME, OTHER, "0.05", "SIGX", None, None, None, None);
    assert!(!covers(&req("오슬로호", OTHER, "0.01")));
    assert_eq!(job_status().unwrap().spent, "0.06");
    let b = check_budget("다음 작업", "1", "0.5").unwrap();
    after_human_approval("다음 작업", 103, ME, OTHER, "0.5", "SIGY", Some(b), Some(Zeroizing::new("k".into())), Some(None), None);
    // 🔴 앞 작업(같은 이름이 아니어도)의 서명이 만료돼도 새 예산의 사용액은 안 준다.
    release_signature("SIG0");
    assert_eq!(job_status().unwrap().spent, "0.5");
    // 떼어 둔 뒤 예산이 바뀌었으면 그 몫을 돌려줘도 새 예산은 그대로다.
    let (_, old) = claim(&req("다음 작업", OTHER, "0.5")).unwrap();
    after_human_approval("다음 작업", 101, ME, OTHER, "0.5", "SIGZ", Some(b), Some(Zeroizing::new("k".into())), Some(None), None);
    release_claim(old);
    assert_eq!(job_status().unwrap().spent, "0.5");
    assert!(!covers(&req("오슬로호", SELLER, "0.01")));
    assert_eq!(job_status().unwrap().chain_id, 101, "다른 체인으로 다시 열면 새 예산");
    // **같은 이름**으로 새로 연 예산도 앞 예산 서명의 만료로 늘지 않는다.
    clear();
    let b = check_budget("다음 작업", "1", "0.5").unwrap();
    after_human_approval("다음 작업", 103, ME, OTHER, "0.5", "SIGN", Some(b), Some(Zeroizing::new("k".into())), Some(None), None);
    release_signature("SIGZ");
    release_signature("SIGY");
    release_signature("");
    assert_eq!(job_status().unwrap().spent, "0.5");
    clear();
}

#[test]
fn budget_must_cover_the_payment() {
    assert!(check_budget("j", "0.20", "0.01").is_ok());
    assert!(check_budget("j", "0.01", "0.02").is_err());
    assert!(check_budget("j", "0", "0.01").is_err());
    assert!(check_budget("j", "-1", "0.01").is_err());
    assert!(check_budget("j", "0.0000001", "0.000001").is_err());
    assert!(check_budget("  ", "1", "0.01").is_err());
}

/// 자동 잠금 시간 동안 안 쓰면 닫힌다(빈 설정 = 기본 자동 잠금).
#[test]
fn grant_expires() {
    let _l = test_lock();
    let _d = crate::store::test_dir::use_temp("job-expire");
    clear();
    open("0.20");
    guard().as_mut().unwrap().last_active = 0; // 아주 오래전 — 자동 잠금이 0 이 아닌 한 닫힌다
    assert!(!covers(&req("오슬로호", SELLER, "0.01")));
    assert!(job_status().is_none());
}

/// 자동 잠금 «잠그지 않음»(0) 이면 시간으로는 안 닫힌다. 예산으로 결제하면 마지막 사용 시각이 갱신된다.
#[test]
fn grant_follows_auto_lock_setting() {
    let _l = test_lock();
    let _d = crate::store::test_dir::use_temp("job-nolock");
    let mut s = crate::settings::Settings::default().normalize();
    s.auto_lock_mins = "0".into();
    crate::settings::set_settings(s).unwrap();
    clear();
    open("0.20");
    guard().as_mut().unwrap().last_active = 0;
    assert!(covers(&req("오슬로호", SELLER, "0.01")));
    let (_, c) = claim(&req("오슬로호", SELLER, "0.01")).unwrap();
    assert!(guard().as_ref().unwrap().last_active > 0);
    release_claim(c);
    clear();
}

/// 끝내면 결제를 덮지 않고, 다시 열면 그대로 돌아온다. 잠금(clear)·시간 초과 뒤엔 못 연다.
#[test]
fn end_then_resume() {
    let _l = test_lock();
    let _d = crate::store::test_dir::use_temp("job-resume");
    clear();
    open("0.20");
    end_job();
    assert!(!covers(&req("오슬로호", SELLER, "0.01")));
    assert!(job_status().is_none());
    let before = ended().as_ref().map(|x| x.grant.last_active);
    assert!(resume_job());
    assert_eq!(guard().as_ref().map(|x| x.last_active), before); // 마지막 사용 시각은 그대로(끝낸 동안도 유휴)
    assert!(covers(&req("오슬로호", SELLER, "0.01")));
    assert!(!resume_job()); // 한 번만

    end_job();
    clear(); // 긴급 잠금 등
    assert!(!resume_job());

    open("0.20");
    end_job();
    assert!(can_resume_job());
    ended().as_mut().unwrap().at = 0;
    assert!(!can_resume_job());
    assert!(ended().is_none()); // 시간이 지나면 키째 버린다
    open("0.20");
    end_job();
    ended().as_mut().unwrap().at = 0;
    let _ = job_status();
    assert!(ended().is_none()); // 1초 폴링(job_status)도 치운다
    assert!(!resume_job());

    // 끝낸 동안도 유휴로 센다 — 시간 상한이 지난 예산은 다시 열 수 없다.
    open("0.20");
    end_job();
    ended().as_mut().unwrap().grant.last_active = 0;
    assert!(!resume_job());

    // 이미 시간이 지난 예산은 끝내기로 옮겨지지도 않는다.
    open("0.20");
    guard().as_mut().unwrap().last_active = 0;
    end_job();
    assert!(ended().is_none());
    clear();
}

/// 결제 도중 «끝내기» 가 끼어도 장부가 맞는다 — 떼어 둔 몫·넣은 서명·«이 결제만» 이 끝낸 예산에 남고, 다시 열면 그대로.
#[test]
fn ledger_survives_end_during_payment() {
    let _l = test_lock();
    let _d = crate::store::test_dir::use_temp("job-end-race");
    clear();
    open("0.20"); // 0.01
    let (_, a) = claim(&req("오슬로호", SELLER, "0.05")).unwrap(); // 0.06
    let (_, b) = claim(&req("오슬로호", SELLER, "0.02")).unwrap(); // 0.08
    end_job();
    attach(a, "SIGA"); // 서명은 끝낸 뒤에 나왔다
    release_claim(b); // 이건 안 나갔다 → 0.06
    after_human_approval("오슬로호", 103, ME, OTHER, "0.03", "SIGH", None, None, None, None); // 끝낸 동안 «이 결제만» → 0.09
    after_human_approval("다른 작업", 103, ME, OTHER, "0.03", "SIGQ", None, None, None, None); // 다른 프로젝트는 안 더한다
    release_signature("SIGA"); // 체인 확인이 «안 나감» → 0.04
    assert!(resume_job());
    assert_eq!(job_status().unwrap().spent, "0.04");
    release_signature("SIGH");
    assert_eq!(job_status().unwrap().spent, "0.01");
    clear();
}

/// 열린 예산을 보고 «총 B» 로 승인했는데 서명하는 사이 «끝내기» 가 끼면 — 끝낸 예산을 되살리지 않는다.
/// 새 예산을 열지 않고(키도 안 받음) 이 결제는 끝낸 예산의 사용액에만 «이 결제만» 으로 들어간다.
#[test]
fn approval_does_not_reopen_budget_ended_while_signing() {
    let _l = test_lock();
    let _d = crate::store::test_dir::use_temp("job-end-during-approval");
    clear();
    open("0.20"); // 쓴 0.01
    let seen = seen_generation("오슬로호", 103, ME, None, Some("0.01")).expect("창이 본 기준과 같다");
    assert!(seen.is_some());
    end_job(); // 사람이 비번을 넣은 뒤, 서명이 도는 사이
    let b = usdc_units("0.23").unwrap();
    after_human_approval("오슬로호", 103, ME, OTHER, "0.05", "SIGE", Some(b), Some(Zeroizing::new("k".into())), Some(seen), None);
    assert!(guard().is_none(), "끝낸 예산이 새 예산으로 되살아나면 안 된다");
    assert!(ended().as_ref().is_some_and(|e| e.grant.spent == usdc_units("0.06").unwrap()));

    // 열린 예산이 없는 걸 보고 고른 새 예산은 그대로 연다.
    clear();
    after_human_approval("오슬로호", 103, ME, OTHER, "0.05", "SIGF", Some(b), Some(Zeroizing::new("k".into())), Some(None), None);
    assert_eq!(job_status().unwrap().spent, "0.05");

    // 없는 걸 보고 «총 0.50» 을 골랐는데 서명하는 사이 «다시 열기» 로 옛 예산(0.20, 옛 판매자)이 살아났다 —
    // 그 예산을 0.50 으로 늘리지 않는다(사람은 새 예산·이 판매자로 골랐다). 이 결제는 사용액에만.
    clear();
    open("0.20"); // 쓴 0.01, 판매자 SELLER
    end_job();
    assert!(resume_job());
    let half = usdc_units("0.50").unwrap();
    after_human_approval("오슬로호", 103, ME, OTHER, "0.05", "SIGR", Some(half), Some(Zeroizing::new("k".into())), Some(None), None);
    let v = job_status().unwrap();
    assert_eq!((v.spent.as_str(), v.budget.as_str()), ("0.06", "0.2"), "되살아난 예산은 늘지 않는다");
    clear();
}

/// 시간 경계는 자율 세션과 같다 — 마지막 사용부터 딱 자동 잠금 시간이면 아직 열려 있고, 넘기면 닫힌다.
#[test]
fn idle_boundary_matches_session() {
    assert!(!idle_over_at(10_000, 10_000 - 1800, 1800), "딱 자동 잠금 시간이면 아직 열림");
    assert!(idle_over_at(10_000, 10_000 - 1801, 1800));
    assert!(!idle_over_at(10_000, 0, 0), "0 = 시간으로 안 닫음");
}

/// 승인 창이 본 «이미 쓴 돈» 이 지금과 다르면(그 사이 끝냄·시간 초과·다른 결제) 예산을 열지 않는다.
#[test]
fn base_must_match_what_the_sheet_saw() {
    let _l = test_lock();
    let _d = crate::store::test_dir::use_temp("job-base");
    clear();
    assert!(base_matches("오슬로호", 103, ME, None), "열린 예산 없음 = 창도 못 봄");
    open("0.20");
    assert!(base_matches("오슬로호", 103, ME, Some("0.01")));
    assert!(!base_matches("오슬로호", 103, ME, None), "창은 예산이 없다고 봤는데 지금은 있다");
    assert!(!base_matches("오슬로호", 103, ME, Some("0.02")));
    assert!(base_matches("오슬로호", 101, ME, None), "다른 체인은 다른 예산");
    end_job();
    assert!(!base_matches("오슬로호", 103, ME, Some("0.01")), "창이 뜬 사이 끝냈다");
    clear();
}
