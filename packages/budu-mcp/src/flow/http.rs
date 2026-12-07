// HTTP 클라이언트와 결제 헤더를 실어도 되는 주소 판정.

use super::*;

pub(super) type RedirectHops = std::sync::Arc<std::sync::Mutex<Vec<reqwest::Url>>>;

pub(super) fn http_client() -> Result<reqwest::Client, String> {
    http_client_tracking_redirects().map(|(client, _)| client)
}

/// 최초 probe 용 HTTP 클라이언트 — 리다이렉트를 따라가되 실제로 거친 홉 URL 을 모두 기록한다.
/// **인자 없는 GET 일 때만** 쓴다 — method·headers·body 가 있으면 첫 요청도 리다이렉트를 따라가지 않는다
/// (301/302 는 POST 를 GET 으로 바꾸고 body 를 버리며, 호출자 헤더는 다른 호스트로도 따라간다).
pub(super) fn http_client_tracking_redirects() -> Result<(reqwest::Client, RedirectHops), String> {
    let hops = std::sync::Arc::new(std::sync::Mutex::new(Vec::<reqwest::Url>::new()));
    let hops_for_policy = hops.clone();
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("too many redirects");
        }
        let next = attempt.url();
        if !matches!(next.scheme(), "https" | "http") {
            return attempt.error("unsupported redirect scheme");
        }
        if !next.username().is_empty() || next.password().is_some() {
            return attempt.error("redirect URL contains credentials");
        }
        if next.query().is_some() && !payment_url_ok(next) {
            return attempt.error("refusing cleartext http redirect with query parameters");
        }
        if let Ok(mut g) = hops_for_policy.lock() {
            if g.is_empty() {
                if let Some(first) = attempt.previous().first() {
                    g.push(first.clone());
                }
            }
            g.push(next.clone());
        }
        attempt.follow()
    });
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(policy)
        .build()
        .map_err(|e| {
            tf!(
                "HTTP 클라이언트 생성 실패: {e}",
                "Couldn't create the HTTP client: {e}"
            )
        })?;
    Ok((client, hops))
}

/// 결제 재요청 전용 — **리다이렉트를 따라가지 않는다**(`Policy::none`). PAYMENT-SIGNATURE/X-PAYMENT
/// (서명된 EIP-3009 인가)는 reqwest 의 cross-host 민감 헤더 제거 대상이 아니라, 리다이렉트를 따라가면
/// 다른 origin 으로 서명이 유출될 수 있다 → 402 를 낸 바로 그 최종 URL 에만 결제 헤더를 보낸다.
pub(super) fn http_client_no_redirect() -> Result<reqwest::Client, String> {
    http_client_no_redirect_for(HTTP_TIMEOUT)
}

/// 요청당 시간 상한(기본).
const HTTP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// 서명 갈래의 결제 재요청 시간 상한 — 이미지 생성처럼 응답까지 수십 초 걸리는 유료 API 가 있다.
/// 30초에 끊으면 페이실리테이터는 정산했는데 콘텐츠는 못 받는다.
pub(super) const PAID_SIGNED_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);

pub(super) fn http_client_no_redirect_for(timeout: std::time::Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| {
            tf!(
                "HTTP 클라이언트 생성 실패: {e}",
                "Couldn't create the HTTP client: {e}"
            )
        })
}

/// 결제 헤더를 실어도 되는 주소인가 — https, 또는 이 컴퓨터 안의 개발 서버(localhost·루프백 IP)만.
pub(super) fn payment_url_ok(u: &reqwest::Url) -> bool {
    if u.scheme() == "https" {
        return true;
    }
    if u.scheme() != "http" {
        return false;
    }
    let Some(host) = u.host_str() else {
        return false;
    };
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        return ip.is_loopback();
    }
    let d = host.trim_end_matches('.').to_ascii_lowercase();
    d == "localhost" || d.ends_with(".localhost")
}

/// 공유 영수증·검증 링크·내역에 안전하게 담을 URL — userinfo·query·fragment(서명 URL 토큰·API 키)를 뗀다.
pub(super) fn display_safe_url(raw: &str) -> String {
    let Ok(mut u) = reqwest::Url::parse(raw) else {
        return raw.to_string();
    };
    let _ = u.set_username("");
    let _ = u.set_password(None);
    u.set_query(None);
    u.set_fragment(None);
    u.to_string()
}
