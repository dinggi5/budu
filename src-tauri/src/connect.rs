// AI 연결 — Claude 데스크톱/Claude Code 연결을 앱 밖(릴리스 페이지·터미널)이
// 아니라 앱 안에서 끝낸다.
//
//   Claude 데스크톱: 앱 Resources 에 동봉한 확장(budu.mcpb)을 열면 설치 다이얼로그가 뜬다.
//   Claude Code:     claude CLI 를 찾아 `mcp add --scope user` 등록을 대행한다.
//
// 여기의 "감지"는 전부 이 맥의 파일 상태를 읽는 것뿐이다(네트워크 0). 파일이 있다고
// 연결이 살아 있다는 뜻은 아니므로, 연결 여부의 최종 진실은 ipc::get_agent_status
// (메인 화면 배지)다 — 이 화면은 그 옆에서 "연결까지 남은 단계"를 보여주는 역할.

use crate::i18n::{tf, ts};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

/// Claude 데스크톱 번들 ID — /Applications/Claude.app 에서 실측한 공개 값.
/// `open -b` 로 이 앱을 콕 집어 열어야, .mcpb 기본 핸들러가 다른 앱으로 바뀐
/// 환경에서도 설치 다이얼로그가 Claude 에 뜬다.
const CLAUDE_DESKTOP_BUNDLE_ID: &str = "com.anthropic.claudefordesktop";

/// AI 연결 화면이 그리는 상태 한 벌. 전부 로컬 파일 감지 결과다.
#[derive(Serialize)]
pub(crate) struct ConnectStatus {
    /// Claude 데스크톱 앱이 설치돼 있는지 (/Applications · ~/Applications).
    pub(crate) desktop_installed: bool,
    /// Claude 데스크톱에 Budu 확장이 설치돼 있는지 — 확장 폴더의 manifest 를 읽는
    /// 최선 노력 감지. 폴더 구조가 바뀌면 false 로 남을 수 있다(연결 배지가 보완).
    pub(crate) desktop_ext_installed: bool,
    /// 확장은 깔려 있는데 Claude 데스크톱 설정에서 **꺼 둔** 상태. 이때는 「준비됨」이 아니다 —
    /// Claude 를 켜도 우리를 안 띄운다. 설정 파일을 못 읽으면 false(꺼졌다고 단정하지 않는다).
    pub(crate) desktop_ext_disabled: bool,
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

/// 셸에 그대로 붙여넣을 수 있게 작은따옴표로 감싼다(안의 ' 는 '\'' 로 탈출).
/// 프론트가 경로에 하는 것과 같은 처리 — 여기서는 JSON 이라 따옴표가 반드시 들어간다.
fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// 임시 실행 위치인가 — App Translocation(/private/var/folders/…)과 DMG 마운트.
/// 이 경로를 등록하면 마운트 해제·재실행 순간 죽는 등록이 남는다.
///
/// /Volumes 프리픽스만으로 자르면 외장 SSD·2차 볼륨에 설치한 정상 사용자까지
/// 거부한다 — DMG 는 읽기 전용으로 마운트되고 외장 디스크는
/// 쓰기 가능하니, /Volumes 는 볼륨이 읽기 전용일 때만 임시로 본다.
/// 판정 로직은 순수 심장부(closure 주입, 테스트 대상)로 분리.
fn classify_temp_location(
    p: &std::path::Path,
    volume_is_read_only: impl Fn(&std::path::Path) -> bool,
) -> bool {
    // /var 는 /private/var 의 심링크라 current_exe 가 어느 쪽으로 줄지 몰라 둘 다 본다.
    let s = p.to_string_lossy();
    if s.starts_with("/private/var/folders/") || s.starts_with("/var/folders/") {
        return true;
    }
    s.starts_with("/Volumes/") && volume_is_read_only(p)
}

/// 이 경로가 놓인 파일시스템이 읽기 전용으로 마운트돼 있는가 (statfs MNT_RDONLY).
/// 경로가 없거나 statfs 가 실패하면 false — 판별 불가로 사용자를 막지 않는다.
fn volume_is_read_only(p: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else {
        return false;
    };
    let mut fs: libc::statfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statfs(c.as_ptr(), &mut fs) };
    rc == 0 && (fs.f_flags & libc::MNT_RDONLY as u32) != 0
}

