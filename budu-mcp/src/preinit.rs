// `initialize` 앞에 오는 비표준 요청을 넘기는 얇은 앞단 (이슈 #10).
//
// Antigravity(Gemini.app)의 MCP 클라이언트는 `initialize` 보다 먼저 `server/discover` 를 보낸다.
// `rmcp 0.16` 은 첫 메시지가 `initialize` 가 아니면 `ExpectedInitializeRequest` 로 즉시 끝나고,
// 프로세스가 닫히니 뒤이어 오는 `initialize` 는 EOF 를 만난다 — 연결 실패.
//
// 그래서 rmcp 에 stdin 을 넘기기 **전에** 한 줄씩 읽는다:
//   - `method` 가 있고 `initialize` 가 아닌 **요청**(`id` 가 문자열·숫자) → `-32601 Method not found` 로 답하고 다음 줄.
//     `ping` 만은 MCP 수명주기 규격이 initialize 전에도 허용하므로 빈 결과(`{}`)로 답한다.
//   - 같은 조건의 **알림**(`id` 없음) → 버린다(JSON-RPC 는 알림에 답하지 않는다).
//   - 그 밖의 모든 줄(`initialize`, JSON 이 아닌 줄, 배치 배열, 응답 객체, id 가 문자열·숫자가 아닌 요청)
//     → **그 줄부터** rmcp 에 그대로 넘긴다(initialize 가 아니면 rmcp 가 연결을 끝낸다 — 판정은 #10 이전과 같다.
//     프로세스가 바로 끝나는 것은 `main` 이 런타임을 기다리지 않고 내리기 때문이다 — 그 머리 주석).
//     판단이 안 서는 줄을 여기서 삼키지 않는다 — 원래 동작(rmcp 가 판정)을 바꾸지 않기 위해서다.
//
// 넘길 때는 읽어 둔 그 줄 + 버퍼에 남은 바이트 + 나머지 stdin 을 이어 붙인 리더를 준다
// (`BufReader` 를 통째로 이어 붙이므로 미리 읽혀 버퍼에 있던 다음 메시지도 잃지 않는다).
//
// 두 번째 구간 — `initialize` 응답 뒤 `notifications/initialized` 전 (`bridge_initialized`):
// rmcp 는 initialize 에 답한 뒤 **바로 다음 메시지**가 `notifications/initialized` 가 아니면
// `ExpectedInitializedNotification` 으로 또 끝난다. 그 틈에 `server/discover`·`ping`·`tools/list` 가 먼저 오면
// 같은 증상이 난다. 그래서 initialized 보다 다른 메시지가 먼저 오면 **initialized 를 우리가 먼저 끼워 넣고**
// 그 메시지를 넘긴다 — rmcp 는 정상 상태로 들어가 그 요청에 평소대로 답한다(모르는 메서드면 rmcp 가 오류로 답한다).
// 나중에 진짜 initialized 가 오면 한 번 버린다(두 번 받지 않게). 이 구간은 stdout 에 아무것도 안 쓴다 —
// 쓰는 건 rmcp 하나뿐이라 응답이 섞일 일이 없다.

use serde_json::{json, Value};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// 한 줄을 어떻게 다룰지.
#[derive(Debug, PartialEq)]
enum Line {
    /// 비표준 요청 — 이 응답을 쓰고 계속 읽는다.
    Reply(Value),
    /// 빈 줄이나 비표준 알림 — 조용히 넘긴다.
    Skip,
    /// 여기서부터 rmcp 몫.
    HandOff,
}

fn classify(line: &[u8]) -> Line {
    if line.iter().all(u8::is_ascii_whitespace) {
        return Line::Skip;
    }
    let Ok(Value::Object(msg)) = serde_json::from_slice::<Value>(line) else {
        return Line::HandOff;
    };
    match msg.get("method").and_then(Value::as_str) {
        None | Some("initialize") => Line::HandOff,
        Some(method) => match msg.get("id") {
            // `"id": null` 도 요청 꼴이 아니다 — 답할 id 가 없으니 알림처럼 버린다.
            None | Some(Value::Null) => Line::Skip,
            // JSON-RPC 2.0 의 id 는 문자열·숫자뿐 — 그 밖의 꼴은 rmcp 에 넘긴다. rmcp 는 해석을 못 해
            // 연결을 끝낸다(#10 이전과 같은 판정). 규격 밖 입력이라 여기서 살려 두지 않는다.
            Some(id) if !(id.is_string() || id.is_number()) => Line::HandOff,
            Some(id) if method == "ping" => Line::Reply(json!({ "jsonrpc": "2.0", "id": id, "result": {} })),
            Some(id) => Line::Reply(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") },
            })),
        },
    }
}

