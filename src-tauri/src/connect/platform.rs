// AI 연결 OS 분기 — 사이드카 이름, 경로 정규화·비교, 셸 인용, Windows .cmd 실행, OS별 안내 문구.

use super::*;
use std::path::Path;

/// 실행 파일 옆 사이드카 바이너리 이름.
pub(super) const MCP_BIN_NAME: &str = if cfg!(windows) { "budu-mcp.exe" } else { "budu-mcp" };

/// 경로의 파일 이름이 우리 사이드카(`budu-mcp` / `budu-mcp.exe`)인가.
pub(super) fn is_mcp_bin_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if cfg!(windows) {
        name.eq_ignore_ascii_case("budu-mcp.exe") || name.eq_ignore_ascii_case("budu-mcp")
    } else {
        name == "budu-mcp"
    }
}

/// Windows 경로 비교용 정규화 — `\\?\` 접두 제거 및 `/` → `\` 통일.
#[cfg(any(windows, test))]
pub(super) fn normalize_windows_path(s: &str) -> String {
    let replaced = s.replace('/', "\\");
    if let Some(rest) = replaced
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| replaced.strip_prefix(r"\\?\unc\"))
    {
        return format!(r"\\{rest}");
    }
    if let Some(rest) = replaced.strip_prefix(r"\\?\") {
        return rest.to_string();
    }
    replaced
}

/// 등록된 command 경로가 현재 사이드카 경로와 같은 파일인지 비교한다.
pub(super) fn same_exe_path(a: &str, b: &str) -> bool {
    #[cfg(windows)]
    {
        normalize_windows_path(a).eq_ignore_ascii_case(&normalize_windows_path(b))
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

/// POSIX 셸에 그대로 붙여넣을 수 있게 작은따옴표로 감싼다(안의 `'` 는 `'\''` 로 탈출).
#[cfg(any(unix, test))]
pub(super) fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// PowerShell 작은따옴표 인용 — ASCII `'` 외에 PowerShell 이 문자열 구분자로 인식하는
/// 유니코드 굽은 작은따옴표(`‘` `’` `‚` `‛`)도 모두 두 번 써서 이스케이프한다.
#[cfg(any(windows, test))]
pub(super) fn ps_single_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        out.push(ch);
        if matches!(ch, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// Win32 `CommandLineToArgvW` 규칙에 맞춘 큰따옴표 인용 — PowerShell `--%` 뒤 JSON 전달용.
#[cfg(any(windows, test))]
pub(super) fn win32_argv_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in s.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
                    out.push('\\');
                }
                out.push('"');
                backslashes = 0;
            }
            _ => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

/// 현재 OS 터미널(Unix 셸 · Windows PowerShell)에 맞게 경로·일반 인자를 인용한다.
pub(super) fn shell_quote_arg(s: &str) -> String {
    #[cfg(windows)]
    {
        ps_single_quote(s)
    }
    #[cfg(not(windows))]
    {
        shell_single_quote(s)
    }
}

/// Windows PowerShell 5.1/7 공통으로 JSON 인자가 깨지지 않게 인용한다.
/// 네이티브 `.exe` 이고 `%` 가 없으면 `--%` + Win32 인용으로 PS 5.1 큰따옴표 유실을 막는다.
#[cfg(any(windows, test))]
pub(super) fn windows_quote_json_arg(cli: &Path, json: &str) -> String {
    let is_exe = cli
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if is_exe && !json.contains('%') {
        format!("--% {}", win32_argv_quote(json))
    } else {
        ps_single_quote(json)
    }
}

/// 복구 명령의 JSON 인자를 현재 OS 터미널 규칙으로 인용한다.
pub(super) fn shell_quote_json_arg(cli: &Path, json: &str) -> String {
    #[cfg(windows)]
    {
        let effective = resolve_direct_exe(cli).unwrap_or_else(|| cli.to_path_buf());
        windows_quote_json_arg(&effective, json)
    }
    #[cfg(not(windows))]
    {
        let _ = cli;
        shell_single_quote(json)
    }
}

/// Claude 데스크톱 앱이 내려받아 두는 Claude Code 폴더(macOS 홈 기준).
#[cfg(unix)]
pub(super) const CLAUDE_DESKTOP_CODE_DIR: &str = "Library/Application Support/Claude/claude-code";

/// ChatGPT 데스크톱 앱이 안에 싣고 오는 Codex CLI (macOS 앱 묶음 기준 상대 경로).
#[cfg(unix)]
pub(super) const CHATGPT_BUNDLED_CODEX: &str =
    "ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex";

#[cfg(unix)]
pub(super) fn is_chatgpt_bundled(p: &Path) -> bool {
    p.ends_with(CHATGPT_BUNDLED_CODEX)
}

/// 데스크톱 앱 안에 든 CLI 인가(macOS/Unix) — 터미널 PATH 에 없으니 절대경로를 써야 한다.
#[cfg(unix)]
pub(super) fn is_app_bundled_cli(p: &Path) -> bool {
    is_chatgpt_bundled(p) || p.to_string_lossy().contains(&format!("/{CLAUDE_DESKTOP_CODE_DIR}/"))
}

/// Windows(PowerShell) 수동·복구 명령의 머리 — 백엔드가 찾은 CLI 경로를 그대로 호출 연산자 `&` 로 감싼다.
/// (WindowsApps 별칭 충돌 및 내장 경로 누락을 함께 방지)
#[cfg(any(windows, test))]
pub(super) fn windows_cli_cmd_head(cli: &Path, name: &str) -> String {
    let s = cli.to_string_lossy();
    if s.is_empty() {
        name.into()
    } else {
        format!("& {}", ps_single_quote(&s))
    }
}

/// 사용자에게 보여 줄 명령의 머리 — Windows 는 찾은 절대경로(가능하면 심 대신 네이티브 `.exe`), Unix 는 내장본만 절대경로.
pub(super) fn cli_cmd_head(cli: &Path, name: &str) -> String {
    #[cfg(windows)]
    {
        let effective = resolve_direct_exe(cli).unwrap_or_else(|| cli.to_path_buf());
        windows_cli_cmd_head(&effective, name)
    }
    #[cfg(not(windows))]
    {
        if is_app_bundled_cli(cli) {
            shell_single_quote(&cli.to_string_lossy())
        } else {
            name.into()
        }
    }
}

/// Windows 후보 경로 탐색용 사용자 폴더 묶음(순수 테스트 주입용).
#[cfg(any(windows, test))]
pub(super) struct WinDirs<'a> {
    pub(super) home: Option<&'a Path>,
    pub(super) appdata: Option<&'a Path>,
    pub(super) local_appdata: Option<&'a Path>,
}

/// Windows 폴더 하나에서 네이티브 `.exe` 를 `.cmd` 보다 먼저 후보에 넣는다.
/// 확장자 없는 파일(npm 이 함께 만드는 POSIX sh 심)은 Win32 실행 불가이므로 제외한다.
#[cfg(any(windows, test))]
pub(super) fn push_win_exes(out: &mut Vec<PathBuf>, dir: PathBuf, name: &str) {
    out.push(dir.join(format!("{name}.exe")));
    out.push(dir.join(format!("{name}.cmd")));
}

#[cfg(windows)]
pub(super) fn split_abs_env_path() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).filter(|d| d.is_absolute()).collect())
        .unwrap_or_default()
}

