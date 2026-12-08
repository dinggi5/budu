// 무역·항만 데이터 디렉터리 — 외부 파트너 JSON 메타데이터 로컬 저장·검증 및 수동 도메인 확인.
//
// 원칙:
//   - 앱은 디렉터리 화면을 열 때 외부 판매자 서버로 자동 요청을 보내지 않는다(PRIVACY.md).
//   - 사용자가 직접 가져온 파트너 JSON 만 `~/.budu/directory_partners.json` 에 검증 후 보관한다.
//   - JSON 에 적힌 `domain_verified` 값은 그대로 신뢰하지 않고, 사용자가 명시적으로 «도메인 확인» 을 누를 때만
//     `https://<domain>/.well-known/budu.json` 을 리다이렉트·프록시·비전역 IP 없이 조회해 수취 지갑 일치 여부를 판정한다.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::{tf, ts};
use crate::store::{budu_dir, read_to_string_limited, write_atomic};

mod validate;

const MAX_PROVIDERS: usize = 100;
const MAX_FILE_BYTES: u64 = 1 << 20;
const MAX_BUDU_JSON_BYTES: usize = 64 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct DirectoryPayTo {
    #[serde(default)]
    pub(crate) mainnet: String,
    #[serde(default)]
    pub(crate) devnet: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct DirectoryEndpoint {
    pub(crate) path: String,
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) title_en: String,
    pub(crate) price_usdc: String,
    #[serde(default = "default_billing_mode")]
    pub(crate) billing_mode: String,
    #[serde(default)]
    pub(crate) fresh_secs: u64,
    #[serde(default)]
    pub(crate) source_label: String,
}

fn default_billing_mode() -> String {
    "partner_api".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct DirectoryProvider {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) name_en: String,
    #[serde(default)]
    pub(crate) operator: String,
    pub(crate) country_code: String,
    pub(crate) port_code: String,
    pub(crate) port_label: String,
    #[serde(default)]
    pub(crate) port_label_en: String,
    pub(crate) base_url: String,
    #[serde(default)]
    pub(crate) org_domain: String,
    #[serde(default)]
    pub(crate) pay_on_success: bool,
    #[serde(default)]
    pub(crate) pay_to: DirectoryPayTo,
    pub(crate) endpoints: Vec<DirectoryEndpoint>,
}

#[derive(Serialize)]
pub(crate) struct DirectoryPartnerList {
    pub(crate) providers: Vec<DirectoryProvider>,
    pub(crate) error: Option<String>,
}

#[derive(Serialize, Debug, PartialEq)]
pub(crate) struct DirectoryDomainCheck {
    pub(crate) state: String,
    pub(crate) name: String,
}

static DIR_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn dir_guard() -> std::sync::MutexGuard<'static, ()> {
    DIR_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn partners_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("directory_partners.json"))
}

fn read_partners_checked() -> Result<Vec<DirectoryProvider>, String> {
    let text = match read_to_string_limited(&partners_path()?, MAX_FILE_BYTES) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let raw: Vec<DirectoryProvider> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    validate::validate_stored_providers(raw, MAX_PROVIDERS)
}

fn write_partners_checked(providers: &[DirectoryProvider], max_bytes: u64) -> Result<(), String> {
    let mut bytes = serde_json::to_vec_pretty(providers)
        .map_err(|e| tf!("디렉터리 직렬화 실패: {e}", "Failed to serialize directory: {e}"))?;
    bytes.push(b'\n');
    if (bytes.len() as u64) > max_bytes {
        return Err(ts!(
            "파트너 디렉터리 전체 크기가 상한(1 MiB)을 초과해 저장하지 않았습니다.",
            "Partner directory exceeds the 1 MiB size limit, so nothing was saved."
        )
        .into());
    }
    write_atomic(&partners_path()?, &bytes)
}

#[tauri::command]
pub(crate) fn get_custom_directory() -> DirectoryPartnerList {
    match read_partners_checked() {
        Ok(providers) => DirectoryPartnerList { providers, error: None },
        Err(e) => DirectoryPartnerList {
            providers: Vec::new(),
            error: Some(tf!(
                "파트너 디렉터리 파일(directory_partners.json)을 읽지 못했습니다: {e}",
                "Couldn't read partner directory file (directory_partners.json): {e}"
            )),
        },
    }
}

#[tauri::command]
pub(crate) fn import_directory_partner(raw_json: String) -> Result<Vec<DirectoryProvider>, String> {
    let incoming = validate::parse_import_json(&raw_json)?;
    let _g = dir_guard();
    let mut existing = read_partners_checked().map_err(|e| {
        tf!(
            "기존 파트너 디렉터리 파일을 읽지 못해 저장하지 않았습니다: {e}",
            "Couldn't read existing partner directory, so nothing was saved: {e}"
        )
    })?;
    for p in incoming {
        if let Some(slot) = existing.iter_mut().find(|cur| cur.id == p.id) {
            *slot = p;
        } else {
            if existing.len() >= MAX_PROVIDERS {
                return Err(tf!(
                    "파트너 공급사는 최대 {MAX_PROVIDERS}곳까지 등록할 수 있습니다.",
                    "Up to {MAX_PROVIDERS} partner providers can be saved."
                ));
            }
            existing.push(p);
        }
    }
    write_partners_checked(&existing, MAX_FILE_BYTES)?;
    Ok(existing)
}

