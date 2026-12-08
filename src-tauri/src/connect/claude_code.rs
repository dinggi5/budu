// Claude Code — claude CLI 찾기, .claude.json 등록 읽기, 등록 대행, 옛 등록 자가 복구.

use super::*;

mod config;
pub(crate) use config::claude_entry_json;
#[cfg(test)]
pub(super) use config::{claude_json_budu_command, claude_json_budu_entry};
pub(super) use config::{registered_cli_command, registered_cli_entry};
use config::{read_claude_entry_strict, redact_entry_secrets};

/// claude CLI 를 찾는다. GUI 앱의 PATH 는 셸과 달라(로그인 셸 rc 를 안 읽는다)
/// `which` 에 기댈 수 없으므로, 알려진 설치 위치를 먼저 보고 PATH → Claude 데스크톱 내장본 순으로 본다.
///
/// 한계: 내장본도 독립 CLI 처럼 `CLAUDE_CONFIG_DIR`(없으면 홈)의 `.claude.json` 에 쓰고, 상태 조회도 같은 규칙으로 읽는다.
/// 그런데 Finder 로 뜬 이 앱은 셸·데스크톱 설정에서 잡은 `CLAUDE_CONFIG_DIR` 를 못 본다 — 그 값을 바꾼 사람은
/// 화면엔 «연결됨» 인데 Claude 쪽은 다른 폴더를 읽어 budu 가 안 보일 수 있다(독립 CLI 에도 원래 있던 구멍).
pub(super) fn find_claude_cli() -> Option<PathBuf> {
    #[cfg(windows)]
    let candidates = {
        let home = dirs::home_dir();
        let appdata = env_dir("APPDATA");
        let local = env_dir("LOCALAPPDATA");
        let dirs = WinDirs {
            home: home.as_deref(),
            appdata: appdata.as_deref(),
            local_appdata: local.as_deref(),
        };
        windows_claude_candidates(&dirs, &split_abs_env_path())
    };
    #[cfg(not(windows))]
    let candidates = claude_candidates(dirs::home_dir().as_deref(), std::env::var_os("PATH"));
    candidates.into_iter().find(|p| is_trusted_executable(p))
}

/// 찾는 순서(Unix): 따로 깐 CLI(`~/.local/bin` · 구 로컬 · Homebrew · PATH)가 먼저, Claude 데스크톱 내장본은 맨 끝(이슈 #11).
/// 내장본은 최신 버전 폴더부터 — 데스크톱이 업데이트하면 옛 폴더를 지우기도 하니 파일이 있는 첫 후보를 쓴다.
#[cfg(unix)]
pub(super) fn claude_candidates(home: Option<&std::path::Path>, path: Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = home {
        candidates.push(home.join(".local/bin/claude")); // 공식 네이티브 설치
        candidates.push(home.join(".claude/local/claude")); // 구 로컬 설치
    }
    candidates.push(PathBuf::from("/opt/homebrew/bin/claude"));
    candidates.push(PathBuf::from("/usr/local/bin/claude"));
    if let Some(path) = path {
        candidates.extend(
            std::env::split_paths(&path)
                .filter(|d| d.is_absolute())
                .map(|d| d.join("claude")),
        );
    }
    if let Some(home) = home {
        for ver in dirs_by_version_desc(&home.join(CLAUDE_DESKTOP_CODE_DIR)) {
            // 지금 모양: <버전>/<해시>/claude.app/Contents/MacOS/claude
            if let Ok(rd) = std::fs::read_dir(&ver) {
                let mut hashes: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
                hashes.sort();
                candidates.extend(hashes.into_iter().map(|h| h.join("claude.app/Contents/MacOS/claude")));
            }
            // 옛 모양: <버전>/claude
            candidates.push(ver.join("claude"));
        }
    }
    candidates
}

