// 거래 한도 — 단일/일일 누적 한도 검사 + 오늘 사용액 장부(~/.budu/spend.json).

use crate::i18n::{tf, ts};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::chain::{active_chain, chain_file};
use crate::store::{budu_dir, current_day, now_secs};

mod caps;
mod ledger;

#[cfg(test)]
pub(crate) use caps::enforce_caps;
#[cfg(test)]
use caps::room_for;
pub(crate) use caps::{
    parse_limit_usdc, parse_usdc_nonneg, precheck_usdc, LimitRoom, Precheck, ReserveError,
    LIMIT_UNKNOWN,
};
use caps::{enforce_caps_detailed, format_units};
pub(crate) use ledger::{spend_path, Reservation, Spend};
use ledger::{
    commit_reservation, high_water_record, is_reservation_bound, mark_reservation_bound,
    new_reservation_id, set_spent, spend_for_preview, spend_for_reserve, spent_of,
    write_spend_durable, SPEND_LOCK,
};
#[cfg(test)]
use ledger::judge_spend;

/// 일일 장부에 사용액을 **예약**한다(낙관적 선반영) — 락 안에서 read-check-write 를 빠른 I/O 로만.
/// 한도 통과 + 디스크 기록 성공 시 **(예약한 날, 예약 id)** 를 돌려준다.
/// 한도 초과/기록 실패면 Err — 기록이 안 됐는데 Ok 를 주면 나중에 헛환불로 다른 사용액을 깎는다.
/// 네트워크 전송은 호출자가 락 밖에서 수행하고, 실패하면 `release_reservation` 으로 되돌린다.
pub(crate) async fn reserve_spend(
    token: &str,
    value: u128,
    single: u128,
    daily: u128,
    decimals: u8,
) -> Result<(u64, String), ReserveError> {
    // 같은 지갑 폴더의 앱이 하나뿐임을 쥐지 못했으면 돈을 내보내지 않는다 — 이 잠금(SPEND_LOCK 등)은
    // 프로세스 안에서만 통해, 잠금 파일을 못 만든 채(권한 등) 앱이 둘 뜨면 장부를 서로 덮고 같은 요청을 두 번 보낼 수 있다.
    if !crate::store::app_lock_held() {
        return Err(ReserveError {
            message: ts!(
                "다른 Budu 가 같은 지갑을 쓰고 있지 않은지 확인하지 못해 결제를 막았습니다. ~/.budu/app.lock 을 만들 수 있는지(권한) 확인하고 앱을 다시 시작해 주십시오.",
                "Payments are blocked because Budu couldn't confirm it's the only copy using this wallet. Check that ~/.budu/app.lock can be created (permissions), then restart the app."
            )
            .into(),
            code: Some("reason:limit.app_lock".into()),
        });
    }
    let _g = SPEND_LOCK.lock().await;
    let mut spend = spend_for_reserve().ok_or_else(|| ReserveError {
        message: ts!(
            "오늘 쓴 금액 장부를 읽지 못해 결제를 막았습니다. 한도를 지킬 수 없어서입니다 — 내일(UTC) 새 장부로 풀리거나, 파일을 고치면 됩니다.",
            "Couldn't read today's spending ledger, so the payment was blocked — the limits can't be enforced without it. It clears with a fresh ledger tomorrow (UTC), or once the file is fixed."
        )
        .to_string(),
        code: Some("reason:limit.unreadable_spend".into()),
    })?;
    let spent = spent_of(&spend, token);
    enforce_caps_detailed(value, single, spent, daily, token, decimals, false)?;
    let before = serde_json::to_string_pretty(&spend).map_err(|e| ReserveError {
        message: e.to_string(),
        code: None,
    })?;
    let res_id = new_reservation_id();
    let next_spent = spent.saturating_add(value);
    // 옛 미추적 장부에서 처음 추적 모드로 넘어갈 때 기존 미추적 사용액을 `legacy_usdc` 에 보존해
    // 업그레이드 직전의 미정산 결제 환불이 막히지 않게 한다.
    if !spend.tracked && spent > 0 {
        spend.legacy_usdc = spent.to_string();
    }
    set_spent(&mut spend, token, next_spent);
    spend.tracked = true;
    spend.reservations.push(Reservation {
        id: res_id.clone(),
        amount: value.to_string(),
        signature: String::new(),
        ts: now_secs(),
    });
    // 기록 실패면 예약도 실패(헛환불 방지). 디스크까지 내린다 — 이 뒤에 돈이 나간다.
    let json = serde_json::to_string_pretty(&spend).map_err(|e| ReserveError {
        message: e.to_string(),
        code: None,
    })?;
    let path = spend_path().map_err(|message| ReserveError {
        message,
        code: None,
    })?;
    commit_reservation(&path, &before, &json)
        .map(|()| {
            high_water_record(&path, spend.day, next_spent);
            (spend.day, res_id)
        })
        .map_err(|message| ReserveError {
            message,
            code: None,
        })
}

