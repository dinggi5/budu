// Codex — codex CLI·CODEX_HOME 찾기, config.toml 등록 읽기, 등록 대행.

use super::*;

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

fn codex_toml_has_budu_section(toml: &str) -> bool {
    toml.lines()
        .map(|line| strip_toml_comment(line).trim())
        .any(|l| matches!(l, "[mcp_servers.budu]" | "[mcp_servers.\"budu\"]" | "[mcp_servers.'budu']"))
}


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
static SHELL_CODEX_HOME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// 셸 출력에서 표지 사이 값을 꺼낸다 — 순수 심장부(테스트 대상). `-i` 셸은 rc 파일이 찍는 글자가 섞일 수 있다.
pub(crate) fn parse_shell_codex_home(out: &str) -> Option<String> {
    let start = out.find(SHELL_MARK)? + SHELL_MARK.len();
    let end = start + out[start..].find(SHELL_MARK)?;
    let v = out[start..end].trim();
    (!v.is_empty()).then(|| v.to_string())
}

const SHELL_MARK: &str = "__BUDU_CODEX_HOME__";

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

fn shell_codex_home_blocking() -> Option<String> {
    SHELL_CODEX_HOME.get_or_init(probe_shell_codex_home).clone()
}

/// 앱 시작 때 부른다 — 로그인 셸의 CODEX_HOME 을 미리 읽어 둔다.
/// Codex 를 안 쓰는 사람에겐 셸(.zshrc 전체)을 띄우지 않는다 — rc 의 부작용(tmux 자동 시작 등)을 남의 앱이 일으키지 않게.
pub(crate) fn spawn_codex_home_probe() {
    std::thread::spawn(|| {
        // ChatGPT 앱 내장본만 있으면 미리 띄우지 않는다 — ChatGPT 만 깔린 사람 전원의 rc 를 돌리게 되므로.
        // 그 경우엔 연결할 때도 셸을 읽지 않는다 — 앱 환경 → ~/.codex 를 쓴다(`SHELL_CODEX_HOME`).
        if find_codex_cli().is_some_and(|p| !is_chatgpt_bundled(&p)) {
            let _ = shell_codex_home_blocking();
        }
    });
}

