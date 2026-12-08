// 체인에 묻기 — RPC 클라이언트, rent 실측, 받는 계정 확인, 서명 상태, 미확정 송금 대조.

use super::*;

// ── 체인 ─────────────────────────────────────────────────────────────────────────────────

pub(crate) fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .referer(false)
        .build()
        .map_err(|e| e.to_string())
}

/// 실측 rent (엄격 — 견적·송금용). RPC 오류나 비정상 값은 폴백하지 않고 실패로 돌린다.
pub(crate) async fn fetch_rent_strict(c: &reqwest::Client, rpc: &str) -> Result<Rent, String> {
    let q = |n: u64| {
        rpc_call(
            c,
            rpc,
            "getMinimumBalanceForRentExemption",
            json!([n, {"commitment": "confirmed"}]),
        )
    };
    let (a, b) = tokio::join!(q(0), q(165));
    let sys = a
        .map_err(|e| e.to_string())?
        .as_u64()
        .ok_or_else(|| "rent(0) format".to_string())?;
    let ata = b
        .map_err(|e| e.to_string())?
        .as_u64()
        .ok_or_else(|| "rent(165) format".to_string())?;
    if sys == 0 || ata <= sys {
        return Err("invalid rent values".into());
    }
    Ok(Rent { sys, ata })
}

/// 실측 rent (화면 안내용 — 못 읽으면 옛 값으로 폴백).
pub(super) async fn fetch_rent(c: &reqwest::Client, rpc: &str) -> Rent {
    match fetch_rent_strict(c, rpc).await {
        Ok(r) if r.sys <= RENT_FALLBACK.sys && r.ata <= RENT_FALLBACK.ata => r,
        Ok(r) => r,
        Err(_) => RENT_FALLBACK,
    }
}

/// 받는 지갑 계정 확인 — 프로그램 소유 계정(토큰 계정·PDA)이나 프로그램이면 거절. 있으면 true.
/// SOL 이든 USDC 든 «일반 지갑 주소» 에만 보낸다 — 사람이 USDC «계좌 주소» 를 붙여 넣는 실수를 막는다.
pub(crate) fn wallet_account_exists(info: &Value) -> Result<bool, String> {
    let Some(val) = info.pointer("/value") else {
        return Err(ts!(
            "받는 주소 조회 응답 형식이 올바르지 않아 보내지 않았습니다.",
            "The recipient account lookup returned an unexpected format, so nothing was sent."
        )
        .into());
    };
    if val.is_null() {
        return Ok(false);
    }
    let Some(a) = val.as_object() else {
        return Err(ts!(
            "받는 주소 조회 응답 형식이 올바르지 않아 보내지 않았습니다.",
            "The recipient account lookup returned an unexpected format, so nothing was sent."
        )
        .into());
    };
    let Some(owner_prog) = a.get("owner").and_then(Value::as_str) else {
        return Err(ts!(
            "받는 주소의 소유자 정보를 확인하지 못해 보내지 않았습니다.",
            "Couldn't verify the recipient account owner, so nothing was sent."
        )
        .into());
    };
    let Some(executable) = a.get("executable").and_then(Value::as_bool) else {
        return Err(ts!(
            "받는 주소의 계정 속성을 확인하지 못해 보내지 않았습니다.",
            "Couldn't verify the recipient account flags, so nothing was sent."
        )
        .into());
    };
    // System 소유라도 데이터가 있거나(nonce 계정 등) 데이터 칸이 누락/비정상 인코딩이면 지갑이 아니다.
    let data_empty = match a.get("data") {
        Some(Value::Array(arr)) if arr.len() == 2 => {
            arr[0].as_str() == Some("") && arr[1].as_str() == Some("base64")
        }
        _ => false,
    };
    if executable || owner_prog != SYSTEM_PROGRAM || !data_empty {
        return Err(ts!(
            "받는 주소가 일반 지갑이 아닙니다(토큰 계정이나 프로그램). 여기로 보낸 돈은 꺼낼 수 없을 수 있어 보내지 않았습니다.",
            "That address isn't a regular wallet (a token account or a program). Funds sent there may be stuck, so nothing was sent."
        )
        .into());
    }
    Ok(true)
}

/// 노드가 트랜잭션을 **받지 않았다** 가 확실한 JSON-RPC 오류 코드.
/// -32002 사전 시뮬레이션 실패 · -32003 서명 검증 실패 · -32602 잘못된 인자 · -32600 잘못된 요청.
/// 메시지가 비어 있거나 «이미 처리됨» 이면 확실한 거절로 보지 않는다.
pub(crate) fn surely_rejected(code: i64, message: &str) -> bool {
    let m = message.trim().to_ascii_lowercase();
    if m.is_empty()
        || m.contains("alreadyprocessed")
        || m.contains("already been processed")
    {
        return false;
    }
    matches!(code, -32002 | -32003 | -32602 | -32600)
}

