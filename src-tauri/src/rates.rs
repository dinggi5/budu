// 표시 통화(KRW · USD)와 시세 — 홈의 «≈ ₩…» 보조 표시 전용.
//
// 결제·한도·서명은 이 값을 읽지 않는다. 시세를 못 받으면 화면이 그 한 줄만 숨기고 지갑은 그대로 돈다.
// 밖으로 나가는 것은 주소·잔액이 없는 고정 URL 요청 하나다(PRIVACY.md «외부로 나가는 정보»).
// 테스트넷 토큰은 값이 없으므로 메인넷에서만 묻는다.

use std::time::{Duration, SystemTime};

use serde::Serialize;

use crate::chain::active_chain;
use crate::i18n::{ts, Lang};
use crate::policy;
use crate::settings::{read_settings, read_settings_for_update, save_settings, Settings};

/// USDC · SOL 의 USD · KRW 값을 한 번에 받는다. 키 없는 공개 API 라 요청에 사용자를 가리키는 값이 없다.
const PRICE_URL: &str =
    "https://api.coingecko.com/api/v3/simple/price?ids=usd-coin,solana&vs_currencies=usd,krw";
/// 이 서버는 User-Agent 가 없는 요청을 거절한다. 버전은 싣지 않는다(알릴 이유가 없다).
const USER_AGENT: &str = "Budu";
/// 받은 값을 그대로 쓰는 시간. 화면은 5분마다 묻는다(`lib/fiat.ts`) — 그보다 조금 짧아야 물을 때마다 새로 받는다.
/// 창 둘이 번갈아 물어도 이 시간 안에는 한 번만 나간다.
const FRESH: Duration = Duration::from_secs(4 * 60 + 30);
/// 새로 못 받는 동안 이전 값을 대신 쓰는 한계. 넘으면 없는 것으로 친다(낡은 환율을 지금 값처럼 보이지 않게).
const STALE: Duration = Duration::from_secs(30 * 60);
/// 실패한 뒤 다시 묻기까지.
const RETRY: Duration = Duration::from_secs(60);
/// 응답 본문 상한 — 정상 응답은 100바이트 남짓이다.
const MAX_BODY: usize = 16 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Currency {
    Krw,
    Usd,
}

impl Currency {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Currency::Krw => "KRW",
            Currency::Usd => "USD",
        }
    }

    fn parse(code: &str) -> Option<Currency> {
        match code {
            "KRW" => Some(Currency::Krw),
            "USD" => Some(Currency::Usd),
            _ => None,
        }
    }
}

/// 저장된 표시 통화. 고른 적이 없거나 모르는 값이면 화면 언어를 따른다(한국어 → 원, 영어 → 달러).
pub(crate) fn currency_of(s: &Settings, lang: Lang) -> Currency {
    s.display_currency
        .as_deref()
        .and_then(Currency::parse)
        .unwrap_or(match lang {
            Lang::Ko => Currency::Krw,
            Lang::En => Currency::Usd,
        })
}

/// 토큰 1개의 값.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Rates {
    usdc_usd: f64,
    usdc_krw: f64,
    sol_usd: f64,
    sol_krw: f64,
}

/// 응답 본문 → 시세. 네 값이 모두 유한한 양수여야 하고, USDC 가 1달러에서 크게 벗어나거나 두 토큰이 말하는
/// 원/달러 환율이 서로 다르면 통째로 버린다(단위가 바뀌었거나 엉뚱한 응답 — 틀린 금액을 보이느니 안 보인다).
fn parse(v: &serde_json::Value) -> Option<Rates> {
    let num = |coin: &str, cur: &str| {
        v.get(coin)?
            .get(cur)?
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.0)
    };
    let r = Rates {
        usdc_usd: num("usd-coin", "usd")?,
        usdc_krw: num("usd-coin", "krw")?,
        sol_usd: num("solana", "usd")?,
        sol_krw: num("solana", "krw")?,
    };
    let fx_gap = (r.usdc_krw / r.usdc_usd) / (r.sol_krw / r.sol_usd);
    ((0.5..=2.0).contains(&r.usdc_usd) && (0.9..=1.1).contains(&fx_gap)).then_some(r)
}

