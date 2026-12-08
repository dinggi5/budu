// 실제 `budu-mcp` 바이너리로 stdio 핸드셰이크를 끝과 끝으로 본다 (이슈 #10).
//
// Antigravity 순서: `server/discover`(비표준) → `initialize`. `-32601` 을 받고 `initialize` 가 정상 응답해야 한다.
// 대조군으로 Claude Code·Codex 순서(`initialize` 가 첫 줄)도 그대로 되는지 본다.
//
// HOME 을 빈 임시 폴더로 바꿔 돌린다 — 하트비트·생존 파일이 사용자의 ~/.budu 에 쓰이지 않게.
// Windows 릴리스 프로필에서는 보안상 HOME 환경변수 우회를 비활성화하므로, 실제 사용자 폴더를
// 건드리지 않도록 Windows 비디버그 프로필에서는 이 통합 테스트를 컴파일하지 않는다.
#![cfg(not(all(windows, not(debug_assertions))))]

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const DISCOVER: &str = r#"{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{}}"#;
const INIT: &str = r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}"#;
const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;

/// 줄들을 보내고, 응답 `want` 줄을 받은 뒤 stdin 을 닫는다. 받은 응답들을 돌려준다.
fn exchange(name: &str, lines: &[&str], want: usize) -> Vec<Value> {
    let home = std::env::temp_dir().join(format!("budu-mcp-handshake-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_budu-mcp"))
        .env("HOME", &home)
        .env_remove("BUDU_AGENT")
        .env_remove("BUDU_CHAIN_ID")
        .env_remove("BUDU_LANG")
        .env_remove("BUDU_DOWNLOAD_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    let mut stdin = child.stdin.take().unwrap();
    for l in lines {
        writeln!(stdin, "{l}").unwrap();
    }
    stdin.flush().unwrap();

    let mut got = Vec::new();
    while got.len() < want {
        let line = rx
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|_| panic!("{name}: 응답 {}/{want} 에서 멈췄다 — 받은 것 {got:?}", got.len()));
        got.push(serde_json::from_str::<Value>(&line).unwrap());
    }
    drop(stdin); // EOF → 서버가 정상 종료
    // EOF 에서 안 끝나는 회귀가 생겨도 테스트가 영원히 멈추지 않게 — 10초 안에 안 끝나면 죽이고 실패.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let exited = loop {
        if child.try_wait().unwrap().is_some() {
            break true;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            break false;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = std::fs::remove_dir_all(&home);
    assert!(exited, "{name}: stdin 을 닫았는데 10초 안에 끝나지 않았다");
    got
}

#[test]
fn discover_before_initialize_gets_minus_32601_then_handshake_succeeds() {
    let got = exchange("discover", &[DISCOVER, INIT, INITIALIZED], 2);
    assert_eq!(got[0]["id"], 1);
    assert_eq!(got[0]["error"]["code"], -32601);
    assert_eq!(got[1]["id"], 2);
    assert_eq!(got[1]["result"]["serverInfo"]["name"], "budu");
}

#[test]
fn initialize_first_still_works() {
    let got = exchange("plain", &[INIT, INITIALIZED], 1);
    assert_eq!(got[0]["id"], 2);
    assert_eq!(got[0]["result"]["serverInfo"]["name"], "budu");
}

/// initialize 응답과 initialized 사이에 요청이 먼저 와도 끊기지 않는다 — 앞단이 initialized 를 끼운다.
/// (rmcp 는 initialize 다음 메시지가 initialized 가 아니면 끝난다.)
#[test]
fn request_before_initialized_notification_is_served() {
    let list = r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#;
    let got = exchange("early", &[DISCOVER, INIT, list, INITIALIZED], 3);
    assert_eq!(got[0]["error"]["code"], -32601);
    assert_eq!(got[1]["id"], 2);
    assert_eq!(got[2]["id"], 3);
    let tools = got[2]["result"]["tools"].as_array().expect("tools/list 결과");
    assert!(tools.iter().any(|t| t["name"] == "get_balances"));
}

/// 같은 틈의 비표준 요청(server/discover 재시도)은 rmcp 가 오류로 답하고 연결은 산다.
#[test]
fn discover_again_after_initialize_gets_error_and_connection_lives() {
    let again = r#"{"jsonrpc":"2.0","id":3,"method":"server/discover","params":{}}"#;
    let ping = r#"{"jsonrpc":"2.0","id":4,"method":"ping"}"#;
    let got = exchange("again", &[INIT, again, INITIALIZED, ping], 3);
    assert_eq!(got[0]["id"], 2);
    // initialize 뒤 요청들은 rmcp 가 동시에 처리해 응답 순서가 바뀔 수 있다 — id 로 찾는다.
    let by_id = |id: i64| got.iter().find(|v| v["id"] == id).unwrap_or_else(|| panic!("id {id} 응답 없음: {got:?}"));
    assert!(by_id(3).get("error").is_some(), "{:?}", by_id(3));
    assert!(by_id(4).get("result").is_some(), "{:?}", by_id(4));
}

/// rmcp 가 stdin EOF 가 아닌 이유로 끝나면 **stdin 이 열려 있어도** 프로세스가 끝나야 한다.
/// (앞단 태스크의 블로킹 stdin read 가 런타임 종료를 붙잡으면 클라이언트가 매달린다.)
#[test]
fn exits_on_bad_input_even_while_stdin_stays_open() {
    // 종료 코드도 고정한다: 초기화 실패 = 1(Err), 연결 뒤 rmcp 가 닫음 = 0(Ok).
    for (name, lines, want_code) in [
        ("bad-first", vec!["not json"], 1),
        ("bad-later", vec![INIT, INITIALIZED, "not json"], 0),
    ] {
        let home = std::env::temp_dir().join(format!("budu-mcp-exit-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_budu-mcp"))
            .env("HOME", &home)
            .env_remove("BUDU_AGENT")
            .env_remove("BUDU_CHAIN_ID")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        for l in &lines {
            writeln!(stdin, "{l}").unwrap();
        }
        stdin.flush().unwrap();
        // stdin 은 일부러 쥐고 있는다(닫지 않는다).
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(st) = child.try_wait().unwrap() {
                break Some(st);
            }
            if std::time::Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        drop(stdin);
        let _ = std::fs::remove_dir_all(&home);
        let status = status.unwrap_or_else(|| panic!("{name}: stdin 이 열린 채로 10초 안에 끝나지 않았다"));
        assert_eq!(status.code(), Some(want_code), "{name}: 종료 코드");
    }
}
