// 살아 있음 표시 — MCP 하트비트 쓰기, 앱 하트비트 읽기, 꺼진 앱 깨우기.

use super::*;

/// MCP(=AI 클라이언트) 생존 표시를 쓴다. GUI가 이걸 보고 "AI 연결됨" 배지를 띄운다.
/// pid 를 함께 적어 다른 사이드카가 살아 있을 때 종료 정리로 남의 하트비트를 지우지 않게 한다.
pub fn write_mcp_heartbeat(client: &str) -> Result<(), String> {
    let body = serde_json::json!({ "ts": now_secs(), "client": client, "pid": std::process::id() });
    write_atomic(&mcp_alive_path()?, body.to_string().as_bytes())
}

/// MCP 종료 시 **내 프로세스가 마지막으로 쓴 하트비트일 때만** 지운다 — 다른 살아 있는 사이드카의 표시를 지우지 않는다.
pub fn clear_mcp_heartbeat() {
    let Ok(p) = mcp_alive_path() else { return };
    clear_mcp_heartbeat_at(&p, std::process::id());
}

fn clear_mcp_heartbeat_at(path: &Path, my_pid: u32) {
    let taken = unique_tmp(path);
    if fs::rename(path, &taken).is_err() {
        return;
    }
    let mine = fs::read_to_string(&taken)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("pid").and_then(|p| p.as_u64()))
        .is_none_or(|pid| pid == u64::from(my_pid));
    if !mine {
        let _ = fs::hard_link(&taken, path);
    }
    let _ = fs::remove_file(&taken);
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 하트비트가 신선한지(순수 함수 — 테스트용). 미래로 크게 치우친 시각(30초 초과)도 거부한다.
pub(super) fn is_fresh(now: u64, beat: u64) -> bool {
    beat <= now.saturating_add(30) && now.saturating_sub(beat) <= ALIVE_SECS
}

/// GUI 앱이 최근에 살아있었는지. 결제 요청을 띄울 사람이 있는지 확인용.
/// 「살아 있다」 = 프로세스가 있다가 아니라 **여기서 사람이 승인까지 할 수 있다** → 화면이
/// 죽은 상태(`ui_ok:false`)는 살아 있는 걸로 치지 않는다.
pub fn app_alive() -> bool {
    read_heartbeat().is_some_and(|h| h.ui_ok)
}

/// 신선한 하트비트(없거나 낡았으면 None). 이유를 갈라 안내하려고 `ui_ok` 까지 돌려준다.
fn read_heartbeat() -> Option<Heartbeat> {
    let h: Heartbeat = heartbeat_path()
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())?;
    is_fresh(now_secs(), h.ts).then_some(h)
}

/// **지금 켜져 있는 앱이 이 결제 방식을 아는가**. 모르면 요청을 아예 쓰지 않는다 —
/// 옛 앱에 `x402-direct` 를 보내면 그쪽은 그걸 평범한 송금으로 처리한다(서버가 알아볼 수 없는
/// 전송이 나가고 돈만 없어진다). 하트비트가 없으면(앱 꺼짐) false — 그 경우는 호출자가 이미
/// `app_alive()` 로 갈라 안내한다.
pub fn app_supports(kind: &str) -> bool {
    read_heartbeat().is_some_and(|h| h.kinds.iter().any(|k| k == kind))
}

/// 앱은 떠 있는데 **화면(WebView)이 죽어** 승인 창을 못 띄우는 상태인가.
/// 「앱을 켜세요」와 「앱을 다시 시작하세요」는 사용자가 할 일이 다르므로 갈라서 안내한다.
pub fn ui_stalled() -> bool {
    read_heartbeat().is_some_and(|h| !h.ui_ok)
}

/// 이 실행 파일이 든 앱 번들 — `…/Budu.app/Contents/MacOS/budu-mcp` 면 `…/Budu.app`.
/// 번들 밖(dev 의 `target/debug`, 손으로 옮긴 바이너리)이면 None — 깨울 앱을 모른다.
#[cfg(any(target_os = "macos", test))]
pub(super) fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    let is_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension().is_some_and(|e| e == "app");
    is_bundle.then(|| app.to_path_buf())
}

/// Windows 설치본에서 `budu-mcp.exe` 와 같은 폴더에 놓인 `budu.exe` 를 찾는다.
/// dev 빌드(`packages/budu-mcp/target/debug`)에는 옆에 앱 실행 파일이 없으므로 None.
#[cfg(any(target_os = "windows", test))]
pub(super) fn windows_app_exe(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let self_name = exe.file_name()?.to_string_lossy().to_ascii_lowercase();
    for name in ["budu.exe", "Budu.exe"] {
        if self_name == name.to_ascii_lowercase() {
            continue;
        }
        let cand = dir.join(name);
        if fs::symlink_metadata(&cand).is_ok_and(|m| m.file_type().is_file()) {
            return Some(cand);
        }
    }
    None
}