/// `getSignatureStatuses` 한 건의 판정 결과 — 없음·진행 중·잠정 성공·최종 성공·최종 실패·형식 오류를 갈라 본다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SigStatus {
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

pub(crate) async fn signature_status_with(
    c: &reqwest::Client,
    rpc: &str,
    sig: &str,
    search_history: bool,
) -> Result<(SigStatus, Option<u64>), RpcError> {
    let v = rpc_call(
        c,
        rpc,
        "getSignatureStatuses",
        json!([[sig], {"searchTransactionHistory": search_history}]),
    )
    .await?;
    Ok(status_with_slot(&v))
}

/// 방금 제출한 거래의 최근 캐시 조회(이력 검색이 꺼진 RPC 에서도 동작).
pub(crate) async fn signature_status(
    c: &reqwest::Client,
    rpc: &str,
    sig: &str,
) -> Result<(SigStatus, Option<u64>), RpcError> {
    signature_status_with(c, rpc, sig, false).await
}

/// «체인에 없음» 을 믿어도 되나 — RPC 의 가장 오래된 슬롯이 송금 슬롯 이하일 때만.
/// 슬롯이 없거나(옛 기록) 0 이면 잘라 낸 노드에서 거짓 만료가 나올 수 있어 만료로 단정하지 않는다.
pub(super) fn ledger_covers(min_ledger: Option<u64>, slot: Option<u64>) -> bool {
    match slot {
        Some(s) if s > 0 => min_ledger.is_some_and(|m| m <= s),
        _ => false,
    }
}

pub(super) async fn check_inner() -> bool {
    if !crate::store::app_lock_held() {
        return false;
    }
    // «보내는 중» · «결말 모름» · finalized 전의 «confirmed» 를 계속 확인한다.
    let pending: Vec<SolSend> = get_sends().into_iter().filter(needs_reconcile).collect();
    if pending.is_empty() {
        return false;
    }
    let Ok(c) = client() else { return false };
    let chain = active_chain();
    let rpc = effective_rpc();
    // 딴 클러스터 RPC 에 물으면 «없음» 이 거짓이 된다.
    match rpc_call(&c, &rpc, "getGenesisHash", json!([])).await {
        Ok(g) if g.as_str() == Some(chain.genesis_hash) => {}
        _ => return false,
    }
    // `getEpochInfo(finalized)` 가 실패해도 이미 확정된 송금의 성공·실패는 계속 반영한다(만료 판정 시에만 필수).
    let epoch_info = crate::solana::finalized_epoch_info(&c, &rpc).await;
    let min_ledger = rpc_call(&c, &rpc, "minimumLedgerSlot", json!([]))
        .await
        .ok()
        .and_then(|v| v.as_u64());
    let mut changed = false;
    for r in pending {
        let (st_res, searched_history) = match signature_status_with(&c, &rpc, &r.signature, true).await {
            Ok(v) => (Ok(v), true),
            Err(RpcError::Rpc { .. }) => (signature_status_with(&c, &rpc, &r.signature, false).await, false),
            Err(e) => (Err(e), false),
        };
        let res = match st_res {
            Ok((SigStatus::FinalizedOk, _)) => update(&r.signature, "confirmed", "", true),
            Ok((SigStatus::ConfirmedOk, _)) => update(&r.signature, "confirmed", "", false),
            Ok((SigStatus::FinalizedFailed, _)) => update(&r.signature, "failed", "", true),
            Ok((SigStatus::Absent, ctx_slot))
                if (r.status == "sending"
                    || r.status == "unknown"
                    || (r.status == "confirmed" && !r.finalized))
                    && epoch_info.is_some_and(|(fin, _)| fin > r.valid_until.saturating_add(EXPIRY_MARGIN)) =>
            {
                let finalized_slot = epoch_info.map(|(_, s)| s).unwrap_or(u64::MAX);
                let ctx_ok = ctx_slot
                    .is_some_and(|cs| cs >= finalized_slot && r.slot.is_some_and(|s| s > 0 && cs >= s));
                if searched_history && ctx_ok && ledger_covers(min_ledger, r.slot) {
                    update(&r.signature, "expired", "", true)
                } else {
                    update(&r.signature, "unknown", "", false)
                }
            }
            // Pending · Malformed · RPC 오류는 결말을 단정하지 않고 다음 폴링으로 미룬다.
            _ => Ok(false),
        };
        if matches!(res, Ok(true)) {
            changed = true;
        }
    }
    changed
}
