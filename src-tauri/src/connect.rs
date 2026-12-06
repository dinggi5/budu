// AI 연결 — Claude Code·Codex·Antigravity 연결을 앱 밖(릴리스 페이지·터미널)이
// 아니라 앱 안에서 끝낸다. 각 CLI·설정 파일을 찾아 사용자 범위 MCP 등록을 대행한다.
//
// 여기의 "감지"는 전부 이 맥의 파일 상태를 읽는 것뿐이다(네트워크 0). 파일이 있다고
// 연결이 살아 있다는 뜻은 아니므로, 연결 여부의 최종 진실은 ipc::get_agent_status
// (메인 화면 배지)다 — 이 화면은 그 옆에서 "연결까지 남은 단계"를 보여주는 역할.

use crate::i18n::{tf, ts};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

mod antigravity;
mod claude_code;
mod codex;
mod common;
pub(crate) use antigravity::*;
pub(crate) use claude_code::*;
pub(crate) use codex::*;
use common::*;

/// AI 연결 화면이 그리는 상태 한 벌. 전부 로컬 파일 감지 결과다.
#[derive(Serialize)]
pub(crate) struct ConnectStatus {
    /// 찾아낸 claude CLI 절대경로. 없으면 None → 프론트가 수동 명령 복사로 안내.
    pub(crate) cli_path: Option<String>,
    /// ~/.claude.json 사용자 범위(mcpServers)에 budu 가 등록돼 있고, 그 command 가
    /// **이 빌드의 budu-mcp 경로와 일치**하는지. 이름만 있고 경로가 다르면 false 가
    /// 아니라 cli_registered_other 로 따로 알린다 — "등록됨"이라 속이지도,
    /// 멀쩡한 다른 등록을 없는 셈 치지도 않게.
    pub(crate) cli_registered: bool,
    /// budu 항목은 있는데 command 가 이 빌드 경로와 다른 경우(옛 설치·다른 사본).
    pub(crate) cli_registered_other: bool,
    /// 등록·안내에 쓸 budu-mcp 절대경로 — 수동 등록 명령 조립용. 임시 위치에서 실행
    /// 중이면 설치본(/Applications 등)으로 해석된 경로다.
    pub(crate) mcp_path: Option<String>,
    /// 실행 파일이 임시 위치(App Translocation·DMG 마운트)에서 돌고 있는지.
    /// 이때 설치본마저 없으면 mcp_path 가 None — 프론트가 "응용 프로그램 폴더로
    /// 옮겨 실행" 안내를 띄운다(임시 경로를 등록해 주는 것보다 낫다).
    pub(crate) temp_location: bool,
    /// 지금 실행 중인 이 앱의 버전.
    pub(crate) app_version: String,
    /// 임시 위치에서 실행 중이라 **설치본** 경로를 등록하게 되는데, 그 설치본이 지금
    /// 실행 중인 이 앱과 **다른 버전**일 때 그 버전 문자열.
    /// 등록될 budu-mcp 는 그 설치본 안의 것이라, 사용자가 보고 있는 화면(이 앱)과
    /// 실제로 AI에 붙을 바이너리가 갈린다 — 파일 IPC(~/.budu)가 어긋날 수 있다.
    /// 같거나·임시 실행이 아니거나·버전을 못 읽으면 None.
    pub(crate) installed_version_mismatch: Option<String>,
    /// 찾아낸 codex CLI 절대경로. 없으면 None → 명령 복사로 안내.
    pub(crate) codex_path: Option<String>,
    /// `~/.codex/config.toml` 의 `[mcp_servers.budu]` command 가 이 빌드의 budu-mcp 와 같다.
    pub(crate) codex_registered: bool,
    /// Claude Code 등록에 에이전트 이름(`BUDU_AGENT=claude-code`)이 들어 있다 — 없으면 키 없는 연결(다시 등록 필요).
    pub(crate) cli_keyed: bool,
    /// Codex 등록에 `BUDU_AGENT=codex` 가 들어 있다.
    pub(crate) codex_keyed: bool,
    /// budu 항목은 있는데 다른 경로(옛 설치 등)를 가리킨다.
    pub(crate) codex_registered_other: bool,
    /// Antigravity 가 이 맥에 있다 — 설정 폴더(`~/.gemini/config`)가 있으면 있는 것으로 본다.
    pub(crate) ag_installed: bool,
    /// `~/.gemini/config/mcp_config.json` 의 budu command 가 이 빌드의 budu-mcp 와 같다.
    pub(crate) ag_registered: bool,
    pub(crate) ag_registered_other: bool,
    /// 그 등록 env 에 `BUDU_AGENT=antigravity` 가 있다.
    pub(crate) ag_keyed: bool,
}

