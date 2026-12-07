// 응답 텍스트에서 다른 출처(Cross-Origin) URL origin 과 솔라나 주소를 선형 시간 O(n)으로 추출한다.
//
// - `http(s)://`, JSON 이스케이프 `http(s):\/\/`, HTML/Markdown 스킴 상대 링크(`//host/…`, `\/\/host\/…`)를
//   모두 잡는다. URL 전체가 아니라 authority(`host[:port]`)까지만 읽고 커서를 전진시키므로
//   Markdown `[https://a.com](https://evil.com/pay)` 나 쿼리 안 중첩 URL 도 놓치지 않는다.
// - 스캔 상한(512 KiB)이나 항목 상한(64건)에 도달하면 `partial = true` 로 표시해 닫힌 쪽으로 처리한다.

use reqwest::Url;

use super::origin_of_url;

/// 응답 본문 스캔 상한(512 KiB — 거대 응답으로 CPU 를 묶지 않게).
pub(crate) const MAX_SCAN_BYTES: usize = 512 * 1024;
/// 응답 1건당 보관할 최대 외부 origin / 솔라나 주소 개수.
pub(crate) const MAX_ITEMS_PER_ENTRY: usize = 64;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ExtractedRefs {
    pub(crate) cross_origins: Vec<String>,
    pub(crate) addresses: Vec<String>,
    /// 상한(512 KiB 또는 항목 64건)에 걸려 일부를 검사하지 못했으면 true.
    pub(crate) partial: bool,
}

fn push_unique(list: &mut Vec<String>, item: String, partial: &mut bool) {
    if list.iter().any(|x| x == &item) {
        return;
    }
    if list.len() < MAX_ITEMS_PER_ENTRY {
        list.push(item);
    } else {
        *partial = true;
    }
}

fn is_authority_stop(b: u8) -> bool {
    b.is_ascii_whitespace()
        || b.is_ascii_control()
        || matches!(
            b,
            b'/' | b'\\'
                | b'?'
                | b'#'
                | b'"'
                | b'\''
                | b'`'
                | b'<'
                | b'>'
                | b'['
                | b']'
                | b'('
                | b')'
                | b'{'
                | b'}'
                | b','
                | b';'
                | b'|'
                | b'^'
        )
}

/// `start` 부터 authority(`userinfo@host:port` 또는 `[ipv6]:port`) 끝 인덱스를 찾는다.
fn scan_authority_end(bytes: &[u8], start: usize) -> usize {
    if bytes.get(start) == Some(&b'[') {
        let limit = bytes.len().min(start + 64);
        let mut p = start + 1;
        while p < limit && bytes[p] != b']' && !is_authority_stop(bytes[p]) {
            p += 1;
        }
        if p < limit && bytes[p] == b']' {
            p += 1;
            if bytes.get(p) == Some(&b':') {
                p += 1;
                while p < bytes.len() && bytes[p].is_ascii_digit() {
                    p += 1;
                }
            }
            return p;
        }
        return start;
    }
    let mut p = start;
    while p < bytes.len() && !is_authority_stop(bytes[p]) {
        p += 1;
    }
    p
}

fn clean_authority(raw: &str) -> &str {
    if raw.ends_with(']') {
        raw
    } else {
        raw.trim_end_matches(['.', ':', '!'])
    }
}

/// 스킴 상대 링크(`//host/…`)가 주석이나 일반 경로가 아니라 실제 호스트인지 확인한다.
fn valid_scheme_relative_host(u: &Url) -> bool {
    let Some(h) = u.host_str() else {
        return false;
    };
    let bare = h.trim_start_matches('[').trim_end_matches(']');
    if bare.parse::<std::net::IpAddr>().is_ok() || h == "localhost" {
        return true;
    }
    let Some((_, tld)) = h.rsplit_once('.') else {
        return false;
    };
    tld.len() >= 2 && tld.as_bytes()[0].is_ascii_alphabetic()
}

fn record_authority(
    scheme: &str,
    auth: &str,
    require_rel_host: bool,
    source_origin: &str,
    cross_origins: &mut Vec<String>,
    partial: &mut bool,
) {
    let auth = clean_authority(auth);
    if auth.is_empty() {
        return;
    }
    let Ok(u) = Url::parse(&format!("{scheme}://{auth}")) else {
        return;
    };
    if require_rel_host && !valid_scheme_relative_host(&u) {
        return;
    }
    if let Some(orig) = origin_of_url(&u) {
        if orig != source_origin {
            push_unique(cross_origins, orig, partial);
        }
    }
}