/// 시각은 벽시계(`SystemTime`)로 잰다 — `Instant` 는 맥이 잠든 동안 멈춰서, 밤새 덮어 둔 뒤의 어제 값이 «방금 받은 값» 이 된다.
struct Cache {
    last: Option<(SystemTime, Rates)>,
    failed_at: Option<SystemTime>,
}

/// 받아 오는 동안 잠금을 쥔다 — 두 창이 동시에 물으면 뒤쪽은 기다렸다가 방금 받은 값을 쓴다.
static CACHE: tokio::sync::Mutex<Cache> = tokio::sync::Mutex::const_new(Cache {
    last: None,
    failed_at: None,
});

/// 지금 쓸 수 있는 값(`STALE` 안)과 새로 물어야 하는지. 시계가 뒤로 갔으면(나이를 못 잼) 낡은 것으로 친다.
fn plan(c: &Cache, now: SystemTime) -> (Option<Rates>, bool) {
    let within = |at: SystemTime, limit: Duration| now.duration_since(at).is_ok_and(|age| age < limit);
    let usable = c.last.filter(|(at, _)| within(*at, STALE)).map(|(_, r)| r);
    let fresh = c.last.is_some_and(|(at, _)| within(at, FRESH));
    let backing_off = c.failed_at.is_some_and(|at| within(at, RETRY));
    (usable, !fresh && !backing_off)
}

async fn fetch() -> Option<Rates> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(USER_AGENT)
        // 다른 곳으로 넘기는 응답은 따라가지 않는다 — 정해 둔 주소 하나에만 묻는다.
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let mut res = client.get(PRICE_URL).send().await.ok()?.error_for_status().ok()?;
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await.ok()? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BODY {
            return None;
        }
    }
    parse(&serde_json::from_slice(&body).ok()?)
}

async fn rates() -> Option<Rates> {
    let mut c = CACHE.lock().await;
    let now = SystemTime::now();
    // 시계가 뒤로 갔으면 «미래에 받은» 기록은 지운다 — 남겨 두면 시계가 따라잡는 순간 낡은 값이 방금 받은 값이 된다.
    let ahead = |at: SystemTime| now.duration_since(at).is_err();
    if c.last.is_some_and(|(at, _)| ahead(at)) {
        c.last = None;
    }
    if c.failed_at.is_some_and(ahead) {
        c.failed_at = None;
    }
    let (usable, ask) = plan(&c, now);
    if !ask {
        return usable;
    }
    match fetch().await {
        Some(r) => {
            c.last = Some((SystemTime::now(), r));
            c.failed_at = None;
            Some(r)
        }
        None => {
            c.failed_at = Some(SystemTime::now());
            usable
        }
    }
}

/// 화면에 넘기는 값 — 고른 통화와, 그 통화로 본 토큰 1개의 값. 값이 없으면(테스트넷·시세 실패) `None`.
/// `retry` = 메인넷인데 시세를 못 받았다 — 화면이 다음 5분 주기를 기다리지 않고 조금 뒤 한 번 더 묻는다.
#[derive(Serialize)]
pub(crate) struct FiatView {
    currency: &'static str,
    usdc: Option<f64>,
    sol: Option<f64>,
    retry: bool,
}

fn view(currency: Currency, r: Option<Rates>, on_mainnet: bool) -> FiatView {
    let pick = |usd: f64, krw: f64| match currency {
        Currency::Krw => krw,
        Currency::Usd => usd,
    };
    FiatView {
        currency: currency.code(),
        usdc: r.map(|r| pick(r.usdc_usd, r.usdc_krw)),
        sol: r.map(|r| pick(r.sol_usd, r.sol_krw)),
        retry: on_mainnet && r.is_none(),
    }
}

/// 지금 표시 통화("KRW" · "USD"). 시세를 기다리지 않는다 — 설정 줄이 네트워크 때문에 늦게 뜨지 않게 따로 둔다.
#[tauri::command]
pub(crate) fn get_display_currency() -> &'static str {
    currency_of(&read_settings(), crate::i18n::lang()).code()
}

