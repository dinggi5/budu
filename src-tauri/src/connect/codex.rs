// Codex — codex CLI·CODEX_HOME 찾기, config.toml 등록 읽기, 등록 대행.

use super::*;

mod config;
pub(crate) use config::{codex_toml_budu_command, codex_toml_budu_keyed};
pub(super) use config::registered_codex_command;
use config::{codex_toml_budu_extra_env, codex_toml_has_budu_section, CODEX_TOML_MAX_BYTES};

// ── Codex ──────────────────────────────────────────────────────────────────────────────
//
// Claude Code 와 같은 방식: codex CLI 를 찾아 `codex mcp remove budu` → `codex mcp add budu --env BUDU_AGENT=codex -- <budu-mcp>` 를 대신 돌린다.
// codex CLI 는 node 스크립트(`#!/usr/bin/env node`)라 GUI 앱의 PATH(node 없음)로는 못 뜬다 — CLI 가 든 폴더
// (nvm·Homebrew 는 node 가 같은 폴더에 있다)를 PATH 앞에 붙여 실행한다. ChatGPT 앱 내장본은 네이티브 바이너리라
// node 가 필요 없고, 같은 처리를 해도 무해하다.

/// 로그인 셸이 가진 CODEX_HOME — Finder·Dock 으로 띄운 앱은 `.zshrc` 의 export 를 못 본다.
/// 셸을 띄우는 건 느려서(수백 ms~) 앱 시작 때 딴 스레드에서 한 번만 읽고(`spawn_codex_home_probe`),
/// 몇 초마다 묻는 상태 조회는 읽혀 있으면 쓰고 아직이면 기다리지 않는다.
/// ChatGPT 앱 내장본만 있으면 **아예 읽지 않는다** — 그 Codex 는 Finder 로 뜬 ChatGPT 앱 안에서 돌아
/// 셸의 CODEX_HOME 을 못 보므로, 연결·상태 조회 둘 다 앱 환경 → `~/.codex` 로 맞춘다.
#[cfg(unix)]
static SHELL_CODEX_HOME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// 셸 출력에서 표지 사이 값을 꺼낸다 — 순수 심장부(테스트 대상). `-i` 셸은 rc 파일이 찍는 글자가 섞일 수 있다.
#[cfg(unix)]
pub(crate) fn parse_shell_codex_home(out: &str) -> Option<String> {
    let start = out.find(SHELL_MARK)? + SHELL_MARK.len();
    let end = start + out[start..].find(SHELL_MARK)?;
    let v = out[start..end].trim();
    (!v.is_empty()).then(|| v.to_string())
}

#[cfg(unix)]
const SHELL_MARK: &str = "__BUDU_CODEX_HOME__";

#[cfg(unix)]
fn probe_shell_codex_home() -> Option<String> {
    // 앱 자신의 환경에 있으면 그게 답이다(터미널에서 띄운 경우).
    if std::env::var("CODEX_HOME").is_ok_and(|v| !v.trim().is_empty()) {
        return None;
    }
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|s| is_trusted_executable(std::path::Path::new(s)))
        .unwrap_or_else(|| "/bin/zsh".into());
    let mut cmd = Command::new(shell);
    cmd.args(["-ilc", &format!("printf '{SHELL_MARK}%s{SHELL_MARK}' \"${{CODEX_HOME-}}\"")]);
    let out = output_within(cmd, 5).ok()?;
    parse_shell_codex_home(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(unix)]
fn shell_codex_home_blocking() -> Option<String> {
    SHELL_CODEX_HOME.get_or_init(probe_shell_codex_home).clone()
}

/// 앱 시작 때 부른다 — Unix 에서는 로그인 셸의 CODEX_HOME 을 미리 읽어 둔다.
/// Windows 는 GUI 앱이 사용자 환경변수를 그대로 물려받으므로 별도 프로브가 필요 없다.
pub(crate) fn spawn_codex_home_probe() {
    #[cfg(unix)]
    std::thread::spawn(|| {
        // ChatGPT 앱 내장본만 있으면 미리 띄우지 않는다 — ChatGPT 만 깔린 사람 전원의 rc 를 돌리게 되므로.
        // 그 경우엔 연결할 때도 셸을 읽지 않는다 — 앱 환경 → ~/.codex 를 쓴다(`SHELL_CODEX_HOME`).
        if find_codex_cli().is_some_and(|p| !is_chatgpt_bundled(&p)) {
            let _ = shell_codex_home_blocking();
        }
    });
}