fn path_is_temp_location(p: &std::path::Path) -> bool {
    classify_temp_location(p, volume_is_read_only)
}

/// 설치된 Budu.app 의 budu-mcp — mcpb 런처와 같은 후보 순서(/Applications → ~/Applications).
fn installed_mcp_path() -> Option<PathBuf> {
    let mut apps = vec![PathBuf::from("/Applications/Budu.app")];
    if let Some(h) = dirs::home_dir() {
        apps.push(h.join("Applications/Budu.app"));
    }
    apps.into_iter()
        .map(|a| a.join("Contents/MacOS/budu-mcp"))
        .find(|p| p.is_file())
}

/// 등록·안내에 쓸 budu-mcp 절대경로 + 임시 위치 여부.
///
/// 평소엔 실행 파일 옆의 사이드카다(릴리스 = Budu.app/Contents/MacOS/, dev =
/// target/debug/ — /Applications 하드코딩이 아니라서 ~/Applications 설치도 정확).
/// 임시 위치(Translocation·DMG)에서 실행 중이면 그 옆 경로는 곧 사라지므로
/// 설치본으로 해석하고, 설치본도 없으면 None 을 준다.
fn registerable_mcp_path() -> (Option<PathBuf>, bool) {
    let Ok(exe) = std::env::current_exe() else {
        return (None, false);
    };
    if path_is_temp_location(&exe) {
        return (installed_mcp_path(), true);
    }
    let p = exe.parent().map(|d| d.join("budu-mcp"));
    (p.filter(|p| p.is_file()), false)
}

/// 앱 번들의 CFBundleShortVersionString. `/usr/bin/plutil` 로 읽는다 — Info.plist 가
/// 텍스트든 바이너리든 같은 답을 주고, 절대경로라 PATH 에 가짜를 둔 환경을 안 탄다
/// (mcpb 런처와 같은 원칙). 못 읽으면 None — 버전을 모른다고 사용자를 막지는 않는다.
fn bundle_short_version(app: &std::path::Path) -> Option<String> {
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!v.is_empty()).then_some(v)
}

/// 임시 실행 → 설치본 등록 조합에서 버전이 갈리는가.
/// 순수 심장부: 설치본 버전을 읽는 함수를 주입받아 없는 경로로도 테스트한다.
///
/// mcp_path 는 `…/Budu.app/Contents/MacOS/budu-mcp` 라서 조상 셋을 올라가면 번들이다.
/// 임시 실행이 아니면 볼 것도 없다 — 그때 mcp_path 는 지금 이 앱 자신의 사이드카다.
fn classify_installed_mismatch(
    temp_location: bool,
    mcp_path: Option<&std::path::Path>,
    running_version: &str,
    read_version: impl Fn(&std::path::Path) -> Option<String>,
) -> Option<String> {
    if !temp_location {
        return None;
    }
    let app = mcp_path?.parent()?.parent()?.parent()?;
    let installed = read_version(app)?;
    (installed != running_version).then_some(installed)
}

/// Claude 데스크톱 설치 여부. 표준 폴더 둘을 먼저 보고(비용 0), 없을 때만 Spotlight 로
/// 번들 ID 를 찾는다(다른 폴더·볼륨에 설치해도 `open -b` 는 여는데
/// 감지만 "미설치"라 하면 연결 버튼이 사라진다). mcpb 런처와 같은 패턴: /usr/bin 절대경로.
fn desktop_installed() -> bool {
    if PathBuf::from("/Applications/Claude.app").is_dir()
        || dirs::home_dir().is_some_and(|h| h.join("Applications/Claude.app").is_dir())
    {
        return true;
    }
    Command::new("/usr/bin/mdfind")
        .arg(format!(
            "kMDItemCFBundleIdentifier == '{CLAUDE_DESKTOP_BUNDLE_ID}'"
        ))
        .output()
        .is_ok_and(|o| o.status.success() && !o.stdout.trim_ascii().is_empty())
}

