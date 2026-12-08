// 파트너 디렉터리 JSON 검증 및 정규화.

use std::collections::HashSet;

use serde::Deserialize;

use crate::i18n::{tf, ts};

use super::{DirectoryEndpoint, DirectoryPayTo, DirectoryProvider};

const MAX_ENDPOINTS: usize = 30;
const MAX_IMPORT_BYTES: usize = 256 * 1024;
const BUILTIN_IDS: [&str; 1] = ["budu-port-krpus"];

#[derive(Deserialize)]
#[serde(untagged)]
enum ImportPayload {
    Bundle {
        #[serde(default)]
        v: Option<u32>,
        providers: Vec<DirectoryProvider>,
    },
    List(Vec<DirectoryProvider>),
    Single(Box<DirectoryProvider>),
}

fn clean_text(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_control() && !crate::policy::is_hidden_char(*c))
        .collect::<String>()
        .trim()
        .chars()
        .take(max_chars)
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn valid_id(s: &str) -> bool {
    let b = s.as_bytes();
    (2..=64).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_' | b'.'))
}

fn valid_price(raw: &str) -> Option<String> {
    let s = raw.trim().trim_start_matches('$').trim();
    if s.is_empty() || s.len() > 20 {
        return None;
    }
    let mut parts = s.split('.');
    let whole = parts.next()?;
    let frac = parts.next();
    if parts.next().is_some() || whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(f) = frac {
        if f.is_empty() || f.len() > 6 || !f.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    Some(s.to_string())
}

fn validate_base_url(raw: &str, has_devnet: bool) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(trimmed)
        .map_err(|_| ts!("base_url 형식이 올바르지 않습니다.", "Invalid base_url format.").to_string())?;
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        return Err(ts!("base_url 에 인증 정보·쿼리·프래그먼트를 넣을 수 없습니다.", "base_url cannot contain credentials, query, or fragment.").into());
    }
    let host = url.host_str().unwrap_or("");
    let loopback = matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]");
    match url.scheme() {
        "https" => {}
        "http" if has_devnet && loopback => {}
        _ => {
            return Err(ts!(
                "base_url 은 HTTPS 여야 합니다(데브넷 로컬 주소 제외).",
                "base_url must use HTTPS (except local devnet loopback)."
            )
            .into());
        }
    }
    Ok(trimmed.to_string())
}

pub(super) fn normalize_provider(raw: DirectoryProvider) -> Result<DirectoryProvider, String> {
    let id = raw.id.trim().to_ascii_lowercase();
    if !valid_id(&id) {
        return Err(tf!("공급사 ID 형식이 올바르지 않습니다: {id}", "Invalid provider ID: {id}"));
    }
    if BUILTIN_IDS.contains(&id.as_str()) {
        return Err(ts!("기본 내장 공급사 ID 는 덮어쓸 수 없습니다.", "Built-in provider IDs cannot be overwritten.").into());
    }
    let name = clean_text(&raw.name, 64);
    if name.is_empty() {
        return Err(ts!("공급사 이름이 비어 있습니다.", "Provider name is empty.").into());
    }
    let country_code = raw.country_code.trim().to_ascii_uppercase();
    if country_code.len() != 2 || !country_code.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(ts!("country_code 는 2자리 영문 코드여야 합니다(예: KR, SG).", "country_code must be a 2-letter code (e.g. KR, SG).").into());
    }
    let port_code = raw.port_code.trim().to_ascii_uppercase();
    if !(2..=12).contains(&port_code.len()) || !port_code.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) {
        return Err(ts!("port_code 는 2~12자 영문·숫자 코드여야 합니다(예: KRPUS).", "port_code must be 2–12 alphanumeric characters (e.g. KRPUS).").into());
    }
    let port_label = clean_text(&raw.port_label, 48);
    if port_label.is_empty() {
        return Err(ts!("항만 표시 이름(port_label)이 비어 있습니다.", "port_label is empty.").into());
    }

    let mainnet = raw.pay_to.mainnet.trim().to_string();
    let devnet = raw.pay_to.devnet.trim().to_string();
    if mainnet.is_empty() && devnet.is_empty() {
        return Err(ts!("pay_to 에 mainnet 또는 devnet 솔라나 주소가 하나 이상 필요합니다.", "pay_to requires at least one mainnet or devnet Solana address.").into());
    }
    if !mainnet.is_empty() && crate::solana::parse_pubkey(&mainnet).is_none() {
        return Err(ts!("pay_to.mainnet 이 올바른 솔라나 주소가 아닙니다.", "pay_to.mainnet is not a valid Solana address.").into());
    }
    if !devnet.is_empty() && crate::solana::parse_pubkey(&devnet).is_none() {
        return Err(ts!("pay_to.devnet 이 올바른 솔라나 주소가 아닙니다.", "pay_to.devnet is not a valid Solana address.").into());
    }
    let base_url = validate_base_url(&raw.base_url, mainnet.is_empty() && !devnet.is_empty())?;
    let org_domain = if raw.org_domain.trim().is_empty() {
        String::new()
    } else {
        crate::identity::normalize_domain(&raw.org_domain)
            .ok_or_else(|| ts!("org_domain 형식이 올바르지 않습니다.", "Invalid org_domain format.").to_string())?
    };

    if raw.endpoints.is_empty() || raw.endpoints.len() > MAX_ENDPOINTS {
        return Err(tf!(
            "endpoints 는 1~{MAX_ENDPOINTS}개 사이여야 합니다.",
            "endpoints must contain 1–{MAX_ENDPOINTS} entries."
        ));
    }
    let mut seen_paths = HashSet::new();
    let mut endpoints = Vec::with_capacity(raw.endpoints.len());
    for ep in raw.endpoints {
        let p = ep.path.trim().to_string();
        if !p.starts_with('/') || p.len() < 2 || p.len() > 120 || p.contains("//") || p.contains("..") || p.chars().any(char::is_whitespace) {
            return Err(tf!("엔드포인트 경로가 올바르지 않습니다: {p}", "Invalid endpoint path: {p}"));
        }
        if !seen_paths.insert(p.to_ascii_lowercase()) {
            return Err(tf!("중복된 엔드포인트 경로입니다: {p}", "Duplicate endpoint path: {p}"));
        }
        let title = clean_text(&ep.title, 80);
        if title.is_empty() {
            return Err(tf!("엔드포인트({p}) 제목이 비어 있습니다.", "Endpoint ({p}) title is empty."));
        }
        let price_usdc = valid_price(&ep.price_usdc)
            .ok_or_else(|| tf!("엔드포인트({p}) price_usdc 형식이 올바르지 않습니다.", "Invalid price_usdc for endpoint ({p})."))?;
        let billing_mode = match ep.billing_mode.trim() {
            "public_raw_free" | "public_raw_paid" | "processed_brief" | "partner_api" => ep.billing_mode.trim().to_string(),
            _ => return Err(tf!("엔드포인트({p}) billing_mode 가 올바르지 않습니다.", "Invalid billing_mode for endpoint ({p}).")),
        };
        endpoints.push(DirectoryEndpoint {
            path: p,
            title,
            title_en: clean_text(&ep.title_en, 80),
            price_usdc,
            billing_mode,
            fresh_secs: ep.fresh_secs.min(86_400 * 30),
            source_label: clean_text(&ep.source_label, 80),
        });
    }

    Ok(DirectoryProvider {
        id,
        name,
        name_en: clean_text(&raw.name_en, 64),
        operator: clean_text(&raw.operator, 64),
        country_code,
        port_code,
        port_label,
        port_label_en: clean_text(&raw.port_label_en, 48),
        base_url,
        org_domain,
        pay_on_success: raw.pay_on_success,
        pay_to: DirectoryPayTo { mainnet, devnet },
        endpoints,
    })
}