#[cfg(windows)]
pub(super) fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// 사이드카 경로가 없을 때의 OS별 오류 문구.
pub(super) fn missing_mcp_message(temp: bool) -> String {
    #[cfg(target_os = "macos")]
    if temp {
        return ts!(
            "앱이 임시 위치(디스크 이미지 등)에서 실행 중이라 등록할 경로가 없습니다. \
             Budu 를 응용 프로그램 폴더로 옮겨서 실행한 뒤 다시 연결하십시오.",
            "The app is running from a temporary location (a disk image, for example), so \
             there's no path worth registering. Move Budu to your Applications folder, \
             open it from there, and connect again."
        )
        .into();
    }
    let _ = temp;
    tf!(
        "이 빌드에 {MCP_BIN_NAME} 가 없습니다. 앱을 다시 설치해 보십시오.",
        "This build has no {MCP_BIN_NAME}. Try reinstalling the app."
    )
}

/// CLI 를 찾지 못했을 때의 OS별 오류 문구.
pub(super) fn missing_cli_message(name: &str) -> String {
    #[cfg(windows)]
    {
        tf!(
            "{name} 명령을 찾지 못했습니다. 아래 수동 등록 명령을 PowerShell에서 실행하십시오.",
            "Couldn't find the {name} command. Run the manual command below in PowerShell."
        )
    }
    #[cfg(not(windows))]
    {
        tf!(
            "{name} 명령을 찾지 못했습니다. 아래 수동 등록 명령을 터미널에서 실행하십시오.",
            "Couldn't find the {name} command. Run the manual command below in a terminal."
        )
    }
}

/// Antigravity 설정 폴더가 없을 때의 OS별 오류 문구.
pub(super) fn antigravity_not_found_message() -> String {
    #[cfg(target_os = "macos")]
    {
        ts!("이 맥에서 Antigravity 를 찾지 못했습니다.", "Couldn't find Antigravity on this Mac.").into()
    }
    #[cfg(not(target_os = "macos"))]
    {
        ts!("이 PC에서 Antigravity 를 찾지 못했습니다.", "Couldn't find Antigravity on this PC.").into()
    }
}