/// 확장 manifest JSON 이 우리 확장(budu)인가 — 감지 로직의 순수 심장부(테스트 대상).
fn manifest_is_budu(json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(|n| n == "budu"))
        .unwrap_or(false)
}

fn claude_support_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join("Library/Application Support/Claude"))
}

/// Claude 데스크톱 확장 폴더에서 budu 확장의 폴더를 찾는다. 폴더가 없으면(확장을 하나도
/// 안 깔았으면 안 생긴다) None. 폴더 이름(예: `local.mcpb.dinggi5.budu`)이 곧 확장 id 다.
fn budu_ext_dir() -> Option<PathBuf> {
    let entries = std::fs::read_dir(claude_support_dir()?.join("Claude Extensions")).ok()?;
    entries.flatten().map(|e| e.path()).find(|p| {
        std::fs::read_to_string(p.join("manifest.json"))
            .map(|s| manifest_is_budu(&s))
            .unwrap_or(false)
    })
}

fn desktop_ext_installed() -> bool {
    budu_ext_dir().is_some()
}

/// 확장 설정 JSON 이 「꺼 둠」인가 — 순수 심장부(테스트 대상). `isEnabled` 가 **명시적으로 false** 일 때만.
/// 파일이 없거나 깨졌거나 칸이 없으면 꺼졌다고 단정하지 않는다(실측: 켜 둔 확장 = `{"isEnabled": true}`).
fn ext_settings_disabled(json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|v| v.get("isEnabled").and_then(|b| b.as_bool()))
        == Some(false)
}

/// budu 확장이 깔려 있고 Claude 데스크톱 설정에서 꺼 둔 상태인가.
fn desktop_ext_disabled() -> bool {
    let (Some(dir), Some(support)) = (budu_ext_dir(), claude_support_dir()) else {
        return false;
    };
    let Some(id) = dir.file_name() else {
        return false;
    };
    let mut name = id.to_os_string();
    name.push(".json");
    std::fs::read_to_string(support.join("Claude Extensions Settings").join(name))
        .map(|s| ext_settings_disabled(&s))
        .unwrap_or(false)
}

/// claude CLI 를 찾는다. GUI 앱의 PATH 는 셸과 달라(로그인 셸 rc 를 안 읽는다)
/// `which` 에 기댈 수 없으므로, 알려진 설치 위치를 먼저 보고 PATH → Claude 데스크톱 내장본 순으로 본다.
///
/// 한계: 내장본도 독립 CLI 처럼 `CLAUDE_CONFIG_DIR`(없으면 홈)의 `.claude.json` 에 쓰고, 상태 조회도 같은 규칙으로 읽는다.
/// 그런데 Finder 로 뜬 이 앱은 셸·데스크톱 설정에서 잡은 `CLAUDE_CONFIG_DIR` 를 못 본다 — 그 값을 바꾼 사람은
/// 화면엔 «연결됨» 인데 Claude 쪽은 다른 폴더를 읽어 budu 가 안 보일 수 있다(독립 CLI 에도 원래 있던 구멍).
fn find_claude_cli() -> Option<PathBuf> {
    // is_file 은 심링크를 따라간다 — 공식 설치가 심링크라 이게 맞다.
    claude_candidates(dirs::home_dir().as_deref(), std::env::var_os("PATH"))
        .into_iter()
        .find(|p| p.is_file())
}

/// Claude 데스크톱 앱이 내려받아 두는 Claude Code 폴더(홈 기준). 그 아래가 `<버전>/<해시>/claude.app/…`.
/// 같은 폴더에 `claude-code-vm` 같은 형제 폴더가 있어, 내장본 판정은 끝 `/` 까지 붙여 본다(`is_app_bundled_cli`).
const CLAUDE_DESKTOP_CODE_DIR: &str = "Library/Application Support/Claude/claude-code";

