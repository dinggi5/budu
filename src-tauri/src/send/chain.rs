// 체인에 묻기 — RPC 클라이언트와 서명 상태.

use super::*;

// ── 체인 ─────────────────────────────────────────────────────────────────────────────────

pub(super) fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

/// `getSignatureStatuses` 한 건 → Some(성공했나) · None(아직 없음). 성공은 confirmed 부터, **실패는 finalized 에서만** 결말로 본다
/// (`confirm.rs verdict_checked` 와 같은 기준). confirmed 블록은 갈래에서 떨어질 수 있다 — 그 실패를 «안 나감» 으로 확정하면
/// 같은 tx 가 다른 갈래에서 성공해도 사람은 안 나간 줄 알고 다시 보낸다. 아직이면 «보내는 중» 으로 두고 다음 확인이 다시 본다.
pub(super) fn status_of(v: &Value) -> Option<bool> {
    let s = v.pointer("/value/0")?;
    if s.is_null() {
        return None;
    }
    let level = s.get("confirmationStatus").and_then(Value::as_str).unwrap_or("");
    let ok = s.get("err").is_none_or(Value::is_null);
    match level {
        "finalized" => Some(ok),
        "confirmed" if ok => Some(true),
        _ => None,
    }
}

pub(super) async fn signature_status(c: &reqwest::Client, rpc: &str, sig: &str) -> Result<Option<bool>, RpcError> {
    let v = rpc_call(c, rpc, "getSignatureStatuses", json!([[sig], {"searchTransactionHistory": true}])).await?;
    Ok(status_of(&v))
}