/// codex 가 실제로 읽는 설정 폴더 — CODEX_HOME(앱 환경 → 로그인 셸) 이 잡혀 있으면 그쪽, 아니면 ~/.codex.
/// 내장본만 있으면 로그인 셸 값은 읽지 않으니(`SHELL_CODEX_HOME`) 앱 환경 → ~/.codex 다 — 연결도 같은 곳에 쓴다.
pub(super) fn codex_home() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("CODEX_HOME") {
        if !dir.trim().is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    if let Some(Some(dir)) = SHELL_CODEX_HOME.get() {
        return Some(PathBuf::from(dir));
    }
    dirs::home_dir().map(|h| h.join(".codex"))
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

const CODEX_TOML_MAX_BYTES: u64 = 2 * 1024 * 1024;

pub(super) fn registered_codex_command() -> Option<String> {
    let text = crate::store::read_to_string_limited(&codex_home()?.join("config.toml"), CODEX_TOML_MAX_BYTES).ok()?;
    codex_toml_budu_command(&text)
}

/// ChatGPT 데스크톱 앱이 안에 싣고 오는 Codex CLI (앱 묶음 기준 상대 경로).
/// npm 으로 따로 깔지 않고 ChatGPT 앱만 쓰는 맥에서도 연결되게 마지막 후보로 둔다(이슈 #11).
const CHATGPT_BUNDLED_CODEX: &str = "ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex";

pub(super) fn is_chatgpt_bundled(p: &std::path::Path) -> bool {
    p.ends_with(CHATGPT_BUNDLED_CODEX)
}

/// codex CLI 를 찾는다 — 알려진 설치 위치(공식 스크립트·Homebrew·nvm) → PATH → ChatGPT 앱 내장본.
pub(super) fn find_codex_cli() -> Option<PathBuf> {
    codex_candidates(dirs::home_dir().as_deref(), std::env::var_os("PATH"))
        .into_iter()
        .find(|p| is_trusted_executable(p))
}

/// 찾는 순서: 사용자가 따로 깐 CLI(`~/.local/bin` · nvm · Homebrew · PATH)가 먼저, ChatGPT 앱 내장본은 맨 끝.
/// 따로 깐 쪽은 사용자가 고른 버전이라 앞세우고, 내장본은 그게 하나도 없을 때만 쓴다.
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

fn codex_command(cli: &std::path::Path) -> Command {
    let mut cmd = Command::new(cli);
    // codex 가 앱이 읽는 것과 같은 설정 폴더에 쓰게 — 로그인 셸에서만 잡힌 CODEX_HOME 을 넘긴다(내장본은 제외).
    if let Some(dir) = SHELL_CODEX_HOME.get().cloned().flatten().filter(|_| !is_chatgpt_bundled(cli)) {
        cmd.env("CODEX_HOME", dir);
    }
    if let Some(dir) = cli.parent() {
        let rest = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![dir.to_path_buf(), PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")];
        paths.extend(std::env::split_paths(&rest).filter(|d| d.is_absolute()));
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("PATH", joined);
        }
    }
    cmd
}

static CODEX_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(super) fn connect_codex_blocking() -> Result<(), ConnectError> {
    let bare = |message: String| ConnectError { message, restore_command: None };
    let Some(cli) = find_codex_cli() else {
        return Err(bare(
            ts!(
                "codex 명령을 찾지 못했습니다. 아래 명령을 터미널에 입력하십시오.",
                "Couldn't find the codex command. Run the command below in a terminal."
            )
            .into(),
        ));
    };
    // 등록 전에 설정 폴더를 확정한다 — 시작 때 읽기가 아직이면 여기서 기다린다(블로킹 스레드라 괜찮다).
    // 내장본이면 읽지 않는다 — 상태 조회(`codex_home`)와 같은 폴더(앱 환경 → ~/.codex)에 쓰게.
    if !is_chatgpt_bundled(&cli) {
        let _ = shell_codex_home_blocking();
    }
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
    let (old, old_keyed) = if let Some(cfg) = codex_home().map(|h| h.join("config.toml")) {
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
                (cmd, codex_toml_budu_keyed(&text))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, false),
            Err(e) => {
                return Err(bare(tf!(
                    "Codex 설정(config.toml)을 읽지 못해 등록을 중단했습니다: {e}",
                    "Couldn't read Codex config.toml, so registration was aborted: {e}"
                )))
            }
        }
    } else {
        (None, false)
    };
    let run = |args: &[&str], last: &std::path::Path| {
        let mut c = codex_command(&cli);
        c.args(args).arg(last);
        output_within(c, 30)
    };
    crate::agents::ensure_key("codex").map_err(bare)?;
    let mut rm = codex_command(&cli);
    rm.args(["mcp", "remove", "budu"]);
    let _ = output_within(rm, 30);
    let env_arg = format!("{}=codex", crate::agent_shared::AGENT_ENV);
    let failure = match run(&["mcp", "add", "budu", "--env", &env_arg, "--"], &mcp) {
        Ok(out) if out.status.success() => return Ok(()),
        Ok(out) => tf!(
            "등록 실패: {}",
            "Registration failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        Err(e) => tf!("codex 실행 실패: {e}", "Couldn't run codex: {e}"),
    };
    let restore_command = old.map(|cmd| {
        if old_keyed {
            let _ = run(&["mcp", "add", "budu", "--env", &env_arg, "--"], std::path::Path::new(&cmd));
            format!(
                "{} mcp add budu --env {env_arg} -- {}",
                cli_cmd_head(&cli, "codex"),
                shell_single_quote(&cmd)
            )
        } else {
            let _ = run(&["mcp", "add", "budu", "--"], std::path::Path::new(&cmd));
            format!("{} mcp add budu -- {}", cli_cmd_head(&cli, "codex"), shell_single_quote(&cmd))
        }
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