/// 표시 통화와 시세. 실패가 없는 명령이다 — 시세를 못 받으면 값만 비워 돌려준다.
#[tauri::command]
pub(crate) async fn get_fiat() -> FiatView {
    let on_mainnet = active_chain().chain_id == policy::SOLANA_MAINNET_ID;
    let r = if on_mainnet { rates().await } else { None };
    // 통화는 시세를 기다린 뒤에 읽는다 — 기다리는 사이 바꾼 통화가 옛 값으로 돌아가지 않게.
    let currency = currency_of(&read_settings(), crate::i18n::lang());
    view(currency, r, on_mainnet)
}

/// 표시 통화를 고른다("KRW" · "USD"). 앱 관리 칸이라 «저장하기» 와 무관하게 바로 저장된다.
#[tauri::command]
pub(crate) fn set_display_currency(currency: String) -> Result<(), String> {
    let c = Currency::parse(&currency)
        .ok_or_else(|| ts!("알 수 없는 통화입니다", "Unknown currency").to_string())?;
    let mut s = read_settings_for_update().ok_or_else(|| {
        ts!(
            "설정 파일을 읽지 못해서 저장하지 않았습니다",
            "Couldn't read the settings file, so nothing was saved."
        )
        .to_string()
    })?;
    s.display_currency = Some(c.code().to_string());
    save_settings(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Rates {
        Rates { usdc_usd: 1.0, usdc_krw: 1400.0, sol_usd: 150.0, sol_krw: 210_000.0 }
    }

    #[test]
    fn currency_follows_language_until_chosen() {
        let mut s = Settings::default();
        assert_eq!(currency_of(&s, Lang::Ko), Currency::Krw);
        assert_eq!(currency_of(&s, Lang::En), Currency::Usd);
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
        // 처음 — 값이 없으니 묻는다.
        assert_eq!(plan(&Cache { last: None, failed_at: None }, t0), (None, true));
        let got = Cache { last: Some((t0, r)), failed_at: None };
        // 4분 30초 안 — 그대로 쓰고 안 묻는다.
        assert_eq!(plan(&got, at(269)), (Some(r), false));
        // 화면이 5분 뒤에 물으면 — 다시 받되, 못 받으면 쓸 이전 값이 있다.
        assert_eq!(plan(&got, at(300)), (Some(r), true));
        // 30분 뒤 — 이전 값은 버린다.
        assert_eq!(plan(&got, at(1801)), (None, true));
        // 방금 실패 — 1분은 다시 안 묻는다(이전 값이 있으면 그걸 쓴다).
        let failed = Cache { last: Some((t0, r)), failed_at: Some(at(400)) };
        assert_eq!(plan(&failed, at(430)), (Some(r), false));
        assert_eq!(plan(&failed, at(461)), (Some(r), true));
        let never = Cache { last: None, failed_at: Some(t0) };
        assert_eq!(plan(&never, at(30)), (None, false));
        // 시계가 뒤로 갔다 — 받은 시각이 미래면 믿지 않고 다시 묻는다.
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
    fn view_picks_the_chosen_currency_and_hides_when_unknown() {
        let v = view(Currency::Krw, Some(sample()), true);
        assert_eq!((v.currency, v.usdc, v.sol, v.retry), ("KRW", Some(1400.0), Some(210_000.0), false));
        let v = view(Currency::Usd, Some(sample()), true);
        assert_eq!((v.currency, v.usdc, v.sol, v.retry), ("USD", Some(1.0), Some(150.0), false));
        // 메인넷에서 못 받았으면 곧 다시 묻게 하고, 테스트넷은 원래 값이 없으니 다시 묻지 않는다.
        let v = view(Currency::Usd, None, true);
        assert_eq!((v.currency, v.usdc, v.sol, v.retry), ("USD", None, None, true));
        assert!(!view(Currency::Usd, None, false).retry);
    }
}
