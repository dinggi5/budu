// 결제 시도 기록(`~/.budu/approvals/`) — 승인이 같은 결제를 두 번 내보내지 않게 하는 쪽. `ipc` 의 하위 모듈.

use super::*;


/// 거부·「실패」로 덮어도 되는 요청인가. 결과 파일만 못 쓴 승인 뒤엔 요청이 남는데, 그 칸에 거부나
/// 감시 스레드의 실패가 들어가면 **나간 돈이 「안 나감」으로** 읽혔다. 시도 기록에 결말(done·unknown)이 있으면 그 결과를
/// 돌려준다(그걸 다시 전한다). 덮어도 되면 `Ok(None)`, 나가는 중이었거나 기록을 못 읽으면 `Err` — 아무것도 쓰지 않는다.
pub(super) fn settled_attempt_result(id: &str) -> Result<Option<PaymentResult>, ()> {
    let Some(rec) = read_attempt(id)? else {
        return Ok(None);
    };
    if crate::policy::attempt_allows_retry(Some(&rec)) {
        return Ok(None);
    }
    if rec.state != crate::policy::ATTEMPT_DONE && rec.state != crate::policy::ATTEMPT_UNKNOWN {
        return Err(());
    }
    let mandate_id = rec.mandate_id.filter(|s| !s.is_empty()).or_else(|| {
        rec.mandate
            .and_then(|v| serde_json::from_value::<crate::agent_shared::SignedNote>(v).ok())
            .and_then(|n| crate::agent_shared::parse_mandate(&n))
            .map(|m| m.id)
    });
    Ok(Some(PaymentResult {
        id: rec.id,
        status: rec.status,
        tx_hash: rec.tx_hash,
        detail: rec.detail,
        x402: rec.x402.and_then(|v| serde_json::from_value(v).ok()),
        mandate_id,
    }))
}

/// 화면이 죽어 승인 창을 못 띄울 때 기다리는 요청에 줄 답.
/// 이미 끝난 결제는 실패가 아니라 그 결과를 다시 전하고(`false`), 나가는 중이었거나 기록을 못 읽으면 손대지 않는다(`None`).
/// 아무것도 시작 안 한 요청만 「실패」(`true` — 사람에게도 알린다).
pub(super) fn dead_window_result(id: String) -> Option<(PaymentResult, bool)> {
    match settled_attempt_result(&id) {
        Ok(Some(r)) => Some((r, false)),
        Err(()) => None,
        Ok(None) => Some((
            PaymentResult {
                id,
                status: "failed".into(),
                tx_hash: String::new(),
                detail: ts!(
                    "지갑 앱 화면이 응답하지 않아 승인 창을 띄우지 못했습니다. 앱을 다시 시작한 뒤 다시 요청하십시오.",
                    "The wallet app's window isn't responding, so the approval prompt couldn't be shown. Restart the app and try again."
                )
                .into(),
                x402: None,
                mandate_id: None,
            },
            true,
        )),
    }
}

/// 결제 시도 기록 — 없으면 Ok(None), 있는데 못 읽으면 Err. 홈을 못 정해도 Err.
pub(super) fn read_attempt(id: &str) -> Result<Option<crate::policy::AttemptRecord>, ()> {
    crate::policy::read_attempt_at(&budu_dir().map_err(|_| ())?, id).map_err(|_| ())
}

pub(super) fn write_attempt(rec: &crate::policy::AttemptRecord) -> Result<(), String> {
    let path = crate::policy::attempt_path(&budu_dir()?, &rec.id).ok_or(ts!(
        "결제 요청 번호가 올바르지 않습니다.",
        "That payment request id isn't valid."
    ))?;
    write_json(path, rec)
}

/// 시작하지 못한 승인이 남긴 기록을 되돌린다 — 이전 기록이 있었으면 그대로, 없었으면 지운다.
pub(super) fn restore_attempt(id: &str, prev: Option<&crate::policy::AttemptRecord>) {
    match prev {
        Some(r) => {
            let _ = write_attempt(r);
        }
        None => {
            if let Some(p) = budu_dir()
                .ok()
                .and_then(|d| crate::policy::attempt_path(&d, id))
            {
                let _ = fs::remove_file(p);
            }
        }
    }
}

/// 오래된 결제 시도 기록을 지운다(감시 스레드가 한 시간에 한 번). 청소일 뿐이라 실패는 조용히 넘긴다.
pub(super) fn prune_attempts() {
    let Some(dir) = budu_dir()
        .ok()
        .map(|d| d.join(crate::policy::APPROVALS_DIR))
    else {
        return;
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for e in entries.flatten() {
        let age = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .map(|d| d.as_secs());
        if age.is_some_and(crate::policy::attempt_prunable) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// `begin_approval` 의 판정만 떼어 낸 순수 함수 (테스트용). **잠금 안에서, 카운터를 올리기 전에**
/// 부른다 — 여기서 Ok 가 나온 뒤 카운터를 올리는 사이에 다른 승인이 끼어들 수 없는 건
/// `APPROVAL_ARBITER` 덕분이다.
pub(super) fn admit_approval(pending_id: Option<&str>, id: &str, in_flight: bool) -> Result<(), String> {
    if pending_id != Some(id) {
        return Err(ts!(
            "결제 요청이 이미 취소됐거나 시간이 지났습니다.",
            "That payment request was already cancelled or timed out."
        )
        .into());
    }
    if in_flight {
        return Err(in_flight_message());
    }
    Ok(())
}