pub(super) fn parse_import_json(raw_json: &str) -> Result<Vec<DirectoryProvider>, String> {
    if raw_json.len() > MAX_IMPORT_BYTES {
        return Err(ts!("가져올 JSON 크기가 256 KB 를 넘습니다.", "Import JSON exceeds 256 KB.").into());
    }
    let payload: ImportPayload = serde_json::from_str(raw_json.trim())
        .map_err(|_| ts!("파트너 디렉터리 JSON 형식을 읽지 못했습니다.", "Couldn't parse partner directory JSON.").to_string())?;
    let raw_list = match payload {
        ImportPayload::Bundle { v, providers } => {
            if let Some(ver) = v {
                if ver != 1 {
                    return Err(ts!("지원하지 않는 디렉터리 스키마 버전입니다(v=1만 지원).", "Unsupported directory schema version (v=1 only).").into());
                }
            }
            providers
        }
        ImportPayload::List(list) => list,
        ImportPayload::Single(one) => vec![*one],
    };
    if raw_list.is_empty() {
        return Err(ts!("가져올 공급사 항목이 비어 있습니다.", "No providers found in the JSON.").into());
    }
    let mut out = Vec::with_capacity(raw_list.len());
    let mut ids = HashSet::new();
    for item in raw_list {
        let p = normalize_provider(item)?;
        if !ids.insert(p.id.clone()) {
            let pid = &p.id;
            return Err(tf!("가져온 JSON 안에 중복된 공급사 ID 가 있습니다: {pid}", "Duplicate provider ID in JSON: {pid}"));
        }
        out.push(p);
    }
    Ok(out)
}

/// 디스크에서 읽은 공급사 목록 전체의 의미상 무결성(개별 검증·예약 ID·중복 ID·개수 상한)을 검사한다.
pub(super) fn validate_stored_providers(raw_list: Vec<DirectoryProvider>, max_providers: usize) -> Result<Vec<DirectoryProvider>, String> {
    if raw_list.len() > max_providers {
        return Err(tf!(
            "파트너 공급사 수가 상한({max_providers})을 초과했습니다.",
            "Partner provider count exceeds limit ({max_providers})."
        ));
    }
    let mut out = Vec::with_capacity(raw_list.len());
    let mut ids = HashSet::new();
    for item in raw_list {
        let p = normalize_provider(item)?;
        if !ids.insert(p.id.clone()) {
            let pid = &p.id;
            return Err(tf!(
                "디렉터리 파일 안에 중복된 공급사 ID 가 있습니다: {pid}",
                "Duplicate provider ID in directory file: {pid}"
            ));
        }
        out.push(p);
    }
    Ok(out)
}