/// 찾는 순서: 따로 깐 CLI(`~/.local/bin` · 구 로컬 · Homebrew · PATH)가 먼저, Claude 데스크톱 내장본은 맨 끝(이슈 #11).
/// 내장본은 최신 버전 폴더부터 — 데스크톱이 업데이트하면 옛 폴더를 지우기도 하니 파일이 있는 첫 후보를 쓴다.
fn claude_candidates(home: Option<&std::path::Path>, path: Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = home {
        candidates.push(home.join(".local/bin/claude")); // 공식 네이티브 설치
        candidates.push(home.join(".claude/local/claude")); // 구 로컬 설치
    }
    candidates.push(PathBuf::from("/opt/homebrew/bin/claude"));
    candidates.push(PathBuf::from("/usr/local/bin/claude"));
    if let Some(path) = path {
        candidates.extend(std::env::split_paths(&path).map(|d| d.join("claude")));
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

/// `dir` 바로 아래 폴더들을 버전 숫자 내림차순으로 — 글자 순이면 2.1.9 가 2.1.334 보다 앞선다.
/// 앞의 `v` 는 떼고 본다(nvm 의 `v22.1.0`). 숫자가 아닌 조각은 0.
fn dirs_by_version_desc(dir: &std::path::Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut vers: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect();
    let key = |p: &PathBuf| -> Vec<u64> {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect())
            .unwrap_or_default()
    };
    vers.sort_by_key(|p| std::cmp::Reverse(key(p)));
    vers
}

/// 데스크톱 앱 안에 든 CLI 인가 — 터미널 PATH 에 없으니 사용자에게 보여 줄 명령엔 절대경로를 써야 한다.
fn is_app_bundled_cli(p: &std::path::Path) -> bool {
    // 프론트(`AgentBoard.tsx`)도 같은 조각 `/Library/Application Support/Claude/claude-code/` 로 본다.
    is_chatgpt_bundled(p) || p.to_string_lossy().contains(&format!("/{CLAUDE_DESKTOP_CODE_DIR}/"))
}

/// 사용자에게 보여 줄 명령의 머리 — 앱 내장본이면 따옴표 친 절대경로, 아니면 `name`(`claude`·`codex`).
fn cli_cmd_head(cli: &std::path::Path, name: &str) -> String {
    if is_app_bundled_cli(cli) {
        shell_single_quote(&cli.to_string_lossy())
    } else {
        name.into()
    }
}

/// ~/.claude.json 사용자 범위에 등록된 budu 서버의 command — 순수 심장부(테스트 대상).
/// 프로젝트 범위(.mcp.json 등)는 안 본다: 우리가 대행하는 등록이 사용자 범위고,
/// 프로젝트 범위는 그 폴더에서만 살아서 "연결됨"이라 말하면 거짓말이 되는 경우가 많다.
///
/// 이름만 보고 "등록됨"이라 하지 않는 이유: 옛 설치·옮긴 앱을
/// 가리키는 budu 항목이 있으면 화면은 "등록됨"인데 Claude 는 서버를 못 띄운다.
/// command 까지 돌려줘서 호출부가 현재 경로와 대조하게 한다.
/// ~/.claude.json 사용자 범위의 budu 항목 **전체** — 재등록이 실패했을 때 원복
/// (`claude mcp add-json`)에 쓴다. command 유무와 무관하게 항목이 있으면 준다
/// (command 없는 HTTP 서버 등록도 지웠으면 되돌려야 한다).
fn claude_json_budu_entry(json: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()?
        .get("mcpServers")?
        .get("budu")
        .cloned()
        .filter(|v| !v.is_null())
}

fn claude_json_budu_command(json: &str) -> Option<String> {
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

fn read_claude_json() -> Option<String> {
    std::fs::read_to_string(claude_json_path()?).ok()
}

fn registered_cli_command() -> Option<String> {
    read_claude_json().and_then(|s| claude_json_budu_command(&s))
}

fn registered_cli_entry() -> Option<serde_json::Value> {
    read_claude_json().and_then(|s| claude_json_budu_entry(&s))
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
        desktop_installed: desktop_installed(),
        desktop_ext_installed: desktop_ext_installed(),
        desktop_ext_disabled: desktop_ext_disabled(),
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

/// .claude.json 의 budu 항목 env 에 `BUDU_AGENT=<id>` 가 있나.
fn entry_has_agent(entry: &serde_json::Value, id: &str) -> bool {
    entry
        .get("env")
        .and_then(|e| e.get(crate::agent_shared::AGENT_ENV))
        .and_then(|v| v.as_str())
        == Some(id)
}

/// Claude Code 등록 JSON — 옛 항목의 env(사용자가 손으로 붙인 값)는 두고 `BUDU_AGENT` 만 넣는다.
pub(crate) fn claude_entry_json(mcp: &std::path::Path, old: Option<&serde_json::Value>) -> String {
    let mut env = old
        .and_then(|e| e.get("env"))
        .and_then(|e| e.as_object())
        .cloned()
        .unwrap_or_default();
    env.insert(crate::agent_shared::AGENT_ENV.into(), serde_json::Value::String("claude-code".into()));
    serde_json::json!({
        "type": "stdio",
        "command": mcp.to_string_lossy(),
        "args": [],
        "env": env,
    })
    .to_string()
}

/// config.toml 의 budu 등록에 `BUDU_AGENT = "codex"` 가 있나 — `[mcp_servers.budu.env]` 표나 budu 표 안의 인라인 `env = {…}`.
/// TOML 파서를 들이지 않는 최선 노력 감지다(못 알아보면 «다시 등록 필요» 로 보일 뿐).
pub(crate) fn codex_toml_budu_keyed(toml: &str) -> bool {
    let mut inside = false;
    for line in toml.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            inside = matches!(
                l,
                "[mcp_servers.budu]" | "[mcp_servers.\"budu\"]" | "[mcp_servers.budu.env]" | "[mcp_servers.\"budu\".env]"
            );
            continue;
        }
        if inside && l.contains(crate::agent_shared::AGENT_ENV) && l.contains("\"codex\"") {
            return true;
        }
    }
    false
}

/// 동봉한 확장(budu.mcpb)을 Claude 데스크톱으로 연다 → 설치 다이얼로그 직행.
/// 설치 승인 자체는 Claude 데스크톱 UI 에서 사람이 누른다(우리는 문만 두드린다).
#[tauri::command]
pub(crate) fn connect_claude_desktop(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::path::BaseDirectory;
    use tauri::Manager;
    if !desktop_installed() {
        return Err(ts!(
            "Claude 데스크톱이 설치돼 있지 않습니다. claude.ai/download 에서 먼저 설치하십시오.",
            "The Claude desktop app isn't installed. Get it from claude.ai/download first."
        )
        .into());
    }
    let mcpb = app
        .path()
        .resolve("budu.mcpb", BaseDirectory::Resource)
        .map_err(|e| {
            tf!(
                "동봉된 확장을 찾지 못했습니다: {e}",
                "Couldn't find the bundled extension: {e}"
            )
        })?;
    if !mcpb.is_file() {
        return Err(ts!(
            "동봉된 확장(budu.mcpb)이 이 빌드에 없습니다. 앱을 다시 설치해 보십시오.",
            "This build has no bundled extension (budu.mcpb). Try reinstalling the app."
        )
        .into());
    }
    // /usr/bin/open 절대경로 — PATH 의 가짜 open 을 타지 않게 (mcpb 런처와 같은 원칙).
    let out = Command::new("/usr/bin/open")
        .args(["-b", CLAUDE_DESKTOP_BUNDLE_ID])
        .arg(&mcpb)
        .output()
        .map_err(|e| {
            tf!(
                "Claude 데스크톱을 열지 못했습니다: {e}",
                "Couldn't open the Claude desktop app: {e}"
            )
        })?;
    if !out.status.success() {
        return Err(tf!(
            "Claude 데스크톱을 열지 못했습니다: {}",
            "Couldn't open the Claude desktop app: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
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

fn connect_claude_code_blocking() -> Result<(), ConnectError> {
    // 아직 아무것도 안 지운 실패들 — 되돌릴 게 없으니 restore_command 도 없다.
    let bare = |message: String| ConnectError {
        message,
        restore_command: None,
    };
    let Some(cli) = find_claude_cli() else {
        return Err(bare(
            ts!(
                "claude 명령을 찾지 못했습니다. 아래 수동 등록 명령을 터미널에서 실행하십시오.",
                "Couldn't find the claude command. Run the manual command below in a terminal."
            )
            .into(),
        ));
    };
    let (mcp, temp) = registerable_mcp_path();
    let Some(mcp) = mcp else {
        if temp {
            // 임시 경로(Translocation·DMG)를 등록하면 마운트 해제·재실행 순간 Claude 가
            // 서버를 못 띄우는 등록이 남는다 — 등록하느니 거부가 낫다.
            return Err(bare(
                ts!(
                    "앱이 임시 위치(디스크 이미지 등)에서 실행 중이라 등록할 경로가 없습니다. \
                     Budu 를 응용 프로그램 폴더로 옮겨서 실행한 뒤 다시 연결하십시오.",
                    "The app is running from a temporary location (a disk image, for example), so \
                     there's no path worth registering. Move Budu to your Applications folder, \
                     open it from there, and connect again."
                )
                .into(),
            ));
        }
        return Err(bare(
            ts!(
                "이 빌드에 budu-mcp 가 없습니다. 앱을 다시 설치해 보십시오.",
                "This build has no budu-mcp. Try reinstalling the app."
            )
            .into(),
        ));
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
enum AddWith {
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
fn reregister(cli: &std::path::Path, add: AddWith) -> Result<(), ConnectError> {
    let old_entry = registered_cli_entry();
    let mut rm = Command::new(cli);
    rm.args(["mcp", "remove", "--scope", "user", "budu"]);
    let _ = output_within(rm, 30);
    let mut cmd = Command::new(cli);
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
            let mut back = Command::new(cli);
            back.args(["mcp", "add-json", "--scope", "user", "budu"]).arg(&old_json);
            let restored = output_within(back, 30).is_ok_and(|o| o.status.success());
            let note = if restored {
                ts!(
                    " 기존 등록은 그대로 되돌려 놨습니다.",
                    " Your previous entry was put back."
                )
            } else {
                ts!(" 기존 budu 등록을 복원하지 못했습니다 — 아래 명령으로 직접 등록하십시오.", " Couldn't restore your previous budu entry — register it yourself with the command below.")
            };
            // 원복이 성공했든 실패했든 이 명령을 준다. 성공했어도 아래 수동 시퀀스의
            // remove 가 그걸 다시 지울 수 있으니, 되돌릴 손잡이는 손에 쥐고 있어야 한다.
            (
                note,
                Some(format!(
                    "{} mcp add-json --scope user budu {}",
                    cli_cmd_head(cli, "claude"),
                    shell_single_quote(&old_json)
                )),
            )
        }
        None => ("", None),
    };
    Err(ConnectError {
        message: format!("{failure}{restore_note}"),
        restore_command,
    })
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
    let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/')).unwrap_or_else(|| "/bin/zsh".into());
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
fn codex_home() -> Option<PathBuf> {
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
        let l = line.trim();
        if l.starts_with('[') {
            inside = l == "[mcp_servers.budu]" || l == "[mcp_servers.\"budu\"]";
            continue;
        }
        if !inside {
            continue;
        }
        let Some(rest) = l.strip_prefix("command") else { continue };
        let rest = rest.trim_start();
        let Some(v) = rest.strip_prefix('=') else { continue };
        let v = v.trim();
        // "…" 기본 문자열(\ 탈출 처리) 또는 '…' 리터럴 문자열.
        if let Some(body) = v.strip_prefix('\'') {
            return body.split('\'').next().map(str::to_string);
        }
        let body = v.strip_prefix('"')?;
        let mut out = String::new();
        let mut chars = body.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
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
        return None;
    }
    None
}

fn registered_codex_command() -> Option<String> {
    let text = std::fs::read_to_string(codex_home()?.join("config.toml")).ok()?;
    codex_toml_budu_command(&text)
}

/// ChatGPT 데스크톱 앱이 안에 싣고 오는 Codex CLI (앱 묶음 기준 상대 경로).
/// npm 으로 따로 깔지 않고 ChatGPT 앱만 쓰는 맥에서도 연결되게 마지막 후보로 둔다(이슈 #11).
const CHATGPT_BUNDLED_CODEX: &str = "ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex";

fn is_chatgpt_bundled(p: &std::path::Path) -> bool {
    p.ends_with(CHATGPT_BUNDLED_CODEX)
}

/// codex CLI 를 찾는다 — 알려진 설치 위치(공식 스크립트·Homebrew·nvm) → PATH → ChatGPT 앱 내장본.
fn find_codex_cli() -> Option<PathBuf> {
    codex_candidates(dirs::home_dir().as_deref(), std::env::var_os("PATH"))
        .into_iter()
        .find(|p| p.is_file())
}

/// 찾는 순서: 사용자가 따로 깐 CLI(`~/.local/bin` · nvm · Homebrew · PATH)가 먼저, ChatGPT 앱 내장본은 맨 끝.
/// 따로 깐 쪽은 사용자가 고른 버전이라 앞세우고, 내장본은 그게 하나도 없을 때만 쓴다.
fn codex_candidates(home: Option<&std::path::Path>, path: Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = home {
        candidates.push(home.join(".local/bin/codex"));
        // nvm: 최신 버전 폴더를 먼저(숫자 정렬 — 글자 순이면 v9 가 v22 보다 앞선다).
        candidates.extend(dirs_by_version_desc(&home.join(".nvm/versions/node")).into_iter().map(|v| v.join("bin/codex")));
    }
    candidates.push(PathBuf::from("/opt/homebrew/bin/codex"));
    candidates.push(PathBuf::from("/usr/local/bin/codex"));
    if let Some(path) = path {
        candidates.extend(std::env::split_paths(&path).map(|d| d.join("codex")));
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
        paths.extend(std::env::split_paths(&rest));
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("PATH", joined);
        }
    }
    cmd
}

/// 자식 프로세스를 최대 `secs` 초 기다린다 — codex(node)가 걸려도 앱이 같이 멈추지 않게. 넘기면 죽이고 오류.
fn output_within(mut cmd: Command, secs: u64) -> std::io::Result<std::process::Output> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    // 자식을 새 프로세스 그룹의 우두머리로 — 넘기면 그룹째(셸이 띄운 손자까지) 죽여 파이프를 놓게 한다.
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0).spawn()?;
    let pid = child.id();
    // 파이프 읽기·기다리기는 딴 스레드에서(출력이 커도, 손자가 파이프를 물고 있어도 여기서 막히지 않게).
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(std::time::Duration::from_secs(secs)) {
        Ok(out) => out,
        Err(_) => {
            // 넘겼다 — 자식을 죽인다(남은 스레드는 파이프가 닫히면 끝난다).
            // 먼저 TERM(설정 파일을 쓰던 CLI 가 마무리할 틈), 잠깐 뒤 KILL.
            let group = format!("-{pid}");
            let _ = Command::new("/bin/kill").args(["-TERM", "--", &group]).status();
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let _ = Command::new("/bin/kill").args(["-9", "--", &group]).status();
            Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out"))
        }
    }
}

/// codex CLI 에 budu 등록을 대행한다. 실패하면 옛 등록(command 만)을 되살려 둔다.
/// 프로세스를 기다리는 동안 화면이 얼지 않게 블로킹 스레드에서 돈다.
#[tauri::command]
pub(crate) async fn connect_codex() -> Result<(), ConnectError> {
    tauri::async_runtime::spawn_blocking(connect_codex_blocking)
        .await
        .unwrap_or_else(|e| Err(ConnectError { message: e.to_string(), restore_command: None }))
}

fn connect_codex_blocking() -> Result<(), ConnectError> {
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
    let old = registered_codex_command();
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
        let _ = run(&["mcp", "add", "budu", "--"], std::path::Path::new(&cmd));
        format!("{} mcp add budu -- {}", cli_cmd_head(&cli, "codex"), shell_single_quote(&cmd))
    });
    Err(ConnectError { message: failure, restore_command })
}

// ── Antigravity ───────────────────────────────────────────────────────────────────────
// CLI 를 부르지 않고 설정 파일에 직접 쓴다. Antigravity(Gemini 앱에 든 것 포함)는 MCP 서버를
// `~/.gemini/config/mcp_config.json` 의 `mcpServers` 에서 읽는다(앱 바이너리의 문자열로 확인 — 2026-12).
// 형식은 Claude 와 같은 `{ command, args, env }`. 다른 서버 항목·다른 최상위 키는 그대로 둔다.

fn antigravity_config_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".gemini/config"))
}

