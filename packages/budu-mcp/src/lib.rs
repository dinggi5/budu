// Budu MCP 어댑터 — 라이브러리 표면.
//
// 모듈을 lib 으로 노출해 바이너리(main.rs)와 통합 테스트(tests/)가 함께 쓴다.
// 지갑 비밀(니모닉/지갑 키)은 어느 모듈도 다루지 않는다 — 파일 읽기 + RPC + HTTP 만.
// 다루는 키는 하나, 이 AI 클라이언트의 **에이전트 키**(`agent.rs`) — 요청·영수증에 서명할 뿐 돈을 못 옮긴다.

pub mod agent;
pub mod chain;
pub mod fetch;
pub mod flow;
pub mod i18n;
/// 한도·자율 결제·긴급 잠금을 AI 에게 읽기 전용으로(정본은 앱).
pub mod limits;
pub mod payment;
/// `initialize` 앞 비표준 요청 처리(이슈 #10).
pub mod preinit;
pub mod saving;
/// ~/.budu 파일 해석 규칙의 정본 — GUI(src-tauri)와 **같은 소스 파일**을 컴파일한다.
/// 크레이트가 아니라 `#[path]` 모듈이라 Cargo 의존성은 그대로 0 이다. 자세한 조건은 파일 머리.
#[path = "../../shared/policy.rs"]
pub mod policy;
/// 에이전트 키·위임장·영수증 — GUI 와 **같은 소스 파일**(`shared/agent.rs` 머리).
#[path = "../../shared/agent.rs"]
pub mod agent_shared;
/// 솔라나 주소·ATA·잔액 RPC — GUI 와 **같은 소스 파일**. 조건은 파일 머리.
#[path = "../../shared/solana.rs"]
pub mod solana;
pub mod wallet;
pub mod x402;