/// 찾는 순서(Windows): `%USERPROFILE%\.local\bin` · 구 로컬 · `%APPDATA%\npm` · `%LOCALAPPDATA%` ·
/// Scoop · `PATH(.exe/.cmd)` → `%APPDATA%\Claude\claude-code` 내장본(최신 버전 먼저).
#[cfg(any(windows, test))]
pub(super) fn windows_claude_candidates(dirs: &WinDirs<'_>, path_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(home) = dirs.home {
        push_win_exes(&mut out, home.join(".local").join("bin"), "claude");
        push_win_exes(&mut out, home.join(".claude").join("local"), "claude");
    }
    if let Some(appdata) = dirs.appdata {
        push_win_exes(&mut out, appdata.join("npm"), "claude");
    }
    if let Some(local) = dirs.local_appdata {
        push_win_exes(&mut out, local.join("Programs").join("claude"), "claude");
        push_win_exes(&mut out, local.join("claude"), "claude");
        push_win_exes(&mut out, local.join("Microsoft").join("WinGet").join("Links"), "claude");
        push_win_exes(&mut out, local.join("Volta").join("bin"), "claude");
        push_win_exes(&mut out, local.join("pnpm"), "claude");
    }
    if let Some(home) = dirs.home {
        push_win_exes(&mut out, home.join("scoop").join("shims"), "claude");
    }
    for d in path_dirs {
        push_win_exes(&mut out, d.clone(), "claude");
    }
    let mut bundled_roots: Vec<PathBuf> = Vec::new();
    if let Some(appdata) = dirs.appdata {
        bundled_roots.push(appdata.join("Claude").join("claude-code"));
    }
    if let Some(local) = dirs.local_appdata {
        // MSIX 패키지(공식 패밀리 우선 + 대체 Claude_* 패키지 패밀리) 및 Claude Desktop 3.1623+ 데이터 폴더
        let packages = local.join("Packages");
        let default_pkg = packages.join("Claude_pzs8sxrjxfjjc");
        bundled_roots.push(
            default_pkg
                .join("LocalCache")
                .join("Roaming")
                .join("Claude")
                .join("claude-code"),
        );
        if let Ok(rd) = std::fs::read_dir(&packages) {
            let mut pkgs: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_dir()
                        && p != &default_pkg
                        && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                            // 공식 Anthropic 게시자 ID(`pzs8sxrjxfjjc`)로 서명된 대체 Claude MSIX 패밀리만 허용.
                            let lower = n.to_ascii_lowercase();
                            lower.starts_with("claude") && lower.ends_with("_pzs8sxrjxfjjc")
                        })
                })
                .collect();
            pkgs.sort();
            for pkg in pkgs {
                bundled_roots.push(
                    pkg.join("LocalCache")
                        .join("Roaming")
                        .join("Claude")
                        .join("claude-code"),
                );
            }
        }
        let claude_data = local.join("Claude-Data");
        bundled_roots.push(claude_data.join("claude-code"));
        if let Ok(rd) = std::fs::read_dir(&claude_data) {
            let mut entries: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            entries.sort();
            for entry in entries {
                bundled_roots.push(entry.join("claude-code"));
                bundled_roots.push(entry.join("Roaming").join("Claude").join("claude-code"));
            }
        }
    }
    for root in bundled_roots {
        for ver in dirs_by_version_desc(&root) {
            if let Ok(rd) = std::fs::read_dir(&ver) {
                let mut hashes: Vec<PathBuf> = rd
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.is_dir())
                    .collect();
                hashes.sort();
                out.extend(hashes.into_iter().map(|h| h.join("claude.exe")));
            }
            out.push(ver.join("claude.exe"));
        }
    }
    out
}