struct AgEntry {
    installed: bool,
    entry: Option<serde_json::Value>,
}

fn antigravity_entry() -> AgEntry {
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

/// 같은 폴더의 임시 파일에 쓰고 rename — 쓰다 죽어도 원래 설정이 반쯤 깨지지 않게. 폴더·파일 권한은 건드리지 않는다
/// (`store::write_atomic` 은 ~/.budu 용이라 폴더를 0700 으로 좁힌다 — 남의 설정 폴더엔 쓰면 안 된다).
fn write_replace(path: &std::path::Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    // 심볼릭 링크(dotfiles 관리 등)면 링크가 아니라 그 끝의 실제 파일을 바꾼다.
    // 끊어진 링크(대상 파일이 아직 없음)는 canonicalize 가 실패한다 — 그때도 링크가 가리키는 자리에 쓴다.
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| match std::fs::read_link(path) {
        Ok(t) if t.is_absolute() => t,
        Ok(t) => path.parent().map(|d| d.join(&t)).unwrap_or(t),
        Err(_) => path.to_path_buf(),
    });
    let path = real.as_path();
    let dir = path.parent().ok_or_else(|| "no parent".to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(".mcp_config.json.budu.{}.tmp", std::process::id()));
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        if let Ok(meta) = std::fs::metadata(path) {
            let _ = f.set_permissions(meta.permissions());
        }
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res.map_err(|e| e.to_string())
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

/// 정식 설치본(…/X.app/Contents/MacOS/budu)에서 도는가. dev(`target/debug`)는 아니다.
fn is_app_bundle_exe(exe: &std::path::Path) -> bool {
    let Some(macos) = exe.parent() else { return false };
    let Some(contents) = macos.parent() else { return false };
    let Some(app) = contents.parent() else { return false };
    macos.file_name().is_some_and(|n| n == "MacOS")
        && contents.file_name().is_some_and(|n| n == "Contents")
        && app.extension().is_some_and(|e| e == "app")
}

/// 옛 Claude Code 등록을 이 설치본으로 고쳐도 되는가 — 자가 복구의 순수 심장부(테스트 대상).
///
/// 고치는 건 **틀림없이 우리 것이었고, 그대로 두면 Claude 가 Budu 를 못 띄우거나 옛 사본을 띄우는** 등록뿐이다:
///   · 파일이 없다(앱을 옮김·지움 — 죽은 등록).
///   · 임시 위치다(디스크 이미지·Translocation — 마운트가 풀리면 죽는다).
///   · 다른 Budu.app 사본 안의 budu-mcp 다(옛 설치·복사본 — 지금 쓰는 건 이 앱이다).
/// 살아 있는 번들 밖 경로(개발자의 `target/debug` 등)는 사람이 일부러 고른 것이라 안 건드린다. 파일 이름이
/// budu-mcp 가 아니면(래퍼 스크립트 등) 우리 것인지조차 모른다 — 안 건드린다.
fn should_heal(
    old: &str,
    ours: &std::path::Path,
    exists: impl Fn(&std::path::Path) -> bool,
    is_temp: impl Fn(&std::path::Path) -> bool,
) -> bool {
    let old = std::path::Path::new(old);
    if old == ours || old.file_name().is_none_or(|n| n != "budu-mcp") {
        return false;
    }
    !exists(old) || is_temp(old) || is_app_bundle_exe(old)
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

fn heal_cli_registration() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    if !is_app_bundle_exe(&exe) || path_is_temp_location(&exe) {
        return None;
    }
    let ours = exe.parent()?.join("budu-mcp");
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

#[cfg(test)]
mod tests;