/// 응답 텍스트에서 `source_origin` 과 **다른 출처의 origin** 목록과 **솔라나 주소** 목록을 추출한다.
pub(crate) fn extract_references(text: &str, source_origin: &str) -> ExtractedRefs {
    let mut partial = text.len() > MAX_SCAN_BYTES;
    let scan = if !partial {
        text
    } else {
        let mut end = MAX_SCAN_BYTES;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        &text[..end]
    };

    let source_scheme = if source_origin.starts_with("http://") {
        "http"
    } else {
        "https"
    };
    let mut cross_origins = Vec::new();
    let mut addresses = Vec::new();
    let bytes = scan.as_bytes();

    // 1) http(s)://, JSON 이스케이프 http(s):\/\/, 스킴 상대 링크(//host, \/\/host) 단일 선형 스캔.
    let mut i = 0;
    while i + 3 <= bytes.len() {
        // 1-a) 명시적 http(s):// 또는 http(s):\/\/
        if bytes[i..].len() >= 7
            && bytes[i..i + 4].eq_ignore_ascii_case(b"http")
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
        {
            let mut p = i + 4;
            let is_https = p < bytes.len() && matches!(bytes[p], b's' | b'S');
            if is_https {
                p += 1;
            }
            let sep_len = if bytes[p..].starts_with(b"://") {
                3
            } else if bytes[p..].starts_with(b":\\/\\/") {
                5
            } else {
                0
            };
            if sep_len > 0 {
                let auth_start = p + sep_len;
                let mut auth_end = scan_authority_end(bytes, auth_start);
                while auth_end > auth_start && !scan.is_char_boundary(auth_end) {
                    auth_end -= 1;
                }
                let scheme = if is_https { "https" } else { "http" };
                record_authority(
                    scheme,
                    &scan[auth_start..auth_end],
                    false,
                    source_origin,
                    &mut cross_origins,
                    &mut partial,
                );
                // authority 끝까지만 전진해 경로·쿼리·Markdown 링크 목적지 안의 중첩 URL 도 모두 잡는다.
                i = auth_end.max(auth_start);
                continue;
            }
        }

        // 1-b) 스킴 상대 링크: href="//evil.com/pay", [x](//evil.com), "\/\/evil.com\/pay"
        let rel_sep = if bytes[i..].starts_with(b"//") {
            2
        } else if bytes[i..].starts_with(b"\\/\\/") {
            4
        } else {
            0
        };
        if rel_sep > 0
            && (i == 0
                || matches!(
                    bytes[i - 1],
                    b' ' | b'\t' | b'\n' | b'\r' | b'=' | b'"' | b'\'' | b'(' | b'<' | b'[' | b','
                ))
        {
            let auth_start = i + rel_sep;
            let mut auth_end = scan_authority_end(bytes, auth_start);
            while auth_end > auth_start && !scan.is_char_boundary(auth_end) {
                auth_end -= 1;
            }
            if auth_end > auth_start {
                let auth = &scan[auth_start..auth_end];
                record_authority(
                    source_scheme,
                    auth,
                    true,
                    source_origin,
                    &mut cross_origins,
                    &mut partial,
                );
                // http 페이지의 스킴 상대 링크가 https 결제로 승격돼도 잡히게 https 도 함께 기록한다.
                if source_scheme == "http" {
                    record_authority(
                        "https",
                        auth,
                        true,
                        source_origin,
                        &mut cross_origins,
                        &mut partial,
                    );
                }
                i = auth_end;
                continue;
            }
        }
        i += 1;
    }

    // 2) 솔라나 base58 주소 추출 — 영숫자 연속 구간 전체가 32~44자일 때만 검사.
    let mut j = 0;
    while j < bytes.len() {
        if bytes[j].is_ascii_alphanumeric() {
            let start = j;
            while j < bytes.len() && bytes[j].is_ascii_alphanumeric() {
                j += 1;
            }
            let len = j - start;
            if (32..=44).contains(&len) {
                let tok = &scan[start..j];
                if crate::solana::parse_pubkey(tok).is_some() {
                    push_unique(&mut addresses, tok.to_string(), &mut partial);
                }
            }
        } else {
            j += 1;
        }
    }

    ExtractedRefs {
        cross_origins,
        addresses,
        partial,
    }
}