/// 등록 대행 실패를 프론트에 넘기는 모양.
///
/// 문자열 하나로 넘기던 걸 쪼갠 이유: 실패 화면이 안내하는 수동 명령은
/// `claude mcp remove …; claude mcp add …` 시퀀스다(bare add 는 "already exists" 로
/// 거부되므로). 그런데 대행이 실패한 환경에서는 손으로 쳐도 add 가 또 실패하기 쉽고,
/// 그러면 remove 만 성공해서 **우리가 방금 원복해 둔 옛 등록까지 날아간다.**
/// 되돌릴 명령을 같이 줘야 그 구멍이 막힌다.
#[derive(Serialize)]
pub(crate) struct ConnectError {
    /// 사람이 읽는 실패 사유 (+ 원복 결과 한 줄).
    pub(crate) message: String,
    /// 옛 budu 등록을 그대로 되살리는 `claude mcp add-json …` 명령.
    /// 지우기 전에 옛 항목이 있었을 때만 Some — 없었으면 잃을 게 없다.
    pub(crate) restore_command: Option<String>,
}

/// AI 연결 화면 상태 한 벌. 전부 로컬 파일 읽기라 폴링해도 싸다.
#[tauri::command]
pub(crate) fn get_connect_status() -> ConnectStatus {
    let (mcp, temp_location) = registerable_mcp_path();
    let app_version = env!("CARGO_PKG_VERSION").to_string();
    let installed_version_mismatch = classify_installed_mismatch(
        temp_location,
        mcp.as_deref(),
        &app_version,
        bundle_short_version,
    );
    let mcp_path = mcp.map(|p| p.to_string_lossy().into_owned());
    let registered_cmd = registered_cli_command();
    let matches = match (&registered_cmd, &mcp_path) {
        (Some(cmd), Some(ours)) => cmd == ours,
        _ => false,
    };
    let codex_cmd = registered_codex_command();
    let codex_matches = match (&codex_cmd, &mcp_path) {
        (Some(cmd), Some(ours)) => cmd == ours,
        _ => false,
    };
    let ag_entry = antigravity_entry();
    let ag_cmd = ag_entry.entry.as_ref().and_then(|e| e.get("command")).and_then(|c| c.as_str()).map(str::to_string);
    let ag_matches = match (&ag_cmd, &mcp_path) {
        (Some(cmd), Some(ours)) => cmd == ours,
        _ => false,
    };
    ConnectStatus {
        cli_path: find_claude_cli().map(|p| p.to_string_lossy().into_owned()),
        cli_registered: matches,
        cli_registered_other: registered_cmd.is_some() && !matches,
        mcp_path,
        temp_location,
        app_version,
        installed_version_mismatch,
        codex_path: find_codex_cli().map(|p| p.to_string_lossy().into_owned()),
        codex_registered: codex_matches,
        codex_registered_other: codex_cmd.is_some() && !codex_matches,
        cli_keyed: registered_cli_entry().is_some_and(|e| entry_has_agent(&e, "claude-code")),
        codex_keyed: codex_home()
            .and_then(|h| std::fs::read_to_string(h.join("config.toml")).ok())
            .is_some_and(|t| codex_toml_budu_keyed(&t)),
        ag_installed: ag_entry.installed,
        ag_registered: ag_matches,
        ag_registered_other: ag_cmd.is_some() && !ag_matches,
        ag_keyed: ag_entry.entry.as_ref().is_some_and(|e| entry_has_agent(e, "antigravity")),
    }
}