/// codex 가 실제로 읽는 설정 폴더 — CODEX_HOME(앱 환경 → Unix 로그인 셸) 이 잡혀 있으면 그쪽, 아니면 ~/.codex.
pub(super) fn codex_home() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("CODEX_HOME") {
        if !dir.trim().is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    #[cfg(unix)]
    if let Some(Some(dir)) = SHELL_CODEX_HOME.get() {
        return Some(PathBuf::from(dir));
    }
    dirs::home_dir().map(|h| h.join(".codex"))
}

/// codex CLI 를 찾는다 — 알려진 설치 위치 → PATH → (macOS) ChatGPT 앱 내장본.
pub(super) fn find_codex_cli() -> Option<PathBuf> {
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
        windows_codex_candidates(&dirs, &split_abs_env_path())
    };
    #[cfg(not(windows))]
    let candidates = codex_candidates(dirs::home_dir().as_deref(), std::env::var_os("PATH"));
    candidates.into_iter().find(|p| is_trusted_executable(p))
}

/// 찾는 순서(Unix): 사용자가 따로 깐 CLI(`~/.local/bin` · nvm · Homebrew · PATH)가 먼저, ChatGPT 앱 내장본은 맨 끝.
/// 따로 깐 쪽은 사용자가 고른 버전이라 앞세우고, 내장본은 그게 하나도 없을 때만 쓴다.
#[cfg(unix)]
pub(super) fn codex_candidates(home: Option<&std::path::Path>, path: Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = home {
        candidates.push(home.join(".local/bin/codex"));
        // nvm: 최신 버전 폴더를 먼저(숫자 정렬 — 글자 순이면 v9 가 v22 보다 앞선다).
        candidates.extend(dirs_by_version_desc(&home.join(".nvm/versions/node")).into_iter().map(|v| v.join("bin/codex")));
    }
    candidates.push(PathBuf::from("/opt/homebrew/bin/codex"));
    candidates.push(PathBuf::from("/usr/local/bin/codex"));
    if let Some(path) = path {
        candidates.extend(
            std::env::split_paths(&path)
                .filter(|d| d.is_absolute())
                .map(|d| d.join("codex")),
        );
    }
    candidates.push(PathBuf::from("/Applications").join(CHATGPT_BUNDLED_CODEX));
    if let Some(home) = home {
        candidates.push(home.join("Applications").join(CHATGPT_BUNDLED_CODEX));
    }
    candidates
}

/// 찾는 순서(Windows): `%USERPROFILE%\.local\bin` · `%APPDATA%\npm` · nvm-windows · `%LOCALAPPDATA%` ·
/// Scoop · `PATH(.exe/.cmd)`.
#[cfg(any(windows, test))]
pub(super) fn windows_codex_candidates(dirs: &WinDirs<'_>, path_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(home) = dirs.home {
        push_win_exes(&mut out, home.join(".local").join("bin"), "codex");
    }
    if let Some(appdata) = dirs.appdata {
        push_win_exes(&mut out, appdata.join("npm"), "codex");
        for ver in dirs_by_version_desc(&appdata.join("nvm")) {
            push_win_exes(&mut out, ver, "codex");
        }
    }
    if let Some(local) = dirs.local_appdata {
        for ver in dirs_by_version_desc(&local.join("nvm")) {
            push_win_exes(&mut out, ver, "codex");
        }
        push_win_exes(&mut out, local.join("Programs").join("OpenAI").join("Codex").join("bin"), "codex");
        push_win_exes(&mut out, local.join("Programs").join("codex"), "codex");
        push_win_exes(&mut out, local.join("codex"), "codex");
        push_win_exes(&mut out, local.join("Microsoft").join("WinGet").join("Links"), "codex");
        push_win_exes(&mut out, local.join("Volta").join("bin"), "codex");
        push_win_exes(&mut out, local.join("pnpm"), "codex");
    }
    if let Some(home) = dirs.home {
        push_win_exes(&mut out, home.join("scoop").join("shims"), "codex");
    }
    for d in path_dirs {
        push_win_exes(&mut out, d.clone(), "codex");
    }
    out
}