/// 서명 직전 예약을 `"signing"` 또는 실제 서명 문자열로 묶는다 —
/// `"signing"` 이후에는 서명 전 크래시 자동 환불 대상에서 빠진다.
pub(crate) async fn bind_reservation(day: u64, res_id: &str, signature: &str) -> bool {
    let _g = SPEND_LOCK.lock().await;
    let Ok(path) = spend_path() else {
        return false;
    };
    let Some(mut spend) = spend_for_reserve() else {
        return false;
    };
    if spend.day != day {
        return false;
    }
    let Some(r) = spend.reservations.iter_mut().find(|r| r.id == res_id) else {
        return false;
    };
    r.signature = signature.to_string();
    mark_reservation_bound(res_id);
    write_spend_durable(&path, &spend)
}

/// 서명 전/기록 실패 시 `reserve_spend` 로 선반영했던 특정 예약을 id 기준으로 되돌린다(디스크 동기화 포함).
pub(crate) async fn release_reservation(day: u64, res_id: &str) -> bool {
    let _g = SPEND_LOCK.lock().await;
    let Ok(path) = spend_path() else {
        return false;
    };
    let Some(mut spend) = spend_for_reserve() else {
        return false;
    };
    if spend.day != day {
        return true; // 다른 날 → 이미 리셋됨
    }
    let Some(pos) = spend.reservations.iter().position(|r| r.id == res_id) else {
        return true; // 이미 해제됨
    };
    let removed = spend.reservations.remove(pos);
    let value = removed.amount.parse::<u128>().unwrap_or(0);
    let spent = spent_of(&spend, "USDC");
    set_spent(&mut spend, "USDC", spent.saturating_sub(value));
    write_spend_durable(&path, &spend)
}

/// 서명에 도달하지 못한 채(블록해시 대기 중 크래시 등) 2분 넘게 남은 미서명 예약을 회수한다.
/// 호출자는 진행 중인 승인이 없을 때만 부른다.
pub(crate) async fn recover_unsigned_reservations() {
    if !crate::store::app_lock_held() {
        return;
    }
    let _g = SPEND_LOCK.lock().await;
    let Ok(path) = spend_path() else { return };
    let Some(mut spend) = spend_for_reserve() else {
        return;
    };
    let now = now_secs();
    let mut reclaimed = 0u128;
    spend.reservations.retain(|r| {
        if r.signature.is_empty()
            && !is_reservation_bound(&r.id)
            && r.ts > 0
            && now.saturating_sub(r.ts) >= 120
        {
            reclaimed = reclaimed.saturating_add(r.amount.parse::<u128>().unwrap_or(0));
            false
        } else {
            true
        }
    });
    if reclaimed > 0 {
        let spent = spent_of(&spend, "USDC");
        set_spent(&mut spend, "USDC", spent.saturating_sub(reclaimed));
        let _ = write_spend_durable(&path, &spend);
    }
}

