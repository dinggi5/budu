use super::*;

// CLI 등록 감지: 사용자 범위 mcpServers 의 command 를 돌려준다(이름만 보지 않는다 —
// 옛 경로를 가리키는 등록을 "등록됨"으로 속이지 않기 위해.).
#[test]
fn claude_json_detection() {
    assert_eq!(
        claude_json_budu_command(r#"{"mcpServers":{"budu":{"command":"/a/budu-mcp"}}}"#),
        Some("/a/budu-mcp".to_string())
    );
    assert_eq!(
        claude_json_budu_command(r#"{"mcpServers":{"playwright":{}}}"#),
        None
    );
    // command 없는 항목(HTTP 서버 등)은 경로 대조가 불가 → None.
    assert_eq!(
        claude_json_budu_command(r#"{"mcpServers":{"budu":{}}}"#),
        None
    );
    // 프로젝트 범위에만 있는 건 등록으로 안 친다.
    assert_eq!(
        claude_json_budu_command(
            r#"{"projects":{"/a":{"mcpServers":{"budu":{"command":"x"}}}}}"#
        ),
        None
    );
    assert_eq!(claude_json_budu_command("{}"), None);
    assert_eq!(claude_json_budu_command("broken"), None);
}

// 원복용 항목 스냅숏: command 가 없어도 항목이 있으면 통째로 돌려준다(HTTP 서버
// 등록도 지웠으면 되돌려야 한다). null·부재는 "항목 없음".
#[test]
fn claude_json_entry_snapshot() {
    let json = r#"{"mcpServers":{"budu":{"type":"stdio","command":"/a/budu-mcp","args":[]}}}"#;
    let entry = claude_json_budu_entry(json).expect("항목이 있어야 한다");
    assert_eq!(entry["command"], "/a/budu-mcp");
    assert_eq!(entry["type"], "stdio");
    assert!(claude_json_budu_entry(r#"{"mcpServers":{"budu":{}}}"#).is_some());
    assert_eq!(
        claude_json_budu_entry(r#"{"mcpServers":{"budu":null}}"#),
        None
    );
    assert_eq!(claude_json_budu_entry(r#"{"mcpServers":{}}"#), None);
    assert_eq!(claude_json_budu_entry("{}"), None);
}

// 임시 실행 위치 감지: Translocation 은 무조건 임시,
// /Volumes 는 읽기 전용(DMG)일 때만 임시 — 외장 SSD 설치(쓰기 가능)는 정상 취급.
#[cfg(target_os = "macos")]
#[test]
fn temp_location_detection() {
    use std::path::Path;
    let ro = |_: &Path| true; // DMG 처럼 읽기 전용 볼륨
    let rw = |_: &Path| false; // 외장 SSD 처럼 쓰기 가능 볼륨
    assert!(classify_temp_location(
        Path::new(
            "/private/var/folders/ab/xyz/T/AppTranslocation/UUID/d/Budu.app/Contents/MacOS/budu"
        ),
        rw, // Translocation 은 볼륨 상태와 무관하게 임시
    ));
    assert!(classify_temp_location(
        Path::new("/var/folders/ab/xyz/T/AppTranslocation/UUID/d/Budu.app/Contents/MacOS/budu"),
        rw,
    ));
    assert!(classify_temp_location(
        Path::new("/Volumes/Budu 0.1.2/Budu.app/Contents/MacOS/budu"),
        ro,
    ));
    assert!(!classify_temp_location(
        Path::new("/Volumes/외장SSD/Applications/Budu.app/Contents/MacOS/budu"),
        rw,
    ));
    assert!(!classify_temp_location(
        Path::new("/Applications/Budu.app/Contents/MacOS/budu"),
        ro, // 프리픽스가 아니면 볼륨 상태는 보지도 않는다
    ));
    assert!(!classify_temp_location(
        Path::new("/Users/a/Applications/Budu.app/Contents/MacOS/budu"),
        rw,
    ));
    assert!(!classify_temp_location(
        Path::new("/Users/a/프로젝트/지갑지갑/src-tauri/target/debug/budu"),
        rw,
    ));
}

// 임시 실행 중 설치본 버전 대조. 등록될 budu-mcp 는 설치본
// 안의 것이라, 그게 지금 화면을 그리는 이 앱과 다른 버전이면 사용자에게 알려야 한다.
#[test]
fn installed_version_mismatch_detection() {
    use std::path::{Path, PathBuf};
    let mcp: PathBuf = "/Applications/Budu.app/Contents/MacOS/budu-mcp".into();
    let reads = |v: &'static str| move |_: &Path| Some(v.to_string());

    // 임시 실행이 아니면 볼 것도 없다 — mcp_path 는 이 앱 자신의 사이드카다.
    assert_eq!(
        classify_installed_mismatch(false, Some(&mcp), "0.2.1", reads("0.2.0")),
        None
    );
    // 임시 실행 + 설치본 버전이 다름 → 그 버전을 알린다.
    assert_eq!(
        classify_installed_mismatch(true, Some(&mcp), "0.2.1", reads("0.2.0")),
        Some("0.2.0".to_string())
    );
    // 같은 버전이면 조용히.
    assert_eq!(
        classify_installed_mismatch(true, Some(&mcp), "0.2.1", reads("0.2.1")),
        None
    );
    // 설치본이 아예 없어 등록할 경로가 없는 상태(프론트는 "옮기기" 안내를 띄운다).
    assert_eq!(
        classify_installed_mismatch(true, None, "0.2.1", reads("0.2.0")),
        None
    );
    // 버전을 못 읽으면 막지 않는다 — 모르는 걸 경고로 바꾸지 않는다.
    assert_eq!(
        classify_installed_mismatch(true, Some(&mcp), "0.2.1", |_: &Path| None),
        None
    );
    // 조상 셋을 못 올라가는 짧은 경로 → None (패닉이 아니라).
    assert_eq!(
        classify_installed_mismatch(true, Some(Path::new("/budu-mcp")), "0.2.1", reads("0.2.0")),
        None
    );
}

// 실물 plutil 스모크: 이 맥에 깔린 Budu.app 이 있으면 버전 문자열이 나와야 하고,
// 없는 번들은 None 이어야 한다(못 읽는다고 패닉하지 않는다).
#[cfg(target_os = "macos")]
#[test]
fn bundle_version_smoke() {
    use std::path::Path;
    assert_eq!(bundle_short_version(Path::new("/no/such/App.app")), None);
    let installed = Path::new("/Applications/Budu.app");
    if installed.is_dir() {
        let v = bundle_short_version(installed).expect("설치된 앱은 버전이 읽혀야 한다");
        assert!(
            v.chars().next().is_some_and(|c| c.is_ascii_digit()),
            "버전 같지 않은 값: {v}"
        );
    }
}

// 자가 복구 대상: 우리 것이었고 그대로 두면 죽거나 옛 사본을 띄우는 등록만 고친다.
#[test]
fn heal_only_dead_temp_or_other_bundle() {
    use std::path::Path;
    let ours = Path::new("/Applications/Budu.app/Contents/MacOS/budu-mcp");
    let alive = |_: &Path| true;
    let dead = |_: &Path| false;
    let not_temp = |_: &Path| false;
    let temp = |_: &Path| true;

    // 이미 이 앱 → 할 일 없음.
    assert!(!should_heal(ours.to_str().unwrap(), ours, alive, not_temp));
    // 앱을 옮기거나 지워 죽은 등록 → 고친다(번들 밖 경로라도 — 죽었으면 누구에게도 쓸모없다).
    assert!(should_heal("/Users/a/Desktop/Budu.app/Contents/MacOS/budu-mcp", ours, dead, not_temp));
    assert!(should_heal("/Users/a/old/target/release/budu-mcp", ours, dead, not_temp));
    // 디스크 이미지에서 등록해 둔 것 → 고친다.
    assert!(should_heal("/Volumes/Budu 0.4.3/Budu.app/Contents/MacOS/budu-mcp", ours, alive, temp));
    // 살아 있는 다른 Budu.app 사본 → macOS 번들 판정은 macOS 에서만 true.
    #[cfg(target_os = "macos")]
    assert!(should_heal("/Users/a/Applications/Budu.app/Contents/MacOS/budu-mcp", ours, alive, not_temp));
    // 살아 있는 dev 빌드 → 개발자가 일부러 고른 것. 안 건드린다.
    assert!(!should_heal("/Users/a/지갑지갑/target/debug/budu-mcp", ours, alive, not_temp));
    // 이름이 budu-mcp 가 아니면(래퍼 등) 우리 것인지 모른다 — 죽었어도 안 건드린다.
    assert!(!should_heal("/usr/local/bin/my-budu-wrapper", ours, dead, not_temp));
    assert!(!should_heal("", ours, dead, not_temp));
    #[cfg(windows)]
    {
        let win_ours = Path::new(r"C:\Users\a\AppData\Local\Budu\budu-mcp.exe");
        assert!(!should_heal(r"c:/users/a/appdata/local/budu/budu-mcp.exe", win_ours, alive, not_temp));
        assert!(should_heal(r"C:\Old\Budu\budu-mcp.exe", win_ours, dead, not_temp));
    }
}

// 실물 claude CLI 로 자가 복구의 add-json 경로를 돈다. 사용자의 ~/.claude.json 대신 임시
// CLAUDE_CONFIG_DIR 을 쓴다 — 환경 변수를 바꾸므로 혼자 돌린다:
//   cargo test reregister_json_real -- --ignored --test-threads=1
// 보는 것: command 만 바뀌고 사용자가 붙인 env·args 는 그대로 남는다.
#[cfg(unix)]
#[test]
#[ignore]
fn reregister_json_real() {
    let Some(cli) = find_claude_cli() else {
        eprintln!("claude CLI 없음 — 건너뜀");
        return;
    };
    let dir = std::env::temp_dir().join(format!("budu-heal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", &dir);
    let old = r#"{"type":"stdio","command":"/gone/Budu.app/Contents/MacOS/budu-mcp","args":["--x"],"env":{"BUDU_X":"1"}}"#;
    let seeded = Command::new(&cli)
        .args(["mcp", "add-json", "--scope", "user", "budu", old])
        .output()
        .unwrap();
    assert!(seeded.status.success(), "{}", String::from_utf8_lossy(&seeded.stderr));
    let entry = registered_cli_entry().expect("심은 항목이 읽혀야 한다");
    let mut next = entry.clone();
    next["command"] = serde_json::Value::String("/Applications/Budu.app/Contents/MacOS/budu-mcp".into());
    if let Err(e) = reregister(&cli, AddWith::Json(next.to_string())) {
        panic!("{}", e.message);
    }
    let after = registered_cli_entry().expect("다시 등록된 항목");
    assert_eq!(after["command"], "/Applications/Budu.app/Contents/MacOS/budu-mcp");
    assert_eq!(after["env"]["BUDU_X"], "1");
    assert_eq!(after["args"][0], "--x");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(target_os = "macos")]
#[test]
fn app_bundle_exe_detection() {
    use std::path::Path;
    assert!(is_app_bundle_exe(Path::new("/Applications/Budu.app/Contents/MacOS/budu")));
    assert!(!is_app_bundle_exe(Path::new("/a/target/debug/budu")));
    assert!(!is_app_bundle_exe(Path::new("/Applications/Budu.app/Contents/Resources/budu")));
    assert!(!is_app_bundle_exe(Path::new("/budu")));
}

// 원복 명령의 셸 인용: JSON 은 따옴표를 반드시 물고 있고, 값 안에 작은따옴표가
// 들어와도 명령이 쪼개지면 안 된다.
#[test]
fn restore_command_quoting() {
    assert_eq!(
        shell_single_quote(r#"{"command":"/a/budu-mcp"}"#),
        r#"'{"command":"/a/budu-mcp"}'"#
    );
    assert_eq!(
        shell_single_quote("/Users/a/it's here/budu-mcp"),
        r#"'/Users/a/it'\''s here/budu-mcp'"#
    );
}

// 실물 statfs 스모크: 루트 볼륨(쓰기 가능한 데이터 볼륨에 병합 마운트)은 이 판정에서
// 읽기 전용이 아니어야 하고, 없는 경로는 판별 불가 → false(사용자를 막지 않는다).
#[cfg(target_os = "macos")]
#[test]
fn volume_read_only_smoke() {
    use std::path::Path;
    assert!(!volume_is_read_only(Path::new("/Applications")));
    assert!(!volume_is_read_only(Path::new("/no/such/path/anywhere")));
}

#[test]
fn codex_toml_detection() {
    let t = r#"
model = "x"
[mcp_servers.other]
command = "/nope"

[mcp_servers.budu]
command = "/Applications/Budu.app/Contents/MacOS/budu-mcp"
args = []
"#;
    assert_eq!(codex_toml_budu_command(t).as_deref(), Some("/Applications/Budu.app/Contents/MacOS/budu-mcp"));
    let q = "[mcp_servers.\"budu\"]\ncommand = 'C:\\x y'\n";
    assert_eq!(codex_toml_budu_command(q).as_deref(), Some("C:\\x y"));
    let esc = "[mcp_servers.budu]\ncommand = \"/a \\\"b\\\"\"\n";
    assert_eq!(codex_toml_budu_command(esc).as_deref(), Some("/a \"b\""));
    // 다른 표의 command 를 잡지 않는다.
    assert_eq!(codex_toml_budu_command("[mcp_servers.other]\ncommand = \"/x\"\n"), None);
    assert_eq!(codex_toml_budu_command("[mcp_servers.budu]\nargs = []\n[x]\ncommand = \"/y\"\n"), None);
    assert_eq!(codex_toml_budu_command(""), None);
}

#[cfg(unix)]
#[test]
fn shell_codex_home_is_read_between_marks() {
    // rc 파일이 찍은 글자가 앞뒤에 섞여도 표지 사이만 읽는다.
    let out = "Welcome!\n__BUDU_CODEX_HOME__/Users/a/.codex-work__BUDU_CODEX_HOME__\n";
    assert_eq!(parse_shell_codex_home(out).as_deref(), Some("/Users/a/.codex-work"));
    // 비어 있으면(셸에도 없음) None → ~/.codex 로 물러선다.
    assert_eq!(parse_shell_codex_home("__BUDU_CODEX_HOME____BUDU_CODEX_HOME__"), None);
    // 표지가 없거나 하나뿐이면(셸 오류) None.
    assert_eq!(parse_shell_codex_home("zsh: command not found"), None);
    assert_eq!(parse_shell_codex_home("__BUDU_CODEX_HOME__/x"), None);
}

#[test]
fn antigravity_config_merge() {
    let mcp = std::path::Path::new("/Applications/Budu.app/Contents/MacOS/budu-mcp");
    // 빈 파일 → mcpServers.budu 하나.
    let v: serde_json::Value = serde_json::from_str(&antigravity_config_with_budu("", mcp).unwrap()).unwrap();
    assert_eq!(v["mcpServers"]["budu"]["command"], mcp.to_string_lossy().as_ref());
    assert_eq!(v["mcpServers"]["budu"]["env"]["BUDU_AGENT"], "antigravity");
    // 다른 서버·최상위 키·옛 env 는 그대로.
    let old = r#"{"x":1,"mcpServers":{"figma":{"serverUrl":"http://127.0.0.1:1"},"budu":{"command":"/old","env":{"K":"v"}}}}"#;
    let v: serde_json::Value = serde_json::from_str(&antigravity_config_with_budu(old, mcp).unwrap()).unwrap();
    assert_eq!(v["x"], 1);
    assert_eq!(v["mcpServers"]["figma"]["serverUrl"], "http://127.0.0.1:1");
    assert_eq!(v["mcpServers"]["budu"]["env"]["K"], "v");
    assert_eq!(v["mcpServers"]["budu"]["env"]["BUDU_AGENT"], "antigravity");
    // 옛 항목의 다른 칸(disabled 등)은 남고, 키 순서도 파일 그대로.
    let old = r#"{"zeta":0,"mcpServers":{"budu":{"command":"/old","disabled":true}},"alpha":1}"#;
    let out = antigravity_config_with_budu(old, mcp).unwrap();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["mcpServers"]["budu"]["disabled"], true);
    assert!(out.find("zeta").unwrap() < out.find("alpha").unwrap(), "키 순서를 바꾸지 않는다");
    // 깨진 JSON·이상한 모양은 덮어쓰지 않고 거절.
    assert!(antigravity_config_with_budu("{not json", mcp).is_err());
    assert!(antigravity_config_with_budu("[1,2]", mcp).is_err());
    assert!(antigravity_config_with_budu(r#"{"mcpServers":[]}"#, mcp).is_err());
}

// Codex CLI 후보: ChatGPT 앱 내장본이 들어 있고, 따로 깐 CLI(PATH 포함)보다 **뒤**다(이슈 #11).
#[cfg(unix)]
#[test]
fn codex_candidates_include_chatgpt_bundle_last() {
    let home = std::path::Path::new("/Users/someone");
    let path = std::env::join_paths(["/custom/bin"]).unwrap();
    let c = codex_candidates(Some(home), Some(path));
    let pos = |p: &str| c.iter().position(|x| x == std::path::Path::new(p)).unwrap_or_else(|| panic!("{p} 없음: {c:?}"));
    let bundled = pos("/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex");
    let user_bundled = pos("/Users/someone/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex");
    for earlier in ["/Users/someone/.local/bin/codex", "/opt/homebrew/bin/codex", "/usr/local/bin/codex", "/custom/bin/codex"] {
        assert!(pos(earlier) < bundled, "{earlier} 가 내장본보다 앞이어야 한다");
    }
    assert!(bundled < user_bundled);
    // 홈을 못 찾아도 /Applications 내장본은 후보에 있다.
    assert!(codex_candidates(None, None).iter().any(|x| x.ends_with("CodexCLI.app/Contents/MacOS/codex")));
}

// 사용자에게 보이는 명령 머리: 내장본은 따옴표 친 절대경로(터미널 PATH 에 없으니), 따로 깐 CLI 는 `codex`.
#[cfg(unix)]
#[test]
fn cli_cmd_head_quotes_bundled_codex_only() {
    let bundled = std::path::Path::new("/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex");
    assert!(is_chatgpt_bundled(bundled));
    assert_eq!(cli_cmd_head(bundled, "codex"), Some(format!("'{}'", bundled.display())));
    let npm = std::path::Path::new("/opt/homebrew/bin/codex");
    assert!(!is_chatgpt_bundled(npm));
    assert_eq!(cli_cmd_head(npm, "codex").as_deref(), Some("codex"));
}

// Claude 데스크톱 내장 Claude Code: 따로 깐 CLI·PATH 뒤, 최신 버전(숫자 정렬) 먼저, 새 모양 → 옛 모양(이슈 #11).
#[cfg(unix)]
#[test]
fn claude_candidates_include_desktop_bundle_newest_first_and_last() {
    let home = std::env::temp_dir().join(format!("budu-claude-cand-{}", std::process::id()));
    let base = home.join(CLAUDE_DESKTOP_CODE_DIR);
    for v in ["2.1.9", "2.1.334", "2.1.331"] {
        std::fs::create_dir_all(base.join(v).join("abc123/claude.app/Contents/MacOS")).unwrap();
    }
    let path = std::env::join_paths(["/custom/bin"]).unwrap();
    let c = claude_candidates(Some(&home), Some(path));
    let pos = |p: &std::path::Path| c.iter().position(|x| x == p).unwrap_or_else(|| panic!("{} 없음: {c:?}", p.display()));
    let new = |v: &str| base.join(v).join("abc123/claude.app/Contents/MacOS/claude");
    let p334 = pos(&new("2.1.334"));
    for earlier in [home.join(".local/bin/claude"), "/opt/homebrew/bin/claude".into(), "/custom/bin/claude".into()] {
        assert!(pos(&earlier) < p334, "{} 가 내장본보다 앞이어야 한다", earlier.display());
    }
    assert!(p334 < pos(&base.join("2.1.334/claude")), "같은 버전에선 새 모양이 먼저");
    assert!(pos(&base.join("2.1.334/claude")) < pos(&new("2.1.331")));
    assert!(pos(&new("2.1.331")) < pos(&new("2.1.9")), "2.1.9 는 글자 순이 아니라 숫자 순으로 뒤");
    assert!(is_app_bundled_cli(&new("2.1.334")));
    assert!(!is_app_bundled_cli(&home.join(".local/bin/claude")));
    // 형제 폴더(claude-code-vm 등)는 내장 CLI 가 아니다.
    assert!(!is_app_bundled_cli(&home.join("Library/Application Support/Claude/claude-code-vm/x/claude")));
    assert_eq!(cli_cmd_head(std::path::Path::new("/opt/homebrew/bin/claude"), "claude").as_deref(), Some("claude"));
    let _ = std::fs::remove_dir_all(&home);
}

// Windows Claude CLI 후보: .local\bin · npm · LOCALAPPDATA · PATH(.exe/.cmd) 가 내장본(Roaming/MSIX/Claude-Data)보다 앞, 확장자 없는 파일 제외.
#[test]
fn windows_claude_candidates_order_and_extensions() {
    let root = std::env::temp_dir().join(format!("budu-win-claude-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("home");
    let appdata = root.join("appdata");
    let local = root.join("local");
    let custom = root.join("custom");
    let bundled_base = appdata.join("Claude").join("claude-code");
    let msix_base = local
        .join("Packages")
        .join("Claude_pzs8sxrjxfjjc")
        .join("LocalCache")
        .join("Roaming")
        .join("Claude")
        .join("claude-code");
    let data_base = local.join("Claude-Data").join("claude_pzs8sxrjxfjjc").join("claude-code");
    for v in ["2.1.9", "2.1.334", "2.1.331"] {
        std::fs::create_dir_all(bundled_base.join(v).join("abc123")).unwrap();
    }
    std::fs::create_dir_all(msix_base.join("2.1.335").join("def456")).unwrap();
    std::fs::create_dir_all(data_base.join("2.1.336").join("ghi789")).unwrap();
    let dirs = WinDirs {
        home: Some(&home),
        appdata: Some(&appdata),
        local_appdata: Some(&local),
    };
    let c = windows_claude_candidates(&dirs, std::slice::from_ref(&custom));
    let pos = |p: &std::path::Path| c.iter().position(|x| x == p).unwrap_or_else(|| panic!("{} 없음: {c:?}", p.display()));
    let p334 = pos(&bundled_base.join("2.1.334").join("abc123").join("claude.exe"));
    for earlier in [
        home.join(".local").join("bin").join("claude.exe"),
        home.join(".local").join("bin").join("claude.cmd"),
        appdata.join("npm").join("claude.cmd"),
        local.join("Programs").join("claude").join("claude.exe"),
        local.join("pnpm").join("claude.cmd"),
        custom.join("claude.exe"),
        custom.join("claude.cmd"),
    ] {
        assert!(pos(&earlier) < p334, "{} 가 내장본보다 앞이어야 한다", earlier.display());
    }
    assert!(pos(&home.join(".local").join("bin").join("claude.exe")) < pos(&home.join(".local").join("bin").join("claude.cmd")));
    assert!(p334 < pos(&bundled_base.join("2.1.334").join("claude.exe")));
    assert!(pos(&bundled_base.join("2.1.334").join("claude.exe")) < pos(&bundled_base.join("2.1.331").join("abc123").join("claude.exe")));
    assert!(pos(&bundled_base.join("2.1.331").join("abc123").join("claude.exe")) < pos(&bundled_base.join("2.1.9").join("abc123").join("claude.exe")));
    // MSIX 및 Claude-Data 내장 경로도 탐색된다.
    assert!(pos(&custom.join("claude.cmd")) < pos(&msix_base.join("2.1.335").join("def456").join("claude.exe")));
    assert!(pos(&custom.join("claude.cmd")) < pos(&data_base.join("2.1.336").join("ghi789").join("claude.exe")));
    // npm 이 함께 만드는 확장자 없는 sh 심은 후보에 넣지 않는다.
    assert!(c.iter().all(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("exe" | "cmd"))));
    let _ = std::fs::remove_dir_all(&root);
}

// Windows Codex CLI 후보: .local\bin · npm · nvm-windows(최신 버전 먼저) · 공식 OpenAI\Codex\bin · LOCALAPPDATA · PATH(.exe/.cmd).
#[test]
fn windows_codex_candidates_order_and_extensions() {
    let root = std::env::temp_dir().join(format!("budu-win-codex-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("home");
    let appdata = root.join("appdata");
    let local = root.join("local");
    let custom = root.join("custom");
    for v in ["v18.19.0", "v22.14.0", "v9.0.0"] {
        std::fs::create_dir_all(appdata.join("nvm").join(v)).unwrap();
    }
    let dirs = WinDirs {
        home: Some(&home),
        appdata: Some(&appdata),
        local_appdata: Some(&local),
    };
    let c = windows_codex_candidates(&dirs, std::slice::from_ref(&custom));
    let pos = |p: &std::path::Path| c.iter().position(|x| x == p).unwrap_or_else(|| panic!("{} 없음: {c:?}", p.display()));
    assert!(pos(&home.join(".local").join("bin").join("codex.exe")) < pos(&appdata.join("npm").join("codex.cmd")));
    assert!(pos(&appdata.join("nvm").join("v22.14.0").join("codex.cmd")) < pos(&appdata.join("nvm").join("v18.19.0").join("codex.cmd")));
    assert!(pos(&appdata.join("nvm").join("v18.19.0").join("codex.cmd")) < pos(&appdata.join("nvm").join("v9.0.0").join("codex.cmd")));
    assert!(
        pos(&local.join("Programs").join("OpenAI").join("Codex").join("bin").join("codex.exe"))
            < pos(&custom.join("codex.cmd"))
    );
    assert!(pos(&local.join("Volta").join("bin").join("codex.exe")) < pos(&custom.join("codex.cmd")));
    assert!(c.iter().all(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("exe" | "cmd"))));
    let _ = std::fs::remove_dir_all(&root);
}

// Windows 경로 정규화 · PowerShell 인용(굽은 따옴표·JSON --%) · 명령 머리 · npm .cmd 심 파싱(JS + 네이티브 .exe).
#[test]
fn windows_quoting_paths_and_cmd_shim() {
    use std::path::Path;
    // PowerShell 작은따옴표: ' 및 유니코드 굽은 따옴표(‘ ’ ‚ ‛) 모두 이중 이스케이프, $, `, %, \ 그대로 유지.
    assert_eq!(
        ps_single_quote(r"C:\Program Files\Budu\budu-mcp.exe"),
        r"'C:\Program Files\Budu\budu-mcp.exe'"
    );
    assert_eq!(
        ps_single_quote("C:\\Users\\O'Brien\\O\u{2019}Connor\\$env\\budu-mcp.exe"),
        "'C:\\Users\\O''Brien\\O\u{2019}\u{2019}Connor\\$env\\budu-mcp.exe'"
    );
    // 공백 제거 동치 JSON + Win32 argv 내부 이스케이프 + PowerShell 5.1/7 공통 복구 명령.
    assert_eq!(
        win32_argv_escape_inner(r#"{"command":"C:\\Users\\a\\budu-mcp.exe"}"#),
        r#"{\"command\":\"C:\\Users\\a\\budu-mcp.exe\"}"#
    );
    assert_eq!(
        win32_argv_escape_inner(r#"{"trailing":"C:\\dir\\"}"#),
        r#"{\"trailing\":\"C:\\dir\\\\\"}"#
    );
    let sample_json = r#"{"command":"C:\\Program Files\\Budu\\budu-mcp.exe","env":{"PCT":"100%","U":"%USERPROFILE%"}}"#;
    let compact_sample = json_no_whitespace(sample_json);
    assert!(!compact_sample.chars().any(char::is_whitespace));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&compact_sample).unwrap(),
        serde_json::from_str::<serde_json::Value>(sample_json).unwrap()
    );
    let exe_restore = windows_claude_restore_command(Path::new(r"C:\bin\claude.exe"), None, sample_json);
    assert!(exe_restore.starts_with("$j = if (-not $PSNativeCommandArgumentPassing -or $PSNativeCommandArgumentPassing -eq 'Legacy')"));
    assert!(exe_restore.contains(r"& 'C:\bin\claude.exe' mcp add-json --scope user budu $j"));
    assert!(exe_restore.contains(&ps_single_quote(&compact_sample)));
    assert!(exe_restore.contains(&ps_single_quote(&win32_argv_escape_inner(&compact_sample))));
    let node_restore = windows_claude_restore_command(
        Path::new(r"C:\Program Files\nodejs\node.exe"),
        Some(Path::new(r"C:\Users\O'Brien\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js")),
        sample_json,
    );
    assert!(node_restore.contains(
        r"& 'C:\Program Files\nodejs\node.exe' 'C:\Users\O''Brien\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js' mcp add-json --scope user budu $j"
    ));
    // .cmd 미해석 폴백도 PS 7 Windows 모드의 .cmd legacy 전달에 맞춰 분기한다.
    let cmd_restore = windows_claude_restore_command(Path::new(r"C:\bin\claude.cmd"), None, r#"{"a":"100%"}"#);
    assert!(cmd_restore.starts_with("$j = if (-not $PSNativeCommandArgumentPassing -or $PSNativeCommandArgumentPassing -ne 'Standard')"));
    assert!(cmd_restore.contains(r"& 'C:\bin\claude.cmd' mcp add-json --scope user budu $j"));
    // Windows 명령 머리: 찾은 CLI 는 항상 & '<절대경로>' 로 실행, NodeScript 심은 & '<node>' '<script>' 로 전개.
    let cli = Path::new(r"C:\Users\O'Brien\AppData\Roaming\npm\claude.cmd");
    assert_eq!(
        windows_cli_cmd_head(cli, "claude"),
        r"& 'C:\Users\O''Brien\AppData\Roaming\npm\claude.cmd'"
    );
    assert_eq!(
        windows_cli_cmd_head_with(
            Path::new(r"C:\Program Files\nodejs\node.exe"),
            Some(Path::new(r"C:\Users\O'Brien\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js")),
            "claude",
        ),
        r"& 'C:\Program Files\nodejs\node.exe' 'C:\Users\O''Brien\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js'"
    );
    assert_eq!(windows_cli_cmd_head(Path::new(""), "claude"), "claude");
    // 경로 정규화(\\?\ · \\?\UNC\ · / → \).
    assert_eq!(normalize_windows_path(r"\\?\C:\Users\a/Budu/budu-mcp.exe"), r"C:\Users\a\Budu\budu-mcp.exe");
    assert_eq!(normalize_windows_path(r"\\?\UNC\srv\share/budu-mcp.exe"), r"\\srv\share\budu-mcp.exe");
    // npm / pnpm .cmd 심 파싱 — JS 스크립트 심 + 네이티브 .exe 심(npm판 Claude bin/claude.exe).
    let npm_shim = "@ECHO off\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\cli.js\" %*\r\n";
    assert_eq!(
        parse_npm_cmd_shim_target(npm_shim),
        Some(CmdShimTarget::NodeScript(vec![
            "node_modules".into(),
            "@anthropic-ai".into(),
            "claude-code".into(),
            "cli.js".into(),
        ]))
    );
    let old_shim = "\"%~dp0\\node.exe\"  \"%~dp0\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n";
    assert_eq!(
        parse_npm_cmd_shim_target(old_shim),
        Some(CmdShimTarget::NodeScript(vec![
            "node_modules".into(),
            "@openai".into(),
            "codex".into(),
            "bin".into(),
            "codex.js".into(),
        ]))
    );
    let native_exe_shim = "@ECHO off\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\" %*\r\n";
    assert_eq!(
        parse_npm_cmd_shim_target(native_exe_shim),
        Some(CmdShimTarget::DirectExe(vec![
            "node_modules".into(),
            "@anthropic-ai".into(),
            "claude-code".into(),
            "bin".into(),
            "claude.exe".into(),
        ]))
    );
    // 추가 node 플래그 · 경로 이탈(..) · 환경변수(%) · 다른 프로그램 뒤 .exe 는 거절해 .cmd 폴백으로 넘긴다.
    assert_eq!(parse_npm_cmd_shim_target("\"%_prog%\" --no-warnings \"%dp0%\\cli.js\" %*"), None);
    assert_eq!(parse_npm_cmd_shim_target("\"%_prog%\" \"%dp0%\\..\\evil.js\" %*"), None);
    assert_eq!(parse_npm_cmd_shim_target("\"%_prog%\" \"%dp0%\\%EVIL%\\cli.js\" %*"), None);
    assert_eq!(parse_npm_cmd_shim_target("\"%_prog%\" \"%dp0%\\tool.exe\" %*"), None);
}

#[test]
fn windows_claude_desktop_additional_layouts_fixture() {
    let root = std::env::temp_dir().join(format!("budu-win-claude-layouts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let local = root.join("Local");

    // 1) 공식 Anthropic 게시자 ID(pzs8sxrjxfjjc)를 가진 대체 MSIX 패키지 패밀리 + 비공식/유니코드 폴더 거부·무패닉
    let alt_msix = local
        .join("Packages")
        .join("ClaudePreview_pzs8sxrjxfjjc")
        .join("LocalCache")
        .join("Roaming")
        .join("Claude")
        .join("claude-code")
        .join("2.1.10");
    std::fs::create_dir_all(&alt_msix).unwrap();
    let alt_exe = alt_msix.join("claude.exe");
    std::fs::write(&alt_exe, b"stub").unwrap();

    let untrusted_pub = local
        .join("Packages")
        .join("Claude_evilpublisher99")
        .join("LocalCache")
        .join("Roaming")
        .join("Claude")
        .join("claude-code")
        .join("9.9.9");
    std::fs::create_dir_all(&untrusted_pub).unwrap();
    let untrusted_exe = untrusted_pub.join("claude.exe");
    std::fs::write(&untrusted_exe, b"stub").unwrap();
    // 멀티바이트 유니코드 디렉터리 이름이 섞여도 패닉하지 않아야 한다.
    std::fs::create_dir_all(local.join("Packages").join("테스트앱")).unwrap();

    // 2) Claude-Data 직계 claude-code 폴더
    let direct_data = local.join("Claude-Data").join("claude-code").join("2.1.20");
    std::fs::create_dir_all(&direct_data).unwrap();
    let direct_exe = direct_data.join("claude.exe");
    std::fs::write(&direct_exe, b"stub").unwrap();

    // 3) Claude-Data 중첩 Roaming\Claude\claude-code 폴더
    let nested_data = local
        .join("Claude-Data")
        .join("profile1")
        .join("Roaming")
        .join("Claude")
        .join("claude-code")
        .join("2.1.15");
    std::fs::create_dir_all(&nested_data).unwrap();
    let nested_exe = nested_data.join("claude.exe");
    std::fs::write(&nested_exe, b"stub").unwrap();

    let dirs = WinDirs {
        home: None,
        appdata: None,
        local_appdata: Some(&local),
    };
    let cands = windows_claude_candidates(&dirs, &[]);
    assert!(cands.contains(&alt_exe), "공식 게시자 대체 MSIX 후보 누락");
    assert!(!cands.contains(&untrusted_exe), "다른 게시자 MSIX 는 거절되어야 한다");
    assert!(cands.contains(&direct_exe), "Claude-Data 직계 claude-code 후보 누락");
    assert!(cands.contains(&nested_exe), "Claude-Data 중첩 후보 누락");

    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(windows)]
#[test]
fn windows_trusted_exe_and_output_within() {
    let dir = std::env::temp_dir().join(format!("budu-win-exec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("tool.exe");
    let cmd = dir.join("tool.cmd");
    let shim = dir.join("tool");
    std::fs::write(&exe, b"stub").unwrap();
    std::fs::write(&cmd, b"@echo off\r\n").unwrap();
    std::fs::write(&shim, b"#!/bin/sh\n").unwrap();
    assert!(is_trusted_executable(&exe));
    assert!(is_trusted_executable(&cmd));
    assert!(!is_trusted_executable(&shim));

    // Everyone(*S-1-1-0)에게 쓰기 권한이 열려 있는 실행 파일·디렉터리는 NTFS DACL 검사에서 거절해야 한다.
    let icacls = std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("icacls.exe"))
        .unwrap_or_else(|| PathBuf::from("icacls.exe"));
    let unsafe_exe = dir.join("world_writable.exe");
    std::fs::write(&unsafe_exe, b"stub").unwrap();
    assert!(is_trusted_executable(&unsafe_exe));
    let grant_file = Command::new(&icacls)
        .arg(&unsafe_exe)
        .args(["/grant", "*S-1-1-0:(W)"])
        .status()
        .expect("icacls should run");
    assert!(grant_file.success());
    assert!(
        !is_trusted_executable(&unsafe_exe),
        "Everyone 쓰기 허용 파일은 거절되어야 한다"
    );
    let unsafe_dir = dir.join("world_dir");
    std::fs::create_dir_all(&unsafe_dir).unwrap();
    let in_unsafe_dir = unsafe_dir.join("inner.exe");
    std::fs::write(&in_unsafe_dir, b"stub").unwrap();
    let grant_dir = Command::new(&icacls)
        .arg(&unsafe_dir)
        .args(["/grant", "*S-1-1-0:(W)"])
        .status()
        .expect("icacls should run");
    assert!(grant_dir.success());
    assert!(
        !is_trusted_executable(&in_unsafe_dir),
        "Everyone 쓰기 허용 부모 폴더 안 실행 파일은 거절되어야 한다"
    );
    // .cmd 심이 비신뢰 스크립트를 가리키면 심 자체도 거절되어야 한다(원본 .cmd 폴백 차단).
    let bad_script_dir = dir.join("node_modules").join("bad");
    std::fs::create_dir_all(&bad_script_dir).unwrap();
    let bad_script = bad_script_dir.join("cli.js");
    std::fs::write(&bad_script, b"console.log(1);\n").unwrap();
    assert!(Command::new(&icacls)
        .arg(&bad_script)
        .args(["/grant", "*S-1-1-0:(W)"])
        .status()
        .expect("icacls should run")
        .success());
    let bad_shim = dir.join("bad_claude.cmd");
    std::fs::write(
        &bad_shim,
        "@ECHO off\r\n\"%_prog%\" \"%dp0%\\node_modules\\bad\\cli.js\" %*\r\n",
    )
    .unwrap();
    assert!(
        !is_trusted_executable(&bad_shim),
        "비신뢰 스크립트를 가리키는 .cmd 심은 거절되어야 한다"
    );
    assert_eq!(format_claude_restore_command(&bad_shim, r#"{"a":1}"#), None);

    // PowerShell 5.1(powershell.exe)과 PS 7(pwsh.exe)에서 실제 복구 명령 패턴이 JSON 을 동치 값으로 전달하는지 확인.
    let probe_json = r#"{"command":"C:\\Program Files\\Budu\\budu-mcp.exe","env":{"PCT":"100%","U":"%USERPROFILE%","T":"C:\\dir\\"}}"#;
    let compact_probe = json_no_whitespace(probe_json);
    let ps_snippet = format!(
        "$j = if (-not $PSNativeCommandArgumentPassing -or $PSNativeCommandArgumentPassing -eq 'Legacy') {{ {} }} else {{ {} }}; & node -e 'process.stdout.write(process.argv[1])' $j",
        ps_single_quote(&win32_argv_escape_inner(&compact_probe)),
        ps_single_quote(&compact_probe),
    );
    let want_val: serde_json::Value = serde_json::from_str(probe_json).unwrap();
    for shell in ["powershell.exe", "pwsh.exe"] {
        let mut c = Command::new(shell);
        c.args(["-NoProfile", "-Command", &ps_snippet]);
        if let Ok(out) = output_within(c, 15) {
            assert!(out.status.success(), "{shell} failed: {}", String::from_utf8_lossy(&out.stderr));
            let got_str = String::from_utf8_lossy(&out.stdout);
            assert_eq!(got_str, compact_probe, "{shell} JSON 원문 전달 불일치");
            let got_val: serde_json::Value = serde_json::from_str(&got_str).expect("valid JSON");
            assert_eq!(got_val, want_val, "{shell} JSON 파싱 결과 불일치");
        }
    }

    let mut quick = Command::new("cmd.exe");
    quick.args(["/D", "/C", "echo", "budu-ok"]);
    let out = output_within(quick, 5).expect("quick cmd should succeed");
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("budu-ok"));

    // 부모(cmd.exe)가 손자(ping)를 띄우고 먼저 종료돼도 Job Object 가 손자까지 종료해 파일 잠금이 풀려야 한다.
    // /C 인자에 큰따옴표를 섞지 않도록 current_dir + 상대 파일명(orphan.lock)으로 리다이렉션한다.
    let marker = dir.join("orphan.lock");
    let mut orphan = Command::new("cmd.exe");
    orphan
        .current_dir(&dir)
        .args(["/D", "/C", "start /B ping -n 30 127.0.0.1 > orphan.lock & exit /B 0"]);
    let err = output_within(orphan, 1).expect_err("orphan grandchild should time out");
    assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
    assert!(marker.exists(), "손자 프로세스가 orphan.lock 을 생성했어야 한다");
    let mut released = false;
    for _ in 0..20 {
        if std::fs::remove_file(&marker).is_ok() {
            released = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(released, "Job Object 종료 뒤 손자 프로세스의 파일 잠금이 풀려야 한다");

    let _ = std::fs::remove_dir_all(&dir);
}

// 연결 대행하는 AI 목록은 에이전트 키 이름 허용 목록(`AGENTS`)과 같아야 한다 — 한쪽에만 더하면
// 등록은 되는데 키가 거절되거나, 키는 있는데 연결 버튼이 없다.
#[test]
fn clients_match_agent_names() {
    let ids: Vec<&str> = CLIENTS.iter().map(|c| c.id()).collect();
    assert_eq!(ids, crate::agent_shared::AGENTS.to_vec());
}

#[test]
fn client_ids_are_unique() {
    let mut ids: Vec<&str> = CLIENTS.iter().map(|c| c.id()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), CLIENTS.len());
}

#[test]
fn client_lookup_by_id() {
    for id in crate::agent_shared::AGENTS {
        assert_eq!(client(id).map(|c| c.id()), Some(*id));
    }
    assert!(client("gemini-cli").is_none());
}
