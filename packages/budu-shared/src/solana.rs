// 솔라나 공용 코드 — GUI(src-tauri)와 MCP(budu-mcp)가 같이 쓴다. 여기는 RPC 를 부른다(reqwest 0.12).
// 두 크레이트 어느 쪽 모듈도 참조하지 않는다 — i18n 문구는 각 크레이트가 `BalanceError` 를 받아 붙인다.
//
// 담는 것: 주소(base58) · ATA(PDA) 계산 · 잔액 JSON-RPC · 단위 문자열. 키·서명은 없다(키는 GUI 만 — keys.rs).
// 메시지 직렬화·명령은 GUI 쪽에서 손으로 짠다.

// ── 프로그램 · 민트 · 클러스터 ─────────────────────────────────────────────────────────────────

/// 기존 SPL Token 프로그램.
pub const TOKEN_PROGRAM_ID: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
/// Token-2022 (Token Extensions) 프로그램 — PYUSD · USDG 등.
pub const TOKEN_2022_PROGRAM_ID: &str = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb";
/// Associated Token Account 프로그램.
pub const ASSOCIATED_TOKEN_PROGRAM_ID: &str = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL";

/// Circle USDC 민트 (6 decimals). 출처: x402 svm 스펙·Circle 문서.
pub const USDC_MINT_MAINNET: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
pub const USDC_MINT_DEVNET: &str = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";

/// `getGenesisHash` 전체 값. 지정 RPC 가 고른 클러스터에 붙어 있는지 이걸로 본다.
///
pub const GENESIS_MAINNET: &str = "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d";
pub const GENESIS_DEVNET: &str = "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG";

/// 잔액을 읽는 commitment. 정산 확정은 따로 정한다.
const COMMITMENT: &str = "confirmed";

mod address;
mod owned;
mod rpc;
mod simulate;
mod tokens;
pub use address::*;
pub use owned::*;
pub use rpc::*;
pub use simulate::*;
pub use tokens::*;

/// 64바이트 ed25519 서명의 base58 꼴인가 — 판매자가 준 정산 tx id 를 탐색기 링크로 만들어도 되는지.
pub fn is_signature(s: &str) -> bool {
    !s.is_empty() && s.len() <= 88 && bs58::decode(s).into_vec().map(|v| v.len() == 64).unwrap_or(false)
}

/// 사람이 보는 클러스터 이름 (WrongCluster 문구용). 모르는 해시는 None.
pub fn cluster_name_of(genesis: &str) -> Option<&'static str> {
    match genesis {
        GENESIS_MAINNET => Some("mainnet-beta"),
        GENESIS_DEVNET => Some("devnet"),
        "4uhcVJyU9pJkvQyS88uRDiswHXSCkY3zQawwpjk2NsNY" => Some("testnet"),
        _ => None,
    }
}

/// `getEpochInfo(finalized)` 한 응답에서 `(blockHeight, absoluteSlot)` 을 함께 읽는다.
/// 두 값을 별도 RPC 로 읽으면 로드밸런서 뒤 노드 간 슬롯 차이로 거짓 만료 판정이 날 수 있다.
pub async fn finalized_epoch_info(client: &reqwest::Client, rpc_url: &str) -> Option<(u64, u64)> {
    let v = rpc_call(
        client,
        rpc_url,
        "getEpochInfo",
        serde_json::json!([{"commitment": "finalized"}]),
    )
    .await
    .ok()?;
    let height = v.get("blockHeight").and_then(serde_json::Value::as_u64)?;
    let slot = v.get("absoluteSlot").and_then(serde_json::Value::as_u64)?;
    (slot > 0).then_some((height, slot))
}

#[cfg(test)]
mod tests;
