// .claude.json 읽기·파싱·비밀 마스킹·등록 JSON 조립.

use super::*;

/// ~/.claude.json 사용자 범위의 budu 항목 **전체** — 재등록이 실패했을 때 원복
/// (`claude mcp add-json`)에 쓴다. command 유무와 무관하게 항목이 있으면 준다
/// (command 없는 HTTP 서버 등록도 지웠으면 되돌려야 한다).
pub(in crate::connect) fn claude_json_budu_entry(json: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()?
        .get("mcpServers")?
        .get("budu")
        .cloned()
        .filter(|v| !v.is_null())
}

/// ~/.claude.json 사용자 범위에 등록된 budu 서버의 command — 순수 심장부(테스트 대상).
/// 프로젝트 범위(.mcp.json 등)는 안 본다: 우리가 대행하는 등록이 사용자 범위고,
/// 프로젝트 범위는 그 폴더에서만 살아서 "연결됨"이라 말하면 거짓말이 되는 경우가 많다.
///
/// 이름만 보고 "등록됨"이라 하지 않는 이유: 옛 설치·옮긴 앱을
/// 가리키는 budu 항목이 있으면 화면은 "등록됨"인데 Claude 는 서버를 못 띄운다.
/// command 까지 돌려줘서 호출부가 현재 경로와 대조하게 한다.
pub(in crate::connect) fn claude_json_budu_command(json: &str) -> Option<String> {
    claude_json_budu_entry(json)?
        .get("command")?
        .as_str()
        .map(|s| s.to_string())
}

/// claude CLI 가 실제로 읽는 .claude.json 경로 — CLAUDE_CONFIG_DIR 이 잡혀 있으면
/// 그 아래(우리만 ~/.claude.json 을 보면 감지·스냅숏이 헛것을 본다).
fn claude_json_path() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("CLAUDE_CONFIG_DIR") {
        if !dir.trim().is_empty() {
            return Some(PathBuf::from(dir).join(".claude.json"));
        }
    }
    dirs::home_dir().map(|h| h.join(".claude.json"))
}

const CLAUDE_JSON_MAX_BYTES: u64 = 4 * 1024 * 1024;

fn read_claude_json() -> Option<String> {
    crate::store::read_to_string_limited(&claude_json_path()?, CLAUDE_JSON_MAX_BYTES).ok()
}

/// `.claude.json` 에서 기존 `budu` 항목을 엄격히 읽는다 — 파일이 있는데 못 읽거나 JSON 이 깨졌으면 Err
/// (스냅숏 없이 `claude mcp remove` 를 돌려 기존 설정을 날리지 않게 한다).
pub(super) fn read_claude_entry_strict() -> Result<Option<serde_json::Value>, String> {
    let Some(path) = claude_json_path() else {
        return Ok(None);
    };
    let text = match crate::store::read_to_string_limited(&path, CLAUDE_JSON_MAX_BYTES) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(tf!(
                ".claude.json 을 읽지 못해 등록을 중단했습니다: {e}",
                "Couldn't read .claude.json, so registration was aborted: {e}"
            ))
        }
    };
    let root: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
        tf!(
            ".claude.json 형식이 손상되어 등록을 중단했습니다: {e}",
            ".claude.json is malformed, so registration was aborted: {e}"
        )
    })?;
    Ok(root
        .get("mcpServers")
        .and_then(|s| s.get("budu"))
        .cloned()
        .filter(|v| !v.is_null()))
}

/// UI·셸 이력에 노출되는 복구 명령에서 비밀(`BUDU_AGENT` 외 env · HTTP `headers` · 토큰이 섞인 URL)을 가린다.
/// 하나라도 가렸으면 true.
pub(super) fn redact_entry_secrets(entry: &serde_json::Value) -> (serde_json::Value, bool) {
    let mut copy = entry.clone();
    let mut redacted = false;
    if let Some(env) = copy.get_mut("env").and_then(|e| e.as_object_mut()) {
        for (k, v) in env.iter_mut() {
            if k != crate::agent_shared::AGENT_ENV {
                *v = serde_json::Value::String("<REDACTED>".into());
                redacted = true;
            }
        }
    }
    if let Some(headers) = copy.get_mut("headers").and_then(|h| h.as_object_mut()) {
        for (_, v) in headers.iter_mut() {
            *v = serde_json::Value::String("<REDACTED>".into());
            redacted = true;
        }
    }
    for key in ["url", "serverUrl"] {
        if let Some(s) = copy.get(key).and_then(|v| v.as_str()) {
            if s.contains('@') || s.contains('?') {
                copy[key] = serde_json::Value::String("<REDACTED_URL>".into());
                redacted = true;
            }
        }
    }
    (copy, redacted)
}

pub(in crate::connect) fn registered_cli_command() -> Option<String> {
    read_claude_json().and_then(|s| claude_json_budu_command(&s))
}

pub(in crate::connect) fn registered_cli_entry() -> Option<serde_json::Value> {
    read_claude_json().and_then(|s| claude_json_budu_entry(&s))
}

/// Claude Code 등록 JSON — 옛 항목의 env(사용자가 손으로 붙인 값)는 두고 `BUDU_AGENT` 만 넣는다.
pub(crate) fn claude_entry_json(mcp: &std::path::Path, old: Option<&serde_json::Value>) -> String {
    let mut env = old
        .and_then(|e| e.get("env"))
        .and_then(|e| e.as_object())
        .cloned()
        .unwrap_or_default();
    env.insert(
        crate::agent_shared::AGENT_ENV.into(),
        serde_json::Value::String("claude-code".into()),
    );
    serde_json::json!({
        "type": "stdio",
        "command": mcp.to_string_lossy(),
        "args": [],
        "env": env,
    })
    .to_string()
}