fn codex_command(cli: &std::path::Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = build_cli_command(cli, true);
    // codex 가 앱이 읽는 것과 같은 설정 폴더에 쓰게 — Unix 로그인 셸에서만 잡힌 CODEX_HOME 을 넘긴다(내장본은 제외).
    #[cfg(unix)]
    if let Some(dir) = SHELL_CODEX_HOME.get().cloned().flatten().filter(|_| !is_chatgpt_bundled(cli)) {
        cmd.env("CODEX_HOME", dir);
    }
    cmd
}

static CODEX_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(super) fn connect_codex_blocking() -> Result<(), ConnectError> {
    let bare = |message: String| ConnectError { message, restore_command: None };
    let Some(cli) = find_codex_cli() else {
        return Err(bare(missing_cli_message("codex")));
    };
    // 등록 전에 설정 폴더를 확정한다 — 시작 때 읽기가 아직이면 여기서 기다린다(블로킹 스레드라 괜찮다).
    // 내장본이면 읽지 않는다 — 상태 조회(`codex_home`)와 같은 폴더(앱 환경 → ~/.codex)에 쓰게.
    #[cfg(unix)]
    if !is_chatgpt_bundled(&cli) {
        let _ = shell_codex_home_blocking();
    }
    let (mcp, temp) = registerable_mcp_path();
    let Some(mcp) = mcp else {
        return Err(bare(missing_mcp_message(temp)));
    };
    let _one = match CODEX_LOCK.try_lock() {
        Ok(g) => g,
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
    let (old, old_keyed, extra_env) = if let Some(cfg) = codex_home().map(|h| h.join("config.toml")) {
        match crate::store::read_to_string_limited(&cfg, CODEX_TOML_MAX_BYTES) {
            Ok(text) => {
                let cmd = codex_toml_budu_command(&text);
                if codex_toml_has_budu_section(&text) && cmd.is_none() {
                    return Err(bare(
                        ts!(
                            "기존 Codex budu 설정 형식을 해석하지 못해 안전을 위해 등록을 중단했습니다. config.toml 의 [mcp_servers.budu] 를 확인해 주십시오.",
                            "Couldn't parse the existing Codex budu entry, so registration was aborted to avoid data loss. Check [mcp_servers.budu] in config.toml."
                        )
                        .into(),
                    ));
                }
                (cmd, codex_toml_budu_keyed(&text), codex_toml_budu_extra_env(&text))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, false, Vec::new()),
            Err(e) => {
                return Err(bare(tf!(
                    "Codex 설정(config.toml)을 읽지 못해 등록을 중단했습니다: {e}",
                    "Couldn't read Codex config.toml, so registration was aborted: {e}"
                )))
            }
        }
    } else {
        (None, false, Vec::new())
    };
    let run_add = |include_agent: bool, last: &std::path::Path| {
        let mut c = codex_command(&cli);
        c.args(["mcp", "add", "budu"]);
        if include_agent {
            c.args(["--env", &format!("{}=codex", crate::agent_shared::AGENT_ENV)]);
        }
        for (k, v) in &extra_env {
            c.args(["--env", &format!("{k}={v}")]);
        }
        c.arg("--").arg(last);
        output_within(c, 30)
    };
    crate::agents::ensure_key("codex").map_err(bare)?;
    let mut rm = codex_command(&cli);
    rm.args(["mcp", "remove", "budu"]);
    let _ = output_within(rm, 30);
    let failure = match run_add(true, &mcp) {
        Ok(out) if out.status.success() => return Ok(()),
        Ok(out) => tf!(
            "등록 실패: {}",
            "Registration failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        Err(e) => tf!("codex 실행 실패: {e}", "Couldn't run codex: {e}"),
    };
    let restore_command = old.and_then(|cmd| {
        let _ = run_add(old_keyed, std::path::Path::new(&cmd));
        cli_cmd_head(&cli, "codex").map(|head| {
            let mut flags = String::new();
            if old_keyed {
                flags.push_str(&format!(" --env {}=codex", crate::agent_shared::AGENT_ENV));
            }
            for (k, v) in &extra_env {
                let shown = if k == "BUDU_CHAIN_ID" {
                    format!("{k}={v}")
                } else {
                    format!("{k}=<VALUE>")
                };
                flags.push_str(&format!(" --env {}", shell_quote_arg(&shown)));
            }
            format!("{head} mcp add budu{flags} -- {}", shell_quote_arg(&cmd))
        })
    });
    Err(ConnectError { message: failure, restore_command })
}

pub(crate) struct Codex;

impl AiClient for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }
    fn register_blocking(&self) -> Result<(), ConnectError> {
        connect_codex_blocking()
    }
}