pub(super) fn connect_claude_code_blocking() -> Result<(), ConnectError> {
    // 아직 아무것도 안 지운 실패들 — 되돌릴 게 없으니 restore_command 도 없다.
    let bare = |message: String| ConnectError {
        message,
        restore_command: None,
    };
    let Some(cli) = find_claude_cli() else {
        return Err(bare(missing_cli_message("claude")));
    };
    let (mcp, temp) = registerable_mcp_path();
    let Some(mcp) = mcp else {
        return Err(bare(missing_mcp_message(temp)));
    };
    // 자가 복구가 돌고 있으면 기다리지 않고 바로 알린다(CLI 가 걸리면 최대 90초 쥔다).
    let _one = match REREGISTER.try_lock() {
        Ok(g) => g,
        // 앞선 등록이 패닉했어도 등록 파일 자체는 CLI 가 쓴다 — 잠금만 되찾는다.
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            return Err(bare(
                ts!(
                    "다른 등록 작업이 진행 중입니다. 잠시 뒤 다시 눌러 주십시오.",
                    "Another registration is in progress. Try again in a moment."
                )
                .into(),
            ))
        }
    };
    // 이 AI의 에이전트 키를 준비하고(이미 있으면 그대로) 등록에 이름을 넣는다 — 사이드카가 그 이름의 키로 요청에 서명한다.
    crate::agents::ensure_key("claude-code").map_err(bare)?;
    let json = claude_entry_json(&mcp, registered_cli_entry().as_ref());
    reregister(&cli, AddWith::Json(json))
}

/// claude 등록 고치기는 한 번에 하나 — 시작 때 자가 복구(spawn_heal)와 사람이 누른 연결이 겹치면
/// remove→add 가 엇갈려 «already exists» 로 실패한다. 자가 복구는 이걸 쥔 **뒤에** 등록을 읽고 판단한다.
static REREGISTER: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 새 budu 등록을 무엇으로 만드는가.
pub(super) enum AddWith {
    /// `claude mcp add-json --scope user budu <json>` — 자가 복구. 옛 항목의 args·env 를
    /// 그대로 두고 command 만 바꾼 JSON 이다(사용자가 손으로 붙인 env 를 복구가 지우지 않게).
    Json(String),
}

