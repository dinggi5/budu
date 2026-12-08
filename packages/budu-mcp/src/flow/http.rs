// HTTP 클라이언트와 결제 헤더를 실어도 되는 주소 판정.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use super::*;

fn is_global_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    let cgnat = o[0] == 100 && (64..=127).contains(&o[1]);
    let ietf_protocol = o[0] == 192 && o[1] == 0 && o[2] == 0;
    let relay_6to4 = o[0] == 192 && o[1] == 88 && o[2] == 99;
    let benchmark = o[0] == 198 && (o[1] == 18 || o[1] == 19);
    let current_net = o[0] == 0;
    let reserved = o[0] >= 240;
    !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_broadcast()
        && !ip.is_documentation()
        && !ip.is_unspecified()
        && !ip.is_multicast()
        && !cgnat
        && !ietf_protocol
        && !relay_6to4
        && !benchmark
        && !current_net
        && !reserved
}

fn is_global_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    if (s[0] & 0xe000) != 0x2000 {
        return false;
    }
    let ietf_proto = s[0] == 0x2001 && s[1] < 0x0200;
    let doc_old = s[0] == 0x2001 && s[1] == 0x0db8;
    let deprecated_6to4 = s[0] == 0x2002;
    let doc_rfc9637 = s[0] == 0x3fff && (s[1] & 0xf000) == 0x0000;
    !(ietf_proto || doc_old || deprecated_6to4 || doc_rfc9637)
}

fn is_global_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_global_v4(v4),
        IpAddr::V6(v6) => is_global_v6(v6),
    }
}

fn is_local_url(u: &reqwest::Url) -> bool {
    let Some(host) = u.host_str() else {
        return false;
    };
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return ip.is_loopback();
    }
    let d = host.trim_end_matches('.').to_ascii_lowercase();
    d == "localhost" || d.ends_with(".localhost")
}

async fn resolve_global_hop(
    u: &reqwest::Url,
    remaining: std::time::Duration,
) -> Result<(String, Vec<SocketAddr>), String> {
    let host = u
        .host_str()
        .ok_or_else(|| ts!("리다이렉트 주소에 호스트가 없어요", "redirect URL has no host").to_string())?;
    let port = u
        .port_or_known_default()
        .ok_or_else(|| ts!("리다이렉트 포트를 알 수 없어요", "unknown redirect port").to_string())?;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<IpAddr>() {
        if !is_global_ip(ip) {
            return Err(ts!(
                "공개 주소에서 내부·사설 IP 로의 리다이렉트를 차단했습니다",
                "blocked redirect from public URL to non-global IP"
            )
            .into());
        }
        return Ok((bare.to_string(), vec![SocketAddr::new(ip, port)]));
    }
    let d = host.trim_end_matches('.').to_ascii_lowercase();
    if d == "localhost" || d.ends_with(".localhost") || d.ends_with(".local") {
        return Err(ts!(
            "공개 주소에서 로컬 호스트로의 리다이렉트를 차단했습니다",
            "blocked redirect from public URL to local host"
        )
        .into());
    }
    let addrs: Vec<SocketAddr> = tokio::time::timeout(remaining, tokio::net::lookup_host((bare, port)))
        .await
        .map_err(|_| ts!("리다이렉트 주소 확인 시간이 초과됐어요", "redirect DNS lookup timed out").to_string())?
        .map_err(|e| tf!("리다이렉트 주소 확인 실패: {e}", "failed to resolve redirect host: {e}"))?
        .collect();
    if addrs.is_empty() || !addrs.iter().all(|a| is_global_ip(a.ip())) {
        return Err(ts!(
            "공개 주소에서 내부망 IP 로 해석되는 리다이렉트를 차단했습니다",
            "blocked redirect resolving to non-global IP"
        )
        .into());
    }
    Ok((bare.to_string(), addrs))
}

