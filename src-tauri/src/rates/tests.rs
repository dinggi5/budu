use super::*;

fn sample() -> Rates {
    Rates { usdc_usd: 1.0, usdc_krw: 1400.0, sol_usd: 150.0, sol_krw: 210_000.0 }
}

#[test]
fn currency_follows_language_until_chosen() {
    let mut s = Settings::default();
    assert_eq!(currency_of(&s, Lang::Ko), Currency::Krw);
    assert_eq!(currency_of(&s, Lang::En), Currency::Usd);
    s.display_currency = Some("OFF".into());
    assert_eq!(currency_of(&s, Lang::Ko), Currency::Off);
    assert_eq!(currency_of(&s, Lang::En), Currency::Off);
    s.display_currency = Some("USD".into());
    assert_eq!(currency_of(&s, Lang::Ko), Currency::Usd);
    s.display_currency = Some("KRW".into());
    assert_eq!(currency_of(&s, Lang::En), Currency::Krw);
    // 모르는 값은 고르지 않은 것과 같다.
    s.display_currency = Some("JPY".into());
    assert_eq!(currency_of(&s, Lang::En), Currency::Usd);
}

#[test]
fn display_currency_is_an_optional_managed_field() {
    // 옛 파일(칸 없음)도 읽히고, 고르지 않았으면 파일에 칸을 만들지 않는다.
    let old: Settings =
        serde_json::from_str(r#"{"single_usdc":"1","daily_usdc":"5","rpc_url":""}"#).unwrap();
    assert_eq!(old.display_currency, None);
    let text = serde_json::to_string(&Settings::default()).unwrap();
    assert!(!text.contains("display_currency"));
}

#[test]
fn parse_reads_the_four_prices() {
    let v = serde_json::json!({
        "usd-coin": { "usd": 0.999791, "krw": 1312.66 },
        "solana": { "krw": 79919, "usd": 60.87 }
    });
    let r = parse(&v).unwrap();
    assert_eq!(r.usdc_krw, 1312.66);
    assert_eq!(r.sol_krw, 79919.0);
    assert_eq!(r.sol_usd, 60.87);
}

#[test]
fn parse_rejects_missing_or_implausible_values() {
    let ok = serde_json::json!({
        "usd-coin": { "usd": 1.0, "krw": 1400.0 },
        "solana": { "usd": 150.0, "krw": 210000.0 }
    });
    assert!(parse(&ok).is_some());
    for (coin, cur, bad) in [
        ("solana", "krw", serde_json::json!(null)),
        ("solana", "usd", serde_json::json!("150")),
        ("usd-coin", "krw", serde_json::json!(0)),
        ("usd-coin", "krw", serde_json::json!(-1400.0)),
        // USDC 가 1달러 근처가 아니면 응답 전체를 믿지 않는다.
        ("usd-coin", "usd", serde_json::json!(1400.0)),
        ("usd-coin", "usd", serde_json::json!(0.01)),
        // 두 토큰이 말하는 원/달러 환율이 어긋나면(한쪽 원화 값만 틀림) 믿지 않는다.
        ("usd-coin", "krw", serde_json::json!(14000.0)),
        ("solana", "krw", serde_json::json!(21000.0)),
    ] {
        let mut v = ok.clone();
        v[coin][cur] = bad;
        assert!(parse(&v).is_none(), "{coin}.{cur}");
    }
    let mut v = ok.clone();
    v.as_object_mut().unwrap().remove("solana");
    assert!(parse(&v).is_none());
    assert!(parse(&serde_json::json!({ "status": { "error_code": 429 } })).is_none());
}

#[test]
fn plan_reuses_fresh_backs_off_and_expires() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let at = |secs: u64| t0 + Duration::from_secs(secs);
    let r = sample();
    assert_eq!(plan(&Cache { last: None, failed_at: None }, t0), (None, true));
    let got = Cache { last: Some((t0, r)), failed_at: None };
    assert_eq!(plan(&got, at(269)), (Some((t0, r)), false));
    assert_eq!(plan(&got, at(300)), (Some((t0, r)), true));
    assert_eq!(plan(&got, at(1801)), (None, true));
    let failed = Cache { last: Some((t0, r)), failed_at: Some(at(400)) };
    assert_eq!(plan(&failed, at(430)), (Some((t0, r)), false));
    assert_eq!(plan(&failed, at(461)), (Some((t0, r)), true));
    let never = Cache { last: None, failed_at: Some(t0) };
    assert_eq!(plan(&never, at(30)), (None, false));
    let future = Cache { last: Some((at(600), r)), failed_at: Some(at(600)) };
    assert_eq!(plan(&future, t0), (None, true));
}

/// 실제 시세 서버에 한 번 묻는다 — 평소엔 돌리지 않는다(`cargo test live_rates -- --ignored`).
#[tokio::test]
#[ignore]
async fn live_rates_fetch() {
    let r = fetch().await.expect("시세 응답을 읽지 못했다");
    eprintln!("{r:?}");
    assert!(r.usdc_krw > r.usdc_usd && r.sol_krw > r.sol_usd);
}

#[test]
fn view_picks_the_chosen_currency_and_reports_status() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let t1 = t0 + Duration::from_secs(120);
    let v = view(Currency::Krw, Some((t0, sample())), true, t1);
    assert_eq!((v.currency, v.status, v.usdc, v.sol, v.age_secs, v.retry), ("KRW", FiatStatus::Ok, Some(1400.0), Some(210_000.0), Some(120), false));
    let v = view(Currency::Usd, Some((t0, sample())), true, t1);
    assert_eq!((v.currency, v.status, v.usdc, v.sol, v.age_secs, v.retry), ("USD", FiatStatus::Ok, Some(1.0), Some(150.0), Some(120), false));
    // 30분 경계를 넘긴 캐시는 확인 불가로 전환한다.
    let v = view(Currency::Krw, Some((t0, sample())), true, t0 + STALE);
    assert_eq!((v.status, v.usdc, v.age_secs, v.retry), (FiatStatus::Unavailable, None, None, true));
    // 끄기는 시세가 있든 없든 감추고 다시 묻지 않는다.
    let v = view(Currency::Off, Some((t0, sample())), true, t1);
    assert_eq!((v.currency, v.status, v.usdc, v.sol, v.age_secs, v.retry), ("OFF", FiatStatus::Off, None, None, None, false));
    // 메인넷에서 못 받았으면 확인 불가 상태와 재시도를 알리고, 테스트넷은 원래 값이 없으니 다시 묻지 않는다.
    let v = view(Currency::Usd, None, true, t1);
    assert_eq!((v.currency, v.status, v.usdc, v.sol, v.age_secs, v.retry), ("USD", FiatStatus::Unavailable, None, None, None, true));
    let v = view(Currency::Usd, Some((t0, sample())), false, t1);
    assert_eq!((v.currency, v.status, v.usdc, v.sol, v.age_secs, v.retry), ("USD", FiatStatus::Testnet, None, None, None, false));
}
