// 정산 응답(PAYMENT-RESPONSE) 파싱·검증 및 서명 후 무응답 안내.

use crate::solana;
use crate::tf;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::Value;

/// 정산 응답(PAYMENT-RESPONSE, base64 JSON)의 구조화 파싱 결과.
#[derive(Debug, Clone, PartialEq)]
pub struct SettlementResponse {
    /// 명시적 `success` 불리언(없으면 None — 생략을 성공으로 간주하지 않는다).
    pub success: Option<bool>,
    /// 정산 tx 해시(솔라나 서명 꼴일 때만 유효, 아니면 빈 문자열).
    pub transaction: String,
    /// 서버가 보고한 네트워크 CAIP-2(있으면 우리 체인과 대조).
    pub network: Option<String>,
    /// 서버가 보고한 결제자 주소(있으면 우리 계정과 대조).
    pub payer: Option<String>,
}

/// 정산 응답(PAYMENT-RESPONSE, base64 JSON)을 단일 타입으로 파싱한다.
pub fn parse_settlement_response(b64: &str) -> Option<SettlementResponse> {
    let b64 = b64.trim();
    if b64.is_empty() {
        return None;
    }
    let bytes = B64.decode(b64).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    if !v.is_object() {
        return None;
    }
    let success = v.get("success").and_then(Value::as_bool);
    let raw_tx = v
        .get("transaction")
        .or_else(|| v.get("txHash"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let transaction = if is_tx_hash(raw_tx) {
        raw_tx.to_string()
    } else {
        String::new()
    };
    let network = v
        .get("network")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let payer = v
        .get("payer")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Some(SettlementResponse {
        success,
        transaction,
        network,
        payer,
    })
}

/// 이 정산 응답이 기대한 네트워크·결제자와 일치하는 명시적 성공 증빙인가.
/// 기대한 `network`·`payer` 가 주어졌으면 생략도 허용하지 않고 정확히 일치해야 한다.
pub fn settlement_matches_success(
    r: &SettlementResponse,
    expected_network: Option<&str>,
    expected_payer: Option<&str>,
) -> bool {
    if r.success != Some(true) || r.transaction.is_empty() {
        return false;
    }
    if let Some(want) = expected_network.filter(|w| !w.is_empty()) {
        if r.network.as_deref() != Some(want) {
            return false;
        }
    }
    if let Some(want) = expected_payer.filter(|w| !w.is_empty()) {
        if r.payer.as_deref() != Some(want) {
            return false;
        }
    }
    true
}

/// 정산 응답(PAYMENT-RESPONSE, base64 JSON)에서 정산 tx id 와 성공여부를 뽑는다.
/// 명시적 `success` 와 유효한 tx 가 있을 때만 반환한다(`success` 생략은 성공으로 치지 않는다).
pub fn parse_settlement(b64: &str) -> Option<(String, bool)> {
    let r = parse_settlement_response(b64)?;
    let ok = r.success?;
    if r.transaction.is_empty() {
        return None;
    }
    Some((r.transaction, ok))
}

/// 솔라나 tx id(= 64바이트 서명의 base58) 꼴인가 — 판매자가 준 정산 tx 를 탐색기 링크로 만들어도 되는 꼴인지.
pub fn is_tx_hash(s: &str) -> bool {
    (64..=96).contains(&s.len()) && s.is_ascii() && solana::is_signature(s)
}

/// 정산 증빙 헤더가 **명시적으로 실패**(`success:false`)를 말하나 — tx 칸이 비어 있어도 본다.
pub fn settlement_says_failed(b64: &str) -> bool {
    parse_settlement_response(b64).is_some_and(|r| r.success == Some(false))
}

/// 서명한 트랜잭션을 실은 재요청이 **응답 없이** 끝났을 때의 안내. 서버에 닿았는지 모른다 —
/// 닿았다면 페이실리테이터가 정산했을 수 있다. 「다시 부르면 새 트랜잭션이 하나 더 나간다」가 핵심이다.
pub fn signed_unknown_notice(err: &str) -> String {
    tf!(
        "서명한 결제 트랜잭션을 보냈는데 응답을 받지 못했어요({err}). 서버가 이미 정산했을 수 있습니다 — \
         **다시 요청하면 두 번 결제될 수 있어요.** 다시 시도하기 전에 사용자에게 알리고 지갑 내역(정산 여부)을 확인하세요.",
        "The signed payment transaction was sent but no reply came back ({err}). The server may already have \
         settled it — **asking again may pay twice.** Tell the user and check the wallet history (settlement) before retrying."
    )
}