/// `initialize`(또는 rmcp 가 판정해야 할 줄)가 올 때까지 앞단을 돌린다.
///
/// 돌려주는 리더는 그 줄부터 시작한다. 그 전에 EOF 면 빈 리더가 되고, rmcp 가 평소처럼
/// 「연결이 닫혔다」로 끝낸다.
pub async fn skip_pre_initialize<R, W>(
    mut reader: R,
    writer: &mut W,
) -> std::io::Result<impl AsyncRead + Unpin>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line).await? == 0 {
            break; // EOF — 넘길 것 없음
        }
        match classify(&line) {
            Line::Reply(v) => {
                let mut out = serde_json::to_vec(&v)?;
                out.push(b'\n');
                writer.write_all(&out).await?;
                writer.flush().await?;
            }
            Line::Skip => {}
            Line::HandOff => break,
        }
    }
    Ok(std::io::Cursor::new(line).chain(reader))
}

const INITIALIZED: &[u8] = b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n";

/// 이 줄이 JSON-RPC 메시지라면 그 `method` (요청·알림). 응답·JSON 아님·배열이면 None.
fn method_of(line: &[u8]) -> Option<String> {
    match serde_json::from_slice::<Value>(line) {
        Ok(Value::Object(m)) => m.get("method").and_then(Value::as_str).map(str::to_owned),
        _ => None,
    }
}

/// `skip_pre_initialize` 가 돌려준 리더(첫 줄 = initialize)를 받아, initialize 와 initialized 사이의
/// 틈을 메운 리더를 돌려준다(파일 머리 «두 번째 구간»). 판정이 끝나면 나머지는 바이트 그대로 흘린다.
pub fn bridge_initialized<R>(reader: R) -> impl AsyncRead + Unpin + Send + 'static
where
    R: AsyncRead + Unpin + Send + 'static,
{
    let (tx, rx) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        let mut reader = tokio::io::BufReader::new(reader);
        let mut tx = tx;
        // rmcp 가 먼저 끝나 파이프가 닫힌 것(BrokenPipe)은 정상. 그 밖의 오류(stdin 읽기 실패 등)는 한 줄 남긴다 —
        // 조용히 EOF 처럼 보이면 끊긴 이유를 못 찾는다.
        if let Err(e) = bridge(&mut reader, &mut tx).await {
            if e.kind() != std::io::ErrorKind::BrokenPipe {
                eprintln!("budu-mcp: stdin 앞단 오류: {e}");
            }
        }
        // 여기서 tx 가 떨어지면 rmcp 가 EOF 를 본다 — stdin 이 닫힌 것과 같다.
    });
    rx
}