/// 최초 probe 전송 — 인자 없는 GET(`follow = true`)만 최대 10홉까지 리다이렉트를 따라가며 거친 홉을 기록한다.
/// 공개 URL 에서 시작한 요청은 후속 홉마다 공인 IP 를 검증·고정(`.no_proxy()`)하고 전체 30초 마감을 공유한다.
pub(super) async fn send_probe(
    request: &FetchRequest,
    initial_url: &reqwest::Url,
    follow: bool,
) -> Result<(reqwest::Response, Vec<reqwest::Url>), String> {
    if !follow {
        let client = http_client_no_redirect()?;
        let resp = request
            .apply(&client, initial_url.as_str())
            .send()
            .await
            .map_err(|e| tf!("요청 실패: {e}", "The request failed: {e}"))?;
        return Ok((resp, Vec::new()));
    }
    let deadline = std::time::Instant::now() + HTTP_TIMEOUT;
    let remaining = || -> Result<std::time::Duration, String> {
        deadline
            .checked_duration_since(std::time::Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| ts!("요청 실패: 전체 제한 시간 초과", "The request failed: timed out").into())
    };
    let initial_local = is_local_url(initial_url);
    let mut cur = initial_url.clone();
    let mut hops: Vec<reqwest::Url> = Vec::new();
    let base_client = http_client_no_redirect_for(remaining()?)?;
    let mut resp = request
        .apply(&base_client, cur.as_str())
        .send()
        .await
        .map_err(|e| tf!("요청 실패: {e}", "The request failed: {e}"))?;

    for _ in 0..10 {
        let st = resp.status().as_u16();
        if !matches!(st, 301 | 302 | 303 | 307 | 308) {
            return Ok((resp, hops));
        }
        let Some(loc) = resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
        else {
            return Ok((resp, hops));
        };
        let next = cur
            .join(loc)
            .map_err(|e| tf!("요청 실패: 리다이렉트 주소 오류({e})", "The request failed: invalid redirect URL ({e})"))?;
        if !matches!(next.scheme(), "https" | "http") {
            return Err(ts!("요청 실패: 지원하지 않는 리다이렉트 스킴", "The request failed: unsupported redirect scheme").into());
        }
        if !next.username().is_empty() || next.password().is_some() {
            return Err(ts!("요청 실패: 리다이렉트 주소에 인증 정보가 들어 있음", "The request failed: redirect URL contains credentials").into());
        }
        if next.query().is_some() && !payment_url_ok(&next) {
            return Err(ts!("요청 실패: 평문 http 리다이렉트에 쿼리가 포함됨", "The request failed: refusing cleartext http redirect with query parameters").into());
        }
        let hop_client = if initial_local {
            http_client_no_redirect_for(remaining()?)?
        } else {
            let (host, addrs) = resolve_global_hop(&next, remaining()?)
                .await
                .map_err(|e| tf!("요청 실패: {e}", "The request failed: {e}"))?;
            reqwest::Client::builder()
                .timeout(remaining()?)
                .redirect(reqwest::redirect::Policy::none())
                .referer(false)
                .no_proxy()
                .resolve_to_addrs(&host, &addrs)
                .build()
                .map_err(|e| tf!("HTTP 클라이언트 생성 실패: {e}", "Couldn't create the HTTP client: {e}"))?
        };
        if hops.is_empty() {
            hops.push(cur.clone());
        }
        hops.push(next.clone());
        cur = next;
        resp = request
            .apply(&hop_client, cur.as_str())
            .send()
            .await
            .map_err(|e| tf!("요청 실패: {e}", "The request failed: {e}"))?;
    }
    if matches!(resp.status().as_u16(), 301 | 302 | 303 | 307 | 308)
        && resp.headers().contains_key(reqwest::header::LOCATION)
    {
        return Err(ts!("요청 실패: 리다이렉트가 너무 많습니다", "The request failed: too many redirects").into());
    }
    Ok((resp, hops))
}

/// 결제 재요청 전용 — **리다이렉트를 따라가지 않는다**(`Policy::none`, `Referer` 비활성). PAYMENT-SIGNATURE/X-PAYMENT
/// 는 reqwest 의 cross-host 민감 헤더 제거 대상이 아니라, 리다이렉트를 따라가면 다른 origin 으로 서명이 유출될 수 있다.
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
        .referer(false)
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
