// Budu MCP 어댑터.
//
// AI 에이전트(Claude Code 등)가 stdio MCP로 로컬 지갑을 다룬다.
// 읽기 도구 3개 — 비번 불필요, 읽기 전용:
//   - get_wallet_status : 지갑 상태 + 주소
//   - get_balances      : SOL(수수료) + USDC(결제) 잔액 (솔라나)
//   - get_history       : 최근 거래 내역
// 결제 도구 1개 — 사람 승인 필요:
//   - x402_fetch        : x402 유료 리소스를 가져온다. 402 → 서명 승인 → 재요청.
//
// 핵심 보안: 비번은 절대 MCP/채팅에 노출되지 않는다. MCP는 결제를 "요청"만 하고, 서명·전송은
// GUI 앱이 사람 승인을 받아 수행한다(파일 기반 IPC). 한도·긴급잠금도 GUI가 강제한다.

use budu_mcp::payment;
use rmcp::ServiceExt;

mod server;

/// 런타임을 직접 만들고, 끝나면 **기다리지 않고** 내린다.
///
/// 앞단(`preinit::bridge_initialized`)은 stdin 을 미리 읽는 태스크를 둔다. `tokio::io::stdin` 은 취소할 수 없는
/// 블로킹 read 라, rmcp 가 stdin EOF 가 아닌 이유(나쁜 줄·init 실패·태스크 오류)로 끝나도 그 read 가 걸려 있다.
/// `#[tokio::main]` 처럼 런타임을 그냥 drop 하면 그 스레드를 무기한 기다려 프로세스가 안 끝나고, 클라이언트는
/// stdout EOF 를 못 봐 매달린다. 그래서 `shutdown_background` 뒤 바로 종료한다.
fn main() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio 런타임");
    let result = rt.block_on(run());
    rt.shutdown_background();
    match result {
        Ok(()) => std::process::exit(0),
        Err(e) => {
            // `anyhow::Result` 를 main 이 돌려줄 때와 같은 꼴.
            eprintln!("Error: {e:?}");
            std::process::exit(1);
        }
    }
}

async fn run() -> anyhow::Result<()> {
    // `initialize` 앞의 비표준 요청(Antigravity 의 `server/discover`)에 -32601 로 답하고 넘긴다 —
    // rmcp 는 첫 메시지가 initialize 가 아니면 바로 끝나 버린다(이슈 #10, `preinit.rs` 머리).
    let mut stdout = tokio::io::stdout();
    let stdin = budu_mcp::preinit::skip_pre_initialize(
        tokio::io::BufReader::new(tokio::io::stdin()),
        &mut stdout,
    )
    .await?;
    // initialize 응답과 initialized 사이에 다른 요청이 먼저 와도 끊기지 않게(같은 파일 «두 번째 구간»).
    let stdin = budu_mcp::preinit::bridge_initialized(stdin);
    let service = server::WalletServer::new().serve((stdin, stdout)).await?;

    // 연결한 AI 클라이언트 이름(예: "claude-code")을 알아내, GUI가 "연결됨" 배지를 띄울 수
    // 있게 주기적으로 생존 하트비트를 쓴다. 종료 시엔 지워서 GUI가 즉시 "연결 안 됨"으로 본다.
    let client = service
        .peer_info()
        .map(|i| i.client_info.name.clone())
        .unwrap_or_default();
    let beat = tokio::spawn(async move {
        loop {
            let _ = payment::write_mcp_heartbeat(&client);
            budu_mcp::agent::write_alive(&client);
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
    });

    service.waiting().await?;
    beat.abort();
    // 끝나기를 기다린 뒤 지운다 — 다른 워커에서 쓰던 중이면 지운 뒤 다시 써져 «연결됨» 이 남거나,
    // 바로 뒤 `process::exit` 가 쓰기 도중에 끊는다.
    let _ = beat.await;
    payment::clear_mcp_heartbeat();
    budu_mcp::agent::clear_alive();
    Ok(())
}
