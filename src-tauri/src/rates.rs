// 표시 통화(끄기 · KRW · USD)와 시세 — 홈의 «≈ ₩…» 보조 표시 전용.
//
// 결제·한도·서명은 이 값을 읽지 않는다. «끄기» 이거나 테스트넷이면 시세 서버에 요청하지 않는다.
// 밖으로 나가는 것은 주소·잔액이 없는 고정 URL 요청 하나다(PRIVACY.md «외부로 나가는 정보»).

use std::sync::atomic::{AtomicU64, Ordering};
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
    Off,
    Krw,
    Usd,
}

impl Currency {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Currency::Off => "OFF",
            Currency::Krw => "KRW",
            Currency::Usd => "USD",
        }
    }

    fn parse(code: &str) -> Option<Currency> {
        match code {
            "OFF" => Some(Currency::Off),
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
/// OFF 저장과 새 시세 요청 시작을 직렬화한다(await 너머로 쥐지 않는다).
static CURRENCY_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// OFF 로 바뀔 때마다 올라가는 세대 + 알림 — 진행 중인 시세 요청도 즉시 취소한다.
static OFF_GEN: AtomicU64 = AtomicU64::new(0);
static OFF_NOTIFY: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// 지금 쓸 수 있는 값(`STALE` 안)과 그 수신 시각, 그리고 새로 물어야 하는지.
fn plan(c: &Cache, now: SystemTime) -> (Option<(SystemTime, Rates)>, bool) {
    let within = |at: SystemTime, limit: Duration| now.duration_since(at).is_ok_and(|age| age < limit);
    let usable = c.last.filter(|(at, _)| within(*at, STALE));
    let fresh = c.last.is_some_and(|(at, _)| within(at, FRESH));
    let backing_off = c.failed_at.is_some_and(|at| within(at, RETRY));
    (usable, !fresh && !backing_off)
}

async fn wait_for_off(gen: u64) {
    loop {
        let notified = OFF_NOTIFY.notified();
        if OFF_GEN.load(Ordering::Acquire) != gen {
            return;
        }
        notified.await;
    }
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

async fn rates() -> Option<(SystemTime, Rates)> {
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
    // OFF 저장과 겹쳐 새 HTTP 요청이 시작되지 않게 저장 직렬화 잠금 안에서 다시 확인한다.
    let gen = {
        let _g = CURRENCY_GATE.lock().unwrap_or_else(|e| e.into_inner());
        if currency_of(&read_settings(), crate::i18n::lang()) == Currency::Off
            || active_chain().chain_id != policy::SOLANA_MAINNET_ID
        {
            return None;
        }
        OFF_GEN.load(Ordering::Acquire)
    };
    let fetched = tokio::select! {
        r = fetch() => Some(r),
        () = wait_for_off(gen) => None,
    };
    match fetched {
        None => None,
        Some(Some(r)) => {
            let at = SystemTime::now();
            c.last = Some((at, r));
            c.failed_at = None;
            Some((at, r))
        }
        Some(None) => {
            c.failed_at = Some(SystemTime::now());
            usable
        }
    }
}

/// 시세 표시 상태 — 화면이 «꺼짐 · 테스트넷 · 정상 · 확인 불가» 를 구분해 안내할 수 있게 명시한다.
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FiatStatus {
    Off,
    Testnet,
    Ok,
    Unavailable,
}

/// 화면에 넘기는 값 — 고른 통화·상태와, 그 통화로 본 토큰 1개의 값, 마지막 수신 경과 초(`age_secs`).
/// `retry` = 메인넷에서 표시 통화가 켜져 있는데 시세를 못 받았다 — 화면이 조금 뒤 다시 묻는다.
#[derive(Serialize)]
pub(crate) struct FiatView {
    currency: &'static str,
    status: FiatStatus,
    usdc: Option<f64>,
    sol: Option<f64>,
    age_secs: Option<u64>,
    retry: bool,
}

fn view(currency: Currency, r: Option<(SystemTime, Rates)>, on_mainnet: bool, now: SystemTime) -> FiatView {
    if currency == Currency::Off {
        return FiatView { currency: currency.code(), status: FiatStatus::Off, usdc: None, sol: None, age_secs: None, retry: false };
    }
    if !on_mainnet {
        return FiatView { currency: currency.code(), status: FiatStatus::Testnet, usdc: None, sol: None, age_secs: None, retry: false };
    }
    let pick = |usd: f64, krw: f64| match currency {
        Currency::Krw => krw,
        Currency::Usd => usd,
        Currency::Off => unreachable!(),
    };
    let fresh = r.and_then(|(at, rates)| {
        let age = now.duration_since(at).ok()?;
        (age < STALE).then_some((age.as_secs(), rates))
    });
    match fresh {
        Some((age_secs, r)) => FiatView {
            currency: currency.code(),
            status: FiatStatus::Ok,
            usdc: Some(pick(r.usdc_usd, r.usdc_krw)),
            sol: Some(pick(r.sol_usd, r.sol_krw)),
            age_secs: Some(age_secs),
            retry: false,
        },
        None => FiatView {
            currency: currency.code(),
            status: FiatStatus::Unavailable,
            usdc: None,
            sol: None,
            age_secs: None,
            retry: true,
        },
    }
}

/// 지금 표시 통화("OFF" · "KRW" · "USD"). 시세를 기다리지 않는다 — 설정 줄이 네트워크 때문에 늦게 뜨지 않게 따로 둔다.
#[tauri::command]
pub(crate) fn get_display_currency() -> &'static str {
    currency_of(&read_settings(), crate::i18n::lang()).code()
}

/// 표시 통화와 시세. 실패가 없는 명령이다 — 끄기·테스트넷이면 시세 서버에 묻지 않는다.
#[tauri::command]
pub(crate) async fn get_fiat() -> FiatView {
    let on_mainnet = active_chain().chain_id == policy::SOLANA_MAINNET_ID;
    let before = currency_of(&read_settings(), crate::i18n::lang());
    if before == Currency::Off || !on_mainnet {
        return view(before, None, on_mainnet, SystemTime::now());
    }
    let r = rates().await;
    // 기다리는 사이 통화나 네트워크가 바뀌었을 수 있어 다시 읽는다.
    let after_mainnet = active_chain().chain_id == policy::SOLANA_MAINNET_ID;
    let after = currency_of(&read_settings(), crate::i18n::lang());
    view(
        after,
        if after_mainnet && after != Currency::Off { r } else { None },
        after_mainnet,
        SystemTime::now(),
    )
}

/// 표시 통화를 고른다("OFF" · "KRW" · "USD"). 앱 관리 칸이라 «저장하기» 와 무관하게 바로 저장된다.
#[tauri::command]
pub(crate) fn set_display_currency(currency: String) -> Result<(), String> {
    let c = Currency::parse(&currency)
        .ok_or_else(|| ts!("알 수 없는 통화입니다", "Unknown currency").to_string())?;
    let _g = CURRENCY_GATE.lock().unwrap_or_else(|e| e.into_inner());
    crate::settings::with_settings_lock(|| {
        let mut s = read_settings_for_update().ok_or_else(|| {
            ts!(
                "설정 파일을 읽지 못해서 저장하지 않았습니다",
                "Couldn't read the settings file, so nothing was saved."
            )
            .to_string()
        })?;
        s.display_currency = Some(c.code().to_string());
        save_settings(&s)
    })?;
    if c == Currency::Off {
        OFF_GEN.fetch_add(1, Ordering::Release);
        OFF_NOTIFY.notify_waiters();
    }
    Ok(())
}

#[cfg(test)]
mod tests;
