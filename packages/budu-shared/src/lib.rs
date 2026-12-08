// 부두 공유 규칙 — 앱(src-tauri)과 MCP(budu-mcp)가 이 크레이트 하나를 같이 쓴다.
// 두 쪽이 같은 파일을 다르게 읽으면 돈이 딴 체인·딴 계정으로 가므로 정본을 여기 하나만 둔다.
// 여기 두는 것의 조건: 두 크레이트 어느 쪽의 모듈도 참조하지 않는다(i18n 문구·체인 상수 묶음은 각자 가진다).

/// ~/.budu 파일 해석 규칙(체인·RPC·계정·한도 금액·내역 형식·결제 시도 기록 등).
pub mod policy;
/// 에이전트 키·위임장·영수증.
pub mod agent_shared;
/// 비즈니스 데이터 암호화 첨부(SHA-256 해시 · X25519 + HKDF-SHA256 + AES-256-GCM).
pub mod biz_memo;
/// 솔라나 주소·ATA·잔액 RPC.
pub mod solana;
/// OS 별 공통 저수준 헬퍼(디렉터리 동기화·로케일).
pub mod platform;

pub use platform::{replace_file_durable, sync_dir};