/// claude CLI 에 사용자 범위 MCP 등록을 대행한다:
///   claude mcp add-json --scope user budu '{"command":<이 번들의 budu-mcp>,"env":{"BUDU_AGENT":"claude-code"}}'
/// (env 의 이름으로 사이드카가 이 AI의 에이전트 키를 찾는다 — `agents::ensure_key` 가 등록 전에 만든다)
/// --scope user 인 이유: 기본(local)은 "지금 폴더"에만 살아서, GUI 앱이 대신 등록하면
/// 앱의 cwd 라는 아무 데도 아닌 곳에 등록된다. 지갑은 어느 폴더에서든 쓰는 도구다.
/// 프로세스를 기다리는 동안 화면이 얼지 않게 블로킹 스레드에서 돈다(Codex 와 같은 모양).
#[tauri::command]
pub(crate) async fn connect_claude_code() -> Result<(), ConnectError> {
    tauri::async_runtime::spawn_blocking(connect_claude_code_blocking)
        .await
        .unwrap_or_else(|e| Err(ConnectError { message: e.to_string(), restore_command: None }))
}

/// codex CLI 에 budu 등록을 대행한다. 실패하면 옛 등록(command 만)을 되살려 둔다.
/// 프로세스를 기다리는 동안 화면이 얼지 않게 블로킹 스레드에서 돈다.
#[tauri::command]
pub(crate) async fn connect_codex() -> Result<(), ConnectError> {
    tauri::async_runtime::spawn_blocking(connect_codex_blocking)
        .await
        .unwrap_or_else(|e| Err(ConnectError { message: e.to_string(), restore_command: None }))
}

/// Antigravity 에 budu 를 등록한다 — 설정 파일 하나를 고친다. 이미 떠 있는 Antigravity 는 다시 시작해야 읽는다.
#[tauri::command]
pub(crate) fn connect_antigravity() -> Result<(), ConnectError> {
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
    let path = dir.join("mcp_config.json");
    let old = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(bare(tf!("mcp_config.json 을 읽지 못했습니다: {e}", "Couldn't read mcp_config.json: {e}"))),
    };
    let next = antigravity_config_with_budu(&old, &mcp).map_err(bare)?;
    crate::agents::ensure_key("antigravity").map_err(bare)?;
    write_replace(&path, &next).map_err(|e| bare(tf!("mcp_config.json 을 쓰지 못했습니다: {e}", "Couldn't write mcp_config.json: {e}")))
}

/// 켤 때 한 번 — Claude Code 등록이 이 설치본을 가리키는지 보고, 어긋났으면 조용히 고친다.
///
/// 🔴 **동의 없이 새 등록을 만들지는 않는다.** budu 항목이 아예 없으면 아무것도 안 한다 — 처음 한 번은
/// 사람이 고른다(환영 투어의 「연결」·연결 화면의 버튼). 여기는 그 사람이 이미 한 선택을 앱을 옮기거나
/// 업데이트한 뒤에도 살아 있게 하는 자리다.
///
/// 정식 설치본에서만 돈다 — dev 빌드가 켜질 때마다 사용자의 진짜 등록을 `target/debug` 로 끌고 가면 안 된다.
/// claude CLI 를 부르는 데 1~2초 걸려서 스레드로 뺀다(창이 그동안 멈추지 않게).
pub(crate) fn spawn_heal() {
    std::thread::spawn(|| {
        if let Some(msg) = heal_cli_registration() {
            eprintln!("[budu] {msg}");
        }
    });
}

struct AgEntry {
    installed: bool,
    entry: Option<serde_json::Value>,
}

#[cfg(test)]
mod tests;