#[tauri::command]
pub(crate) fn remove_directory_partner(id: String) -> Result<Vec<DirectoryProvider>, String> {
    let target = id.trim().to_ascii_lowercase();
    let _g = dir_guard();
    let mut existing = read_partners_checked().map_err(|e| {
        tf!(
            "파트너 디렉터리 파일을 읽지 못해 삭제하지 못했습니다: {e}",
            "Couldn't read partner directory, so nothing was removed: {e}"
        )
    })?;
    let before = existing.len();
    existing.retain(|p| p.id != target);
    if existing.len() != before {
        write_partners_checked(&existing, MAX_FILE_BYTES)?;
    }
    Ok(existing)
}

/// IANA Special-Purpose Address Registry 기준으로 전역 도달 가능한 공인 IPv4 만 허용한다.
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

/// IANA IPv6 Global Unicast(`2000::/3`) 중 특수 용도(IETF·문서·6to4 등)를 제외한 공인 주소만 허용한다.
/// (`::`, `::1`, `::ffff:0:0/96`, NAT64 `64:ff9b::/96`·`64:ff9b:1::/48`, `100::/64`, ULA `fc00::/7`, `fe80::/10`, `ff00::/8` 등은 `2000::/3` 밖이라 전부 차단.)
fn is_global_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    if (s[0] & 0xe000) != 0x2000 {
        return false;
    }
    let ietf_proto = s[0] == 0x2001 && s[1] < 0x0200; // 2001::/23 (Teredo, Benchmarking, ORCHID 등)
    let doc_old = s[0] == 0x2001 && s[1] == 0x0db8; // 2001:db8::/32
    let deprecated_6to4 = s[0] == 0x2002; // 2002::/16
    let doc_rfc9637 = s[0] == 0x3fff && (s[1] & 0xf000) == 0x0000; // 3fff::/20
    !(ietf_proto || doc_old || deprecated_6to4 || doc_rfc9637)
}

pub(crate) fn is_global_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_global_v4(v4),
        IpAddr::V6(v6) => is_global_v6(v6),
    }
}

async fn resolve_global_https_addrs(host: String) -> Option<Vec<SocketAddr>> {
    let addrs = tauri::async_runtime::spawn_blocking(move || {
        (host.as_str(), 443).to_socket_addrs().ok().map(|it| it.collect::<Vec<_>>())
    })
    .await
    .ok()??;
    if addrs.is_empty() || !addrs.iter().all(|a| is_global_ip(a.ip())) {
        return None;
    }
    Some(addrs)
}

fn judge_domain_body(status: u16, body: &str, wallet: &str) -> DirectoryDomainCheck {
    let out = |s: &str, n: &str| DirectoryDomainCheck { state: s.into(), name: n.into() };
    if (300..400).contains(&status) {
        return out("redirect", "");
    }
    if status != 200 {
        return out("missing", "");
    }
    let Some(j) = serde_json::from_str::<serde_json::Value>(body).ok().filter(|v| v["v"] == 1) else {
        return out("format", "");
    };
    let name: String = j["name"].as_str().unwrap_or("").trim().chars().take(64).collect();
    let Some(list) = j["wallets"].as_array().filter(|_| !name.is_empty()) else {
        return out("format", "");
    };
    if !list.iter().any(|w| w.as_str() == Some(wallet)) {
        return out("wallet", &name);
    }
    out("ok", &name)
}

/// 사용자가 명시적으로 «도메인 확인» 을 눌렀을 때만 공급사 도메인의 `budu.json` 을 검증한다.
/// A/AAAA DNS 결과를 전역 IP 로 검증·고정하고 시스템 프록시·리다이렉트를 차단한다.
#[tauri::command]
pub(crate) async fn verify_directory_domain(domain: String, wallet: String) -> DirectoryDomainCheck {
    let out = |s: &str| DirectoryDomainCheck { state: s.into(), name: String::new() };
    let Some(norm) = crate::identity::normalize_domain(&domain) else {
        return out("invalid_domain");
    };
    let w = wallet.trim();
    if crate::solana::parse_pubkey(w).is_none() {
        return out("invalid_wallet");
    }
    let host = norm.split('/').next().unwrap_or("").to_string();
    let Some(pinned_addrs) = resolve_global_https_addrs(host.clone()).await else {
        return out("unreachable");
    };
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .resolve_to_addrs(&host, &pinned_addrs)
        .build()
    {
        Ok(c) => c,
        Err(_) => return out("unreachable"),
    };
    let mut res = match client.get(format!("https://{norm}/.well-known/budu.json")).send().await {
        Ok(r) => r,
        Err(_) => return out("unreachable"),
    };
    let status = res.status().as_u16();
    if (300..400).contains(&status) {
        return out("redirect");
    }
    if status != 200 {
        return out("missing");
    }
    let mut body = Vec::new();
    loop {
        match res.chunk().await {
            Ok(Some(chunk)) => {
                body.extend_from_slice(&chunk);
                if body.len() > MAX_BUDU_JSON_BYTES {
                    return out("format");
                }
            }
            Ok(None) => break,
            Err(_) => return out("unreachable"),
        }
    }
    let Ok(text) = std::str::from_utf8(&body) else {
        return out("format");
    };
    judge_domain_body(status, text, w)
}

#[cfg(test)]
mod tests;
