// Codex config.toml 파싱 — [mcp_servers.budu] 의 command 및 BUDU_AGENT 키 확인.

use super::*;

pub(super) const CODEX_TOML_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// TOML 한 줄에서 따옴표 바깥의 `#` 주석을 떼어낸다.
fn strip_toml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => return &line[..idx],
                _ => {}
            }
        }
    }
    line
}

fn parse_toml_string(v: &str) -> Option<String> {
    let v = v.trim();
    if let Some(body) = v.strip_prefix('\'') {
        let end = body.find('\'')?;
        return body[end + 1..].trim().is_empty().then(|| body[..end].to_string());
    }
    let body = v.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return chars.as_str().trim().is_empty().then_some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                _ => return None,
            },
            c => out.push(c),
        }
    }
    None
}

fn kv_is_codex_agent(pair: &str) -> bool {
    let Some((k, v)) = pair.split_once('=') else {
        return false;
    };
    let k = k.trim().trim_matches('"').trim_matches('\'');
    k == crate::agent_shared::AGENT_ENV && parse_toml_string(v).as_deref() == Some("codex")
}

/// config.toml 의 budu 등록에 `BUDU_AGENT = "codex"` 가 있나 — `[mcp_servers.budu.env]` 표나 budu 표 안의 인라인 `env = {…}`.
/// TOML 파서를 들이지 않는 최선 노력 감지다(주석 제외 · 실제 대입식만 판정).
pub(crate) fn codex_toml_budu_keyed(toml: &str) -> bool {
    #[derive(Clone, Copy, PartialEq)]
    enum Sec {
        Other,
        Budu,
        BuduEnv,
    }
    let mut sec = Sec::Other;
    for line in toml.lines() {
        let l = strip_toml_comment(line).trim();
        if l.is_empty() {
            continue;
        }
        if l.starts_with('[') {
            sec = match l {
                "[mcp_servers.budu]" | "[mcp_servers.\"budu\"]" | "[mcp_servers.'budu']" => Sec::Budu,
                "[mcp_servers.budu.env]" | "[mcp_servers.\"budu\".env]" | "[mcp_servers.'budu'.env]" => Sec::BuduEnv,
                _ => Sec::Other,
            };
            continue;
        }
        match sec {
            Sec::BuduEnv => {
                if kv_is_codex_agent(l) {
                    return true;
                }
            }
            Sec::Budu => {
                if let Some((k, v)) = l.split_once('=') {
                    if k.trim() == "env" {
                        let v = v.trim();
                        if let Some(inner) = v.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                            if inner.split(',').any(kv_is_codex_agent) {
                                return true;
                            }
                        }
                    }
                }
            }
            Sec::Other => {}
        }
    }
    false
}

pub(super) fn codex_toml_has_budu_section(toml: &str) -> bool {
    toml.lines()
        .map(|line| strip_toml_comment(line).trim())
        .any(|l| matches!(l, "[mcp_servers.budu]" | "[mcp_servers.\"budu\"]" | "[mcp_servers.'budu']"))
}

/// config.toml 에서 `[mcp_servers.budu]` 의 command — 순수 심장부(테스트 대상).
/// TOML 파서를 들이지 않는다: 우리가 보는 건 표 머리 하나와 그 아래 `command = "…"` 한 줄뿐이다.
/// 못 알아보는 모양(인라인 표·여러 줄 문자열)이면 None — «등록 안 됨» 으로 보이고, 다시 등록하면 CLI 가 바로잡는다.
pub(crate) fn codex_toml_budu_command(toml: &str) -> Option<String> {
    let mut inside = false;
    for line in toml.lines() {
        let l = strip_toml_comment(line).trim();
        if l.is_empty() {
            continue;
        }
        if l.starts_with('[') {
            inside = matches!(l, "[mcp_servers.budu]" | "[mcp_servers.\"budu\"]" | "[mcp_servers.'budu']");
            continue;
        }
        if !inside {
            continue;
        }
        let Some(rest) = l.strip_prefix("command") else { continue };
        let rest = rest.trim_start();
        let Some(v) = rest.strip_prefix('=') else { continue };
        return parse_toml_string(v);
    }
    None
}

/// 따옴표 바깥의 쉼표로만 인라인 TOML 테이블 항목을 나눈다(`NO_PROXY = "a,b"` 보존).
fn split_toml_inline_pairs(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in inner.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                ',' => {
                    parts.push(&inner[start..idx]);
                    start = idx + 1;
                }
                _ => {}
            }
        }
    }
    parts.push(&inner[start..]);
    parts
}

fn parse_kv_pair(pair: &str) -> Option<(String, String)> {
    let (k, v) = pair.split_once('=')?;
    let k = k.trim().trim_matches('"').trim_matches('\'');
    if k.is_empty() || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let val = parse_toml_string(v)?;
    Some((k.to_string(), val))
}

/// `[mcp_servers.budu.env]`(또는 인라인 `env = {...}`)에 있던 `BUDU_AGENT` 외의 사용자 환경변수(예: `BUDU_CHAIN_ID`)를 추출한다.
pub(super) fn codex_toml_budu_extra_env(toml: &str) -> Vec<(String, String)> {
    #[derive(Clone, Copy, PartialEq)]
    enum Sec {
        Other,
        Budu,
        BuduEnv,
    }
    let mut sec = Sec::Other;
    let mut out = Vec::new();
    let mut push = |k: String, v: String| {
        if k == crate::agent_shared::AGENT_ENV {
            return;
        }
        if let Some(slot) = out.iter_mut().find(|(ek, _): &&mut (String, String)| ek == &k) {
            slot.1 = v;
        } else {
            out.push((k, v));
        }
    };
    for line in toml.lines() {
        let l = strip_toml_comment(line).trim();
        if l.is_empty() {
            continue;
        }
        if l.starts_with('[') {
            sec = match l {
                "[mcp_servers.budu]" | "[mcp_servers.\"budu\"]" | "[mcp_servers.'budu']" => Sec::Budu,
                "[mcp_servers.budu.env]" | "[mcp_servers.\"budu\".env]" | "[mcp_servers.'budu'.env]" => Sec::BuduEnv,
                _ => Sec::Other,
            };
            continue;
        }
        match sec {
            Sec::BuduEnv => {
                if let Some((k, v)) = parse_kv_pair(l) {
                    push(k, v);
                }
            }
            Sec::Budu => {
                if let Some((k, v)) = l.split_once('=') {
                    let kt = k.trim();
                    if kt == "env" {
                        let v = v.trim();
                        if let Some(inner) = v.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                            for part in split_toml_inline_pairs(inner) {
                                if let Some((ek, ev)) = parse_kv_pair(part) {
                                    push(ek, ev);
                                }
                            }
                        }
                    } else if let Some(rest) = kt.strip_prefix("env.") {
                        if let Some((ek, ev)) = parse_kv_pair(&format!("{rest}={v}")) {
                            push(ek, ev);
                        }
                    }
                }
            }
            Sec::Other => {}
        }
    }
    out
}

pub(in crate::connect) fn registered_codex_command() -> Option<String> {
    let text = crate::store::read_to_string_limited(&codex_home()?.join("config.toml"), CODEX_TOML_MAX_BYTES).ok()?;
    codex_toml_budu_command(&text)
}
