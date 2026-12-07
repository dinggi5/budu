// Squads v4 트랜잭션 전송 · 단기 확정 폴링 · 미확정 충전 기록 대조.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};

use super::rpc::{assert_cluster, client};
use super::store::*;
use crate::chain::active_chain;
use crate::i18n::{tf, ts};
use crate::settings::{effective_rpc, redact_urls};
use crate::solana::{rpc_call, RpcError};
use crate::store::now_secs;

const EXPIRY_MARGIN: u64 = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SigStatus {
    Absent,
    Pending,
    ConfirmedOk,
    FinalizedOk,
    FinalizedFailed,
    Malformed,
}

pub(super) fn surely_rejected(code: i64, message: &str) -> bool {
    let m = message.trim().to_ascii_lowercase();
    if m.is_empty()
        || m.contains("alreadyprocessed")
        || m.contains("already been processed")
    {
        return false;
    }
    matches!(code, -32002 | -32003 | -32602 | -32600)
}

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

pub(super) async fn signature_status(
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

/// 트랜잭션 전송 후 최대 25초간 확정 상태를 폴링한다.
/// 방금 보낸 트랜잭션은 `searchTransactionHistory: false` 로 조회해 이력 검색이 꺼진 RPC 에서도 정상 확정한다.
pub(super) async fn send_and_poll(
    c: &reqwest::Client,
    rpc: &str,
    tx: &[u8],
    signature: &str,
) -> Result<SigStatus, String> {
    let sent = rpc_call(
        c,
        rpc,
        "sendTransaction",
        json!([B64.encode(tx), {"encoding": "base64", "preflightCommitment": "confirmed"}]),
    )
    .await;
    match sent {
        Ok(_) => {}
        Err(RpcError::Rpc { code, message }) if surely_rejected(code, &message) => {
            return Err(redact_urls(&message));
        }
        Err(_) => {}
    }
    let poll = async {
        for _ in 0..14 {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            if let Ok((
                s @ (SigStatus::ConfirmedOk | SigStatus::FinalizedOk | SigStatus::FinalizedFailed),
                _,
            )) = signature_status(c, rpc, signature, false).await
            {
                return Some(s);
            }
        }
        None
    };
    Ok(tokio::time::timeout(std::time::Duration::from_secs(25), poll)
        .await
        .ok()
        .flatten()
        .unwrap_or(SigStatus::Pending))
}

/// 미확정 충전 기록의 체인 상태를 대조해 갱신한다.
/// 이미 `confirmed` 를 관측한 기록은 만료 처리하지 않는다.
/// 이력 검색이 꺼진 RPC 에서는 최근 캐시(`searchTransactionHistory: false`)로 성공·실패만 확정하고,
/// `Absent` 만료는 최근(10분 이내) + `searchTransactionHistory: true` + 만료 후 finalized 슬롯 + ledger 보전을 모두 충족할 때만 확정한다.
pub(super) async fn reconcile_topups() -> bool {
    if !crate::store::app_lock_held() {
        return false;
    }
    let pending: Vec<VaultTopupRecord> = read_topups()
        .into_iter()
        .filter(needs_reconcile)
        .collect();
    if pending.is_empty() {
        return false;
    }
    let Ok(c) = client() else { return false };
    let chain = active_chain();
    let rpc = effective_rpc();
    if assert_cluster(&c, &rpc, chain.genesis_hash).await.is_err() {
        return false;
    }
    let (h_res, s_res, m_res) = tokio::join!(
        rpc_call(&c, &rpc, "getBlockHeight", json!([{"commitment": "finalized"}])),
        rpc_call(&c, &rpc, "getSlot", json!([{"commitment": "finalized"}])),
        rpc_call(&c, &rpc, "minimumLedgerSlot", json!([])),
    );
    let Some(finalized_height) = h_res.ok().and_then(|v| v.as_u64()) else {
        return false;
    };
    let finalized_slot = s_res.ok().and_then(|v| v.as_u64());
    let min_ledger = m_res.ok().and_then(|v| v.as_u64());
    let now = now_secs();
    let mut changed = false;
    for r in pending {
        let (st_res, searched_history) = match signature_status(&c, &rpc, &r.signature, true).await {
            Ok(v) => (Ok(v), true),
            Err(RpcError::Rpc { .. }) => (signature_status(&c, &rpc, &r.signature, false).await, false),
            Err(e) => (Err(e), false),
        };
        let res = match st_res {
            Ok((SigStatus::FinalizedOk, _)) => update_topup(&r.signature, "confirmed", "", true),
            Ok((SigStatus::ConfirmedOk, _)) => update_topup(&r.signature, "confirmed", "", false),
            Ok((SigStatus::FinalizedFailed, _)) => update_topup(&r.signature, "failed", "", true),
            Ok((SigStatus::Absent, ctx_slot))
                if matches!(r.status.as_str(), "sending" | "unknown")
                    && finalized_height > r.valid_until.saturating_add(EXPIRY_MARGIN) =>
            {
                let recent_enough = now.saturating_sub(r.ts) <= 600;
                let after_expiry = ctx_slot.is_some_and(|cs| {
                    finalized_slot.is_some_and(|fs| cs >= fs)
                        && r.slot.is_some_and(|s| s > 0 && cs >= s)
                });
                let covered = searched_history
                    && recent_enough
                    && after_expiry
                    && r.slot.is_some_and(|s| s > 0 && min_ledger.is_some_and(|m| m <= s));
                if covered {
                    update_topup(&r.signature, "expired", "", true)
                } else {
                    update_topup(&r.signature, "unknown", "", false)
                }
            }
            _ => Ok(false),
        };
        if matches!(res, Ok(true)) {
            changed = true;
        }
    }
    changed
}

/// 멱등 식별자·진행 중(`sending`)·최근 미해결(`unknown`) 충전 중복을 검사한다.
/// 기존 동일 `intent_id` 가 확정/진행 중이면 `Ok(Some((sig, status)))` 를 돌려줘 재전송을 막는다.
pub(super) async fn check_topup_dedup(
    cfg: &VaultConfig,
    expected_to: &str,
    units: u64,
    intent_id: &str,
) -> Result<Option<(String, String)>, String> {
    if !intent_id.is_empty() {
        if let Some(prev) = read_topups().into_iter().find(|r| r.intent_id == intent_id) {
            let same = prev.chain_id == cfg.chain_id
                && prev.vault == cfg.vault
                && prev.to == expected_to
                && prev.units == units
                && (prev.multisig.is_empty() || prev.multisig == cfg.multisig)
                && (prev.spending_limit.is_empty() || prev.spending_limit == cfg.spending_limit);
            if !same {
                return Err(ts!(
                    "충전 식별자가 다른 조건과 충돌했습니다. 화면을 닫고 다시 여십시오.",
                    "That top-up ID conflicts with different details. Close and reopen the sheet."
                )
                .into());
            }
            if needs_reconcile(&prev) {
                reconcile_topups().await;
            }
            if let Some(latest) = read_topups().into_iter().find(|r| r.intent_id == intent_id) {
                if matches!(latest.status.as_str(), "confirmed" | "sending" | "unknown") {
                    return Ok(Some((latest.signature, latest.status)));
                }
            }
        }
    }
    if has_pending_topup() {
        let before: Vec<String> = read_topups()
            .into_iter()
            .filter(|r| r.status == "sending")
            .map(|r| r.signature)
            .collect();
        reconcile_topups().await;
        if has_pending_topup() {
            return Err(ts!(
                "앞서 요청한 금고 충전의 결과를 아직 모릅니다. 1~2분 뒤 다시 확인해 주십시오.",
                "An earlier vault top-up is still pending. Check again in a minute or two."
            )
            .into());
        }
        let after = read_topups();
        if after
            .iter()
            .any(|r| before.contains(&r.signature) && matches!(r.status.as_str(), "confirmed" | "unknown"))
        {
            return Err(ts!(
                "앞서 요청한 금고 충전이 방금 확인됐거나 결말 모름 상태입니다. 중복 충전을 막으려 중단했습니다.",
                "Your earlier vault top-up just settled or moved to unknown. Stopped to avoid a duplicate top-up."
            )
            .into());
        }
    }
    if let Some(unk) = read_topups().into_iter().find(|r| {
        r.status == "unknown"
            && r.vault == cfg.vault
            && r.to == expected_to
            && r.units == units
            && now_secs().saturating_sub(r.ts) < 3600
    }) {
        return Err(tf!(
            "같은 금고·금액의 이전 충전({})이 아직 «결말 모름» 상태입니다. 탐색기에서 확인하거나 RPC 를 바꾼 뒤 다시 확인하십시오.",
            "An identical recent top-up ({}) still has an unknown outcome. Check the explorer or retry reconciliation first.",
            unk.signature
        ));
    }
    Ok(None)
}