async fn bridge<R, W>(reader: &mut R, out: &mut W) -> std::io::Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut line = Vec::new();
    // 1) 첫 줄(initialize, 또는 rmcp 가 끝낼 줄)은 그대로.
    if reader.read_until(b'\n', &mut line).await? == 0 {
        return Ok(());
    }
    out.write_all(&line).await?;
    // 2) initialized 를 기다리는 틈.
    let mut injected = false;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line).await? == 0 {
            return Ok(());
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue; // 이 틈에서만: 빈 줄은 rmcp 가 파싱 오류로 끊으니 넘기지 않는다(이후 구간은 원래대로 넘긴다)
        }
        match method_of(&line).as_deref() {
            Some("notifications/initialized") => {
                out.write_all(&line).await?;
                break;
            }
            // 다른 요청·알림이 먼저 왔다 — initialized 를 끼우고 넘긴다.
            Some(_) => {
                out.write_all(INITIALIZED).await?;
                out.write_all(&line).await?;
                injected = true;
                break;
            }
            // 응답·JSON 아님 등은 판정을 rmcp 에 맡긴다(원래 동작).
            None => {
                out.write_all(&line).await?;
                break;
            }
        }
    }
    // 3) 끼워 넣었다면 뒤늦게 오는 진짜 initialized 는 한 번 버린다.
    if injected {
        loop {
            line.clear();
            if reader.read_until(b'\n', &mut line).await? == 0 {
                return Ok(());
            }
            if method_of(&line).as_deref() == Some("notifications/initialized") {
                break;
            }
            out.write_all(&line).await?;
        }
    }
    // 4) 나머지는 바이트 그대로.
    tokio::io::copy_buf(reader, out).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::BufReader;

    async fn run(input: &str) -> (String, String) {
        let mut out = Vec::new();
        let mut rest = skip_pre_initialize(BufReader::new(input.as_bytes()), &mut out)
            .await
            .unwrap();
        let mut tail = String::new();
        rest.read_to_string(&mut tail).await.unwrap();
        (String::from_utf8(out).unwrap(), tail)
    }

    const INIT: &str = r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{}}"#;

    #[tokio::test]
    async fn discover_gets_method_not_found_then_initialize_passes_through() {
        let input = format!(
            "{}\n{INIT}\n{}\n",
            r#"{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
        );
        let (out, tail) = run(&input).await;
        let reply: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(reply["id"], 1);
        assert_eq!(reply["error"]["code"], -32601);
        assert_eq!(out.lines().count(), 1);
        // initialize 부터 뒤의 줄까지 바이트 그대로.
        assert_eq!(tail, input.split_once('\n').unwrap().1);
    }

    #[tokio::test]
    async fn initialize_first_is_untouched() {
        let input = format!("{INIT}\n");
        let (out, tail) = run(&input).await;
        assert!(out.is_empty());
        assert_eq!(tail, input);
    }

    #[tokio::test]
    async fn notifications_and_blank_lines_are_dropped_silently() {
        let input = format!(
            "\n{}\n{}\n{INIT}\n",
            r#"{"jsonrpc":"2.0","method":"server/ping"}"#,
            r#"{"jsonrpc":"2.0","id":null,"method":"x"}"#
        );
        let (out, tail) = run(&input).await;
        assert!(out.is_empty());
        assert_eq!(tail, format!("{INIT}\n"));
    }

    #[tokio::test]
    async fn string_ids_are_echoed() {
        let input = format!("{}\n{INIT}\n", r#"{"jsonrpc":"2.0","id":"a","method":"foo"}"#);
        let (out, _) = run(&input).await;
        let reply: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(reply["id"], "a");
    }

    /// 판단이 안 서는 줄은 삼키지 않는다 — rmcp 가 원래대로 판정하게 그 줄부터 넘긴다.
    #[tokio::test]
    async fn unknown_shapes_are_handed_off_not_swallowed() {
        for first in [
            "not json",
            "[1,2]",
            r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
            r#"{"jsonrpc":"2.0","id":true,"method":"foo"}"#,
        ] {
            let input = format!("{first}\n{INIT}\n");
            let (out, tail) = run(&input).await;
            assert!(out.is_empty(), "{first}");
            assert_eq!(tail, input, "{first}");
        }
    }

    #[tokio::test]
    async fn ping_before_initialize_gets_empty_result() {
        let input = format!("{}\n{INIT}\n", r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#);
        let (out, _) = run(&input).await;
        let reply: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(reply["id"], 7);
        assert_eq!(reply["result"], serde_json::json!({}));
        assert!(reply.get("error").is_none());
    }

    async fn bridged(input: &str) -> String {
        let mut r = bridge_initialized(std::io::Cursor::new(input.as_bytes().to_vec()));
        let mut out = String::new();
        r.read_to_string(&mut out).await.unwrap();
        out
    }

    const INITIALIZED_LINE: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;

    #[tokio::test]
    async fn bridge_passes_normal_handshake_untouched() {
        let input = format!("{INIT}\n{INITIALIZED_LINE}\n{}\n", r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#);
        assert_eq!(bridged(&input).await, input);
    }

    #[tokio::test]
    async fn bridge_injects_initialized_before_early_request_and_drops_late_one() {
        let discover = r#"{"jsonrpc":"2.0","id":3,"method":"server/discover","params":{}}"#;
        let list = r#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#;
        let input = format!("{INIT}\n{discover}\n{list}\n{INITIALIZED_LINE}\n{list}\n");
        let want = format!("{INIT}\n{}{discover}\n{list}\n{list}\n", std::str::from_utf8(INITIALIZED).unwrap());
        assert_eq!(bridged(&input).await, want);
    }

    #[tokio::test]
    async fn bridge_drops_only_the_first_late_initialized() {
        let ping = r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#;
        let input = format!("{INIT}\n{ping}\n{INITIALIZED_LINE}\n{INITIALIZED_LINE}\n");
        let out = bridged(&input).await;
        // 끼운 것 1 + 뒤늦은 진짜 1(버림) + 그다음 것 1(그대로) = 넘긴 것 2. 첫 늦은 것만 버린다.
        assert_eq!(out.matches("notifications/initialized").count(), 2);
        assert!(out.starts_with(&format!("{INIT}\n{}{ping}\n", std::str::from_utf8(INITIALIZED).unwrap())));
    }

    #[tokio::test]
    async fn bridge_eof_mid_way_is_clean() {
        assert_eq!(bridged(&format!("{INIT}\n")).await, format!("{INIT}\n"));
        assert_eq!(bridged("").await, "");
    }

    #[tokio::test]
    async fn eof_before_initialize_yields_empty_reader() {
        let input = format!("{}\n", r#"{"jsonrpc":"2.0","id":1,"method":"server/discover"}"#);
        let (out, tail) = run(&input).await;
        assert_eq!(out.lines().count(), 1);
        assert!(tail.is_empty());
    }
}
