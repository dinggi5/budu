// 체인에 묻기 — RPC 클라이언트와 서명 상태.

use super::*;

// ── 체인 ─────────────────────────────────────────────────────────────────────────────────

pub(super) fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

/// `getSignatureStatuses` 한 건의 판정 결과 — 없음·진행 중·잠정 성공·최종 성공·최종 실패·형식 오류를 갈라 본다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SigStatus {
    /// `/value/0` 이 명시적 `null` — RPC 에 아직/전혀 없다.
    Absent,
    /// 체인에서 관측됐지만 종결 전(processed, 또는 confirmed 실패 등). 만료로 오판하면 안 된다.
    Pending,
    /// confirmed 단계에서 `err: null` — 잠정 성공(finalized 까지 계속 추적).
    ConfirmedOk,
    /// finalized 단계에서 `err: null` — 최종 성공.
    FinalizedOk,
    /// finalized 단계에서 비-null `err` — 최종 실패.
    FinalizedFailed,
    /// 응답 모양이 규격 밖(`err` 칸 누락 등) — 성공으로도 만료로도 보지 않는다.
    Malformed,
}

#[cfg(test)]
pub(super) fn status_of(v: &Value) -> SigStatus {
    status_with_slot(v).0
}

/// `(상태, context.slot)` — `/value` 는 정확히 1원소 배열이어야 하며 `err` 칸이 명시돼 있어야 한다.
pub(super) fn status_with_slot(v: &Value) -> (SigStatus, Option<u64>) {
    let ctx_slot = v.pointer("/context/slot").and_then(Value::as_u64);
    let Some(arr) = v.get("value").and_then(Value::as_array) else {
        return (SigStatus::Malformed, ctx_slot);
    };
    if arr.len() != 1 {
        return (SigStatus::Malformed, ctx_slot);
    }
    let s = &arr[0];
    if s.is_null() {
        return (SigStatus::Absent, ctx_slot);
    }
    let Some(obj) = s.as_object() else {
        return (SigStatus::Malformed, ctx_slot);
    };
    // `err` 칸이 아예 없으면 성공으로 간주하지 않는다(규격상 성공은 명시적 `err: null`).
    let Some(err_val) = obj.get("err") else {
        return (SigStatus::Malformed, ctx_slot);
    };
    let ok = err_val.is_null();
    let Some(level) = obj.get("confirmationStatus").and_then(Value::as_str) else {
        return (SigStatus::Malformed, ctx_slot);
    };
    let st = match level {
        "finalized" => {
            if ok {
                SigStatus::FinalizedOk
            } else {
                SigStatus::FinalizedFailed
            }
        }
        "confirmed" if ok => SigStatus::ConfirmedOk,
        "confirmed" | "processed" => SigStatus::Pending,
        _ => SigStatus::Malformed,
    };
    (st, ctx_slot)
}

pub(super) async fn signature_status(c: &reqwest::Client, rpc: &str, sig: &str) -> Result<(SigStatus, Option<u64>), RpcError> {
    let v = rpc_call(c, rpc, "getSignatureStatuses", json!([[sig], {"searchTransactionHistory": true}])).await?;
    Ok(status_with_slot(&v))
}