/// 꺼진 GUI 앱을 OS 에 맞게 백그라운드로 깨운다. 성공 시 실행한 경로를 돌려준다.
#[cfg(target_os = "macos")]
fn spawn_app_background() -> Option<PathBuf> {
    let app = std::env::current_exe().ok().as_deref().and_then(bundle_of)?;
    // /usr/bin/open 절대경로 — PATH 의 가짜 open 을 타지 않게(mcpb 런처와 같은 원칙). stdout 은 MCP 의
    // stdio 채널이라 자식에게 물려주면 JSON-RPC 가 깨진다 → 셋 다 닫는다.
    let spawned = std::process::Command::new("/usr/bin/open")
        .arg("-g")
        .arg(&app)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    spawned.then_some(app)
}

#[cfg(target_os = "windows")]
fn spawn_app_background() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

    let exe = std::env::current_exe().ok()?;
    let app = windows_app_exe(&exe)?;
    let app_dir = app.parent()?;
    // MCP stdio 채널이 자식 프로세스에 물려지지 않게 셋 다 닫고, AI 클라이언트의 작업 폴더를 잠그지 않도록
    // 앱 설치 폴더를 current_dir 로 지정한다. 또한 AI 클라이언트(Codex 등)의 Job Object 종료 시 GUI 가
    // 같이 죽지 않도록 CREATE_BREAKAWAY_FROM_JOB 을 먼저 시도하고, 허용되지 않는 Job 이면 기본 플래그로 폴백한다.
    let spawn_with = |flags: u32| {
        std::process::Command::new(&app)
            .arg("--autostart")
            .current_dir(app_dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(flags)
            .spawn()
    };
    let base = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    spawn_with(base | CREATE_BREAKAWAY_FROM_JOB)
        .or_else(|_| spawn_with(base))
        .ok()?;
    Some(app)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn spawn_app_background() -> Option<PathBuf> {
    None
}

/// 앱을 깨운 뒤 하트비트를 기다리는 상한. 앱은 뒤쪽(`-g` / `--autostart`)으로 뜨고 러스트 감시 스레드가
/// 하트비트를 찍는다(WebView 를 기다리지 않는다) — 콜드 스타트가 몇 초면 끝나니 넉넉히 잡은 값이다.
const WAKE_WAIT: Duration = Duration::from_secs(20);

/// 🔴 **승인할 앱이 꺼져 있으면 깨운다**.
///
/// MCP 엔 상주 연결이 없다 — AI 클라이언트가 켤 때 우리를 띄운다. 그런데 결제는 앱(승인 창)이 있어야 한다.
/// 앱이 꺼져 있으면 macOS 는 우리가 든 번들을 `open -g` 로, Windows 는 옆의 `budu.exe` 를 백그라운드로 띄우고
/// 하트비트를 기다린다.
///
/// 깨우지 않는 경우 — 깨워 봐야 승인할 수 없거나, 깨울 대상을 모른다:
///   · 이미 살아 있다 → 할 일 없음.
///   · 화면이 죽었다(`ui_stalled`) → 이미 떠 있는 앱이다. 다시 띄워도 고쳐지지 않는다.
///   · 지갑이 아직 없다(none) → 앱은 하트비트를 일부러 안 찍는다 — 20초를 헛기다린다.
///   · 설치본 밖에서 돈다(dev) → 어느 앱을 띄울지 모른다. 엉뚱한 설치본을 깨우지 않는다.
///
/// 돌려주는 값 = 지금 승인할 앱이 있는가(`app_alive`). false 면 호출자가 `app_unavailable` 로 안내한다.
pub async fn ensure_app_alive() -> bool {
    if app_alive() {
        return true;
    }
    if ui_stalled() {
        return false;
    }
    if !crate::wallet::wallet_status().is_ok_and(|s| s.state == "encrypted") {
        return false;
    }
    let Some(app) = spawn_app_background() else {
        return false;
    };
    eprintln!("[budu] 지갑 앱이 꺼져 있어 깨웠어요: {}", app.display());
    let deadline = std::time::Instant::now() + WAKE_WAIT;
    while std::time::Instant::now() < deadline {
        if app_alive() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    app_alive()
}