/// 체인 확인이 확정한 「돈이 안 나간 결제」의 한도를 **기록 하나당 한 번만** 돌려준다(디스크 동기화 포함).
/// `spend.tracked == true` 이면 앱이 직접 적어 둔 예약(`reservations`)과 서명이 일치할 때만, 그 예약의 금액만 돌려준다 —
/// 외부 프로세스가 내역 파일의 금액이나 `refund_due` 를 고쳐 한도를 늘리는 길을 막는다.
/// 반환 = **끝났나**: 돌려줬거나 돌려줄 게 없으면 true, 장부를 못 읽었거나 디스크까지 못 내려 다시 해야 하면 false.
pub(crate) async fn refund_once(
    token: &str,
    value: u128,
    day: u64,
    key: &str,
    signature: &str,
) -> bool {
    if !crate::store::app_lock_held() {
        return false;
    }
    let _g = SPEND_LOCK.lock().await;
    let Ok(path) = spend_path() else {
        return false;
    };
    let Some(mut spend) = spend_for_reserve() else {
        return false;
    };
    if !apply_refund_once_sig(&mut spend, token, value, day, key, signature) {
        return true; // 날짜가 지났거나 이미 돌려줬거나 일치하는 예약이 없음 — 할 일 없음
    }
    write_spend_durable(&path, &spend)
}

/// `refund_once` 의 판단 (순수 — 테스트용).
#[cfg(test)]
fn apply_refund_once(spend: &mut Spend, token: &str, value: u128, day: u64, key: &str) -> bool {
    apply_refund_once_sig(spend, token, value, day, key, "")
}

fn apply_refund_once_sig(
    spend: &mut Spend,
    token: &str,
    value: u128,
    day: u64,
    key: &str,
    signature: &str,
) -> bool {
    if spend.day != day || key.is_empty() || spend.refunded.iter().any(|k| k == key) {
        return false;
    }
    if !signature.is_empty() && spend.refunded.iter().any(|k| k == signature) {
        return false;
    }
    let refund_amount = if spend.tracked {
        // 추적 장부: 앱이 직접 기록한 예약(서명 일치)을 우선 환불하고, 일치하는 예약이 없으면
        // 업그레이드 직전 미추적 사용액(`legacy_usdc`) 잔여분 안에서만 허용한다.
        let pos = if !signature.is_empty() {
            spend.reservations.iter().position(|r| r.signature == signature)
        } else {
            spend.reservations.iter().position(|r| r.id == key)
        };
        if let Some(idx) = pos {
            let removed = spend.reservations.remove(idx);
            removed.amount.parse::<u128>().unwrap_or(0)
        } else {
            let legacy = spend.legacy_usdc.parse::<u128>().unwrap_or(0);
            if value == 0 || legacy < value {
                return false;
            }
            spend.legacy_usdc = legacy.saturating_sub(value).to_string();
            value
        }
    } else {
        value
    };
    let spent = spent_of(spend, token);
    set_spent(spend, token, spent.saturating_sub(refund_amount));
    spend.refunded.push(key.to_string());
    if !signature.is_empty() && signature != key {
        spend.refunded.push(signature.to_string());
    }
    true
}

/// 프론트로 주는 오늘 사용액 (보기 좋은 십진수).
#[derive(Serialize)]
pub(crate) struct SpendView {
    usdc: String,
}

/// 오늘 누적 사용액을 보기 좋은 십진수로 돌려준다.
/// 🔴 장부를 못 읽으면 **오류**다 — 0 을 돌려주면 결제는 막히는데 화면은 「오늘 남은 한도」를 꽉 찬 값으로 보인다. 판정은 결제 검사와 같은 `spend_for_reserve`.
#[tauri::command]
pub(crate) fn get_today_spend() -> Result<SpendView, String> {
    let s = spend_for_preview().ok_or_else(|| {
        ts!(
            "오늘 쓴 금액 기록을 읽지 못했습니다.",
            "Couldn't read today's spending record."
        )
        .to_string()
    })?;
    let usdc_raw: u128 = s.usdc.parse().unwrap_or(0);
    Ok(SpendView {
        usdc: format_units(usdc_raw, active_chain().usdc_decimals),
    })
}

/// 승인 창이 «건당 한도 · 오늘 남은 한도» 를 그리려고 부른다. 넘으면 Err(문구) — 그런 요청은 원래 창이 안 뜬다
/// (`ipc::refuse_over_limit`). 창이 뜬 뒤 다른 결제로 한도가 줄었으면 여기서 그 문구가 보이고, 서명 단계가 막는다.
#[tauri::command]
pub(crate) fn limit_room(amount: String) -> Result<LimitRoom, String> {
    precheck_usdc(&amount).map_err(|e| match e {
        Precheck::Over { message, .. } | Precheck::Unreadable { message, .. } => message,
    })
}

#[cfg(test)]
mod tests;