/// 옛 budu 등록을 지우고 새로 만든다. 실패하면 옛 항목을 되살린다.
///
/// 멱등 재등록: 같은 이름이 이미 있으면 add 가 "already exists" 로 거부하는데,
/// 그걸 성공으로 치면 옛 경로를 가리키는 등록이 영영 안 고쳐진다.
/// 지우기 전에 옛 항목을 통째로 떠 둔다 — remove 만 성공하고 add 가 실패하면 멀쩡하던
/// 등록마저 사라지므로, 그때 add-json 으로 원복한다.
/// remove 는 스냅숏 유무와 무관하게 **무조건** 돌린다: 우리가
/// .claude.json 을 못 읽는 환경에서도 CLI 는 항목을 볼 수 있고, 그때 remove 를
/// 건너뛰면 add 가 "already exists" 로 죽는다. 없어서 실패하는 remove 는 정상.
/// 부르는 쪽이 `REREGISTER` 를 쥐고 부른다(판단부터 등록까지 한 덩이).
pub(super) fn reregister(cli: &std::path::Path, add: AddWith) -> Result<(), ConnectError> {
    let old_entry = read_claude_entry_strict().map_err(|message| ConnectError {
        message,
        restore_command: None,
    })?;
    let mut rm = build_cli_command(cli, false);
    rm.args(["mcp", "remove", "--scope", "user", "budu"]);
    let _ = output_within(rm, 30);
    let mut cmd = build_cli_command(cli, false);
    match &add {
        AddWith::Json(json) => cmd
            .args(["mcp", "add-json", "--scope", "user", "budu"])
            .arg(json),
    };
    let failure = match output_within(cmd, 30) {
        Ok(out) if out.status.success() => return Ok(()),
        Ok(out) => tf!(
            "등록 실패: {}",
            "Registration failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        Err(e) => tf!("claude 실행 실패: {e}", "Couldn't run claude: {e}"),
    };
    let (restore_note, restore_command) = match old_entry {
        Some(old) => {
            let old_json = old.to_string();
            let mut back = build_cli_command(cli, false);
            back.args(["mcp", "add-json", "--scope", "user", "budu"]).arg(&old_json);
            let restored = output_within(back, 30).is_ok_and(|o| o.status.success());
            let (safe_old, redacted) = redact_entry_secrets(&old);
            let backup_saved = if redacted {
                crate::store::budu_dir()
                    .and_then(|dir| crate::store::write_atomic(&dir.join("claude_mcp_backup.json"), old_json.as_bytes()))
                    .is_ok()
            } else {
                false
            };
            let note = if restored {
                ts!(
                    " 기존 등록은 그대로 되돌려 놨습니다.",
                    " Your previous entry was put back."
                )
            } else if redacted && backup_saved {
                ts!(
                    " 기존 budu 등록을 복원하지 못했습니다 — 인증 정보는 보안을 위해 가렸고 원본은 ~/.budu/claude_mcp_backup.json 에 저장했습니다.",
                    " Couldn't restore your previous budu entry — credentials are redacted below and the original was saved to ~/.budu/claude_mcp_backup.json."
                )
            } else if redacted {
                ts!(
                    " 기존 budu 등록을 복원하지 못했습니다 — 인증 정보는 보안을 위해 가렸습니다(원본 백업 저장 실패).",
                    " Couldn't restore your previous budu entry — credentials are redacted below (couldn't save the backup file)."
                )
            } else {
                ts!(" 기존 budu 등록을 복원하지 못했습니다 — 아래 명령으로 직접 등록하십시오.", " Couldn't restore your previous budu entry — register it yourself with the command below.")
            };
            // 원복이 성공했든 실패했든 이 명령을 준다(단 비밀 환경변수는 가린다).
            (note, format_claude_restore_command(cli, &safe_old.to_string()))
        }
        None => ("", None),
    };
    Err(ConnectError {
        message: format!("{failure}{restore_note}"),
        restore_command,
    })
}


/// 옛 Claude Code 등록을 이 설치본으로 고쳐도 되는가 — 자가 복구의 순수 심장부(테스트 대상).
///
/// 고치는 건 **틀림없이 우리 것이었고, 그대로 두면 Claude 가 Budu 를 못 띄우거나 옛 사본을 띄우는** 등록뿐이다:
///   · 파일이 없다(앱을 옮김·지움 — 죽은 등록).
///   · 임시 위치다(디스크 이미지·Translocation — 마운트가 풀리면 죽는다).
///   · 다른 Budu.app 사본 안의 budu-mcp 다(옛 설치·복사본 — 지금 쓰는 건 이 앱이다).
/// 살아 있는 번들 밖 경로(개발자의 `target/debug` 등)는 사람이 일부러 고른 것이라 안 건드린다. 파일 이름이
/// budu-mcp 가 아니면(래퍼 스크립트 등) 우리 것인지조차 모른다 — 안 건드린다.
pub(super) fn should_heal(
    old: &str,
    ours: &std::path::Path,
    exists: impl Fn(&std::path::Path) -> bool,
    is_temp: impl Fn(&std::path::Path) -> bool,
) -> bool {
    let old_path = std::path::Path::new(old);
    if same_exe_path(old, &ours.to_string_lossy()) || !is_mcp_bin_name(old_path) {
        return false;
    }
    !exists(old_path) || is_temp(old_path) || is_app_bundle_exe(old_path)
}


pub(super) fn heal_cli_registration() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    if !is_app_bundle_exe(&exe) || path_is_temp_location(&exe) {
        return None;
    }
    let ours = exe.parent()?.join(MCP_BIN_NAME);
    if !ours.is_file() {
        return None;
    }
    let _one = REREGISTER.lock().unwrap_or_else(|e| e.into_inner());
    let entry = registered_cli_entry()?;
    let old = entry.get("command")?.as_str()?.to_string();
    if !should_heal(&old, &ours, |p| p.exists(), path_is_temp_location) {
        return None;
    }
    let cli = find_claude_cli()?;
    let mut next = entry.clone();
    next["command"] = serde_json::Value::String(ours.to_string_lossy().into_owned());
    Some(match reregister(&cli, AddWith::Json(next.to_string())) {
        Ok(()) => format!("Claude Code 등록을 이 앱으로 고쳤습니다: {old} → {}", ours.display()),
        Err(e) => format!("Claude Code 등록 고치기 실패(옛 등록 유지 시도): {}", e.message),
    })
}

pub(crate) struct ClaudeCode;

impl AiClient for ClaudeCode {
    fn id(&self) -> &'static str {
        "claude-code"
    }
    fn register_blocking(&self) -> Result<(), ConnectError> {
        connect_claude_code_blocking()
    }
}
