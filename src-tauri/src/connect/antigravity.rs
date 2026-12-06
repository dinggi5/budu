// Antigravity — ~/.gemini/config/mcp_config.json 에 budu 항목 쓰기.

use super::*;

// ── Antigravity ───────────────────────────────────────────────────────────────────────
// CLI 를 부르지 않고 설정 파일에 직접 쓴다. Antigravity(Gemini 앱에 든 것 포함)는 MCP 서버를
// `~/.gemini/config/mcp_config.json` 의 `mcpServers` 에서 읽는다(앱 바이너리의 문자열로 확인 — 2026-12).
// 형식은 Claude 와 같은 `{ command, args, env }`. 다른 서버 항목·다른 최상위 키는 그대로 둔다.

pub(super) fn antigravity_config_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".gemini/config"))
}

pub(super) fn antigravity_entry() -> AgEntry {
    let Some(dir) = antigravity_config_dir() else { return AgEntry { installed: false, entry: None } };
    let installed = dir.is_dir();
    let entry = std::fs::read_to_string(dir.join("mcp_config.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("mcpServers")?.get("budu").cloned());
    AgEntry { installed, entry }
}

/// mcp_config.json 본문에 budu 등록을 넣은 새 본문 — 순수 함수(테스트 대상).
/// 빈 파일은 빈 설정으로 본다. 최상위나 `mcpServers` 가 객체가 아니면 **덮어쓰지 않고** 거절한다 — 남의 설정을 날리지 않게.
/// 옛 budu 항목의 env(사용자가 손으로 붙인 값)는 두고 `BUDU_AGENT` 만 넣는다.
pub(crate) fn antigravity_config_with_budu(old: &str, mcp: &std::path::Path) -> Result<String, String> {
    let mut root: serde_json::Value = if old.trim().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(old).map_err(|e| tf!("mcp_config.json 을 읽지 못했습니다: {e}", "Couldn't parse mcp_config.json: {e}"))?
    };
    let Some(obj) = root.as_object_mut() else {
        return Err(ts!("mcp_config.json 의 모양이 예상과 다릅니다(객체가 아님).", "mcp_config.json isn't a JSON object.").into());
    };
    let servers = obj.entry("mcpServers").or_insert_with(|| serde_json::json!({}));
    let Some(servers) = servers.as_object_mut() else {
        return Err(ts!("mcp_config.json 의 mcpServers 가 객체가 아닙니다.", "mcpServers in mcp_config.json isn't an object.").into());
    };
    // 옛 항목을 통째로 이어받고 command·args·BUDU_AGENT 만 덮는다 — 사용자가 붙인 disabled·timeout 같은 칸이 조용히 사라지지 않게.
    let mut entry = servers
        .get("budu")
        .and_then(|e| e.as_object())
        .cloned()
        .unwrap_or_default();
    let mut env = entry.get("env").and_then(|e| e.as_object()).cloned().unwrap_or_default();
    env.insert(crate::agent_shared::AGENT_ENV.into(), serde_json::Value::String("antigravity".into()));
    entry.insert("command".into(), serde_json::Value::String(mcp.to_string_lossy().into_owned()));
    entry.insert("args".into(), serde_json::json!([]));
    entry.insert("env".into(), serde_json::Value::Object(env));
    servers.insert("budu".into(), serde_json::Value::Object(entry));
    serde_json::to_string_pretty(&root).map_err(|e| e.to_string())
}

static AG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
const AG_CONFIG_MAX_BYTES: u64 = 1024 * 1024;

/// Antigravity 등록 대행의 몸통 — 설정 파일 하나를 고친다.
pub(super) fn connect_antigravity_blocking() -> Result<(), ConnectError> {
    let bare = |message: String| ConnectError { message, restore_command: None };
    let (mcp, _temp) = registerable_mcp_path();
    let Some(mcp) = mcp else {
        return Err(bare(
            ts!(
                "등록할 경로가 없습니다. Budu 를 응용 프로그램 폴더로 옮겨 실행한 뒤 다시 연결하십시오.",
                "There's no path to register. Move Budu to Applications, open it from there, and connect again."
            )
            .into(),
        ));
    };
    let Some(dir) = antigravity_config_dir().filter(|d| d.is_dir()) else {
        return Err(bare(ts!("이 맥에서 Antigravity 를 찾지 못했습니다.", "Couldn't find Antigravity on this Mac.").into()));
    };
    let _g = AG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let real = resolve_target_path(&dir.join("mcp_config.json"));
    let (old_bytes, old) = match crate::store::read_limited(&real, AG_CONFIG_MAX_BYTES) {
        Ok(b) => {
            let text = String::from_utf8(b.clone())
                .map_err(|e| bare(tf!("mcp_config.json 을 읽지 못했습니다: {e}", "Couldn't read mcp_config.json: {e}")))?;
            (Some(b), text)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, String::new()),
        Err(e) => return Err(bare(tf!("mcp_config.json 을 읽지 못했습니다: {e}", "Couldn't read mcp_config.json: {e}"))),
    };
    let next = antigravity_config_with_budu(&old, &mcp).map_err(bare)?;
    crate::agents::ensure_key("antigravity").map_err(bare)?;
    write_replace_checked(&real, old_bytes.as_deref(), &next)
        .map_err(|e| bare(tf!("mcp_config.json 을 쓰지 못했습니다: {e}", "Couldn't write mcp_config.json: {e}")))
}

pub(crate) struct Antigravity;

impl AiClient for Antigravity {
    fn id(&self) -> &'static str {
        "antigravity"
    }
    fn register_blocking(&self) -> Result<(), ConnectError> {
        connect_antigravity_blocking()
    }
}
