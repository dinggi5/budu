// 승인 중재(single-flight 잠금·RAII 가드·시도 기록) 및 위임장 밖 즉시 거절.

use super::*;

/// 지금 **승인 처리가 진행 중인** 결제 수. 0 이 아니면 서명·전송이 체인으로 나가는 중일 수 있다.
/// 이제 `begin_approval` 이 겹침을 거절하므로 실제 값은 0 아니면 1 이다 — 카운터로 둔 건
/// 가드가 `?` 로 빠져나가도 Drop 이 정확히 하나만 되돌리게 하는 모양이 그대로 맞기 때문이다.
static APPROVALS_IN_FLIGHT: AtomicU64 = AtomicU64::new(0);

/// 🔴 **승인 시작과 감시 스레드의 실패 처리를 한 줄로 세우는 잠금**.
///
/// 카운터를 각자 읽고 각자 행동하면 원자적이지 않다: 감시 스레드가 「진행 중 아님」을 본
/// **직후** 승인이 시작되면, 승인은 체인으로 돈을 보내는데 감시 스레드는 같은 요청을 실패로
/// 적고 치운다 → 상대는 실패로 알고 재시도한다(이중 결제). 두 쪽이 이 잠금 안에서
/// **「요청이 아직 대기 중인가」를 보고 상태를 바꾸므로** 순서가 하나로 정해진다.
pub(super) static APPROVAL_ARBITER: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 승인 처리 구간을 표시하는 RAII 가드. 중간에 `?` 로 빠져나가도 Drop 이 카운터와 금융 게이트를 되돌린다.
pub(crate) struct ApprovalGuard {
    _finance: Option<tokio::sync::RwLockReadGuard<'static, ()>>,
}

impl ApprovalGuard {
    /// 카운터만 올린다. **`begin_approval` 안에서만 쓴다** — 밖에서 쓰면 「요청이 아직 대기
    /// 중인가」 확인과 잠금을 건너뛰어 4차 P1 의 경합이 되살아난다.
    fn acquire_with(finance: tokio::sync::RwLockReadGuard<'static, ()>) -> Self {
        APPROVALS_IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
        Self { _finance: Some(finance) }
    }

    #[cfg(test)]
    pub(super) fn acquire() -> Self {
        APPROVALS_IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
        Self { _finance: None }
    }
}

impl Drop for ApprovalGuard {
    fn drop(&mut self) {
        APPROVALS_IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(crate) fn approval_in_flight() -> bool {
    APPROVALS_IN_FLIGHT.load(Ordering::SeqCst) > 0
}

/// 이 요청의 승인 처리를 시작한다. 두 가지를 거절한다.
///
/// 1. **감시 스레드가 이미 실패로 끝냈거나 상대가 거둬간 요청** — 그 경우 상대는 이미 실패를
///    받아 재시도했을 수 있으므로, 여기서 또 보내면 이중 결제다.
/// 2. 🔴 **다른 승인이 아직 진행 중**.
///    승인 처리는 한 번에 하나다. 같은 요청에 `approve_payment` 가 겹쳐 들어오면(자율 시도와
///    수동 승인, 혹은 버튼 연타) 이 검사 없이는 **둘 다 체인으로 나간다** — 프론트가
///    버튼을 잠그고 자율 처리 중엔 모달을 안 띄우지만, 돈의 경계는 프론트가 아니라 여기다.
///    그리고 이 거절이 있어야 MCP 쪽 「대기 중 AI가 죽으면 요청을 거둔다」(payment.rs
///    `CancelOnDrop`)가 안전하다: A 의 전송 중에 요청 파일이 사라져 새 요청 B 가 생겨도, A 가
///    끝날 때까지 B 의 승인은 여기서 거절된다.
///
/// ⚠️ **이 거절이 닫는 것은 「겹치는 창」뿐이다.** A 가 끝나 카운터가 내려온 뒤에 오는 B
/// (다시 켜진 AI가 「아까 실패했다」고 알고 재요청한 것)는 여기서 못 막는다 — 그건 순차
/// 재시도이고, 막는 것은 한도·신뢰 주소·사람이 보는 승인 창이다. 자율 승인이 켜져 있고
/// 한도 안이면 B 도 조용히 나간다. 그 갈래는 이 함수가 아니라 「같은 결제를 짧은 시간에
/// 두 번」을 보는 규칙이 필요하다.
///
/// 거절된 쪽이 자율 경로면 프론트가 사람 승인 모달로 넘기고, 사람이면 오류를 보고 잠시 뒤
/// 다시 누른다 — 어느 쪽도 돈이 나가지 않는다.
pub(crate) fn begin_approval(req: &PaymentRequest) -> Result<ApprovalGuard, String> {
    let _lock = APPROVAL_ARBITER.lock().map_err(|_| {
        ts!(
            "승인을 시작할 수 없습니다. 앱을 다시 시작해 주십시오.",
            "Couldn't start the approval. Please restart the app."
        )
    })?;
    // 파일이 아직 이 요청 **그대로**인가 — 처음 읽은 뒤(비번 확인·await 사이) 같은 id 로 바뀌었으면 멈춘다.
    if !read_request().is_some_and(|r| same_request(&r, req)) {
        return Err(changed_message());
    }
    // 겹침 거절을 **기록을 건드리기 전에** 본다 — 진행 중인 승인의 기록을 이 시도가 덮었다가
    // 되돌리면, 그 사이 진행 중인 쪽이 적은 결말(done)을 옛 값(sending)으로 되돌려 쓰게 된다.
    if approval_in_flight() {
        return Err(in_flight_message());
    }
    // 🔴 **결제 시도 기록을 먼저 쓰고, 그다음 요청이 아직 있는지 본다**.
    // MCP 는 시간 초과 때 요청을 먼저 지우고 그다음 기록을 읽는다(budu-shared/policy/attempt.rs 순서 규약) — 이 순서가
    // 둘 다 지켜져야 「GUI 는 요청을 보고 전송을 시작했는데 MCP 는 아무것도 못 보고 『응답 없음』이라
    // 답한다」가 불가능해진다. 두 프로세스 사이엔 잠금이 없어서, 닫는 것은 순서뿐이다.
    // 기록이 있는데 못 읽으면 다시 승인하지 않는다 — 깨진 게 `sending`·`done` 이었으면 두 번째 결제다.
    let Ok(prev) = read_attempt(&req.id) else {
        return Err(ts!(
            "이 결제의 처리 기록을 읽지 못했습니다. 이미 나갔을 수 있어 다시 승인하지 않습니다 — 내역을 확인하십시오.",
            "Couldn't read this payment's processing record. It may already have gone out, so it won't be approved again — check the history."
        )
        .into());
    };
    if !crate::policy::attempt_allows_retry(prev.as_ref()) {
        // 이미 나갔거나(done·unknown) 앱이 전송 중에 죽은(sending) 요청 — 다시 승인하면 두 번째 결제다.
        return Err(ts!(
            "이 결제는 이미 처리됐거나, 나갔는지 확인하지 못한 상태입니다. 다시 승인하지 않습니다 — 내역을 확인하십시오.",
            "This payment was already processed, or its outcome couldn't be confirmed. It won't be approved again — check the history."
        )
        .into());
    }
    let finance = crate::updater::try_enter_finance()?;
    let now = now_secs();
    write_attempt(&crate::policy::AttemptRecord {
        v: 1,
        id: req.id.clone(),
        state: crate::policy::ATTEMPT_SENDING.into(),
        kind: req.kind.clone(),
        chain_id: req.chain_id,
        started: now,
        updated: now,
        status: String::new(),
        tx_hash: String::new(),
        detail: String::new(),
        x402: None,
        mandate: None,
        mandate_id: None,
    })?; // 기록을 못 남기면 시작하지 않는다 — MCP 가 시간 초과 뒤 이 승인을 못 보게 된다.
    // 임대가 끊긴 요청은 「없는 요청」과 같다 — 기다리는 AI가 없다. 파일에서 다시 읽은 값으로 본다.
    let pending = read_request().filter(|r| !lease_lapsed(r)).map(|r| r.id);
    if let Err(e) = admit_approval(pending.as_deref(), &req.id, false) {
        // 요청이 그새 사라졌다(상대가 거둬감) — 우리가 쓴 기록을 되돌린다. MCP 가 그 사이 `sending` 을
        // 봤다면 곧 사라지는 걸 보고 「아무것도 안 나감」으로 끝낸다.
        restore_attempt(&req.id, prev.as_ref());
        return Err(e);
    }
    Ok(ApprovalGuard::acquire_with(finance))
}

/// 겹침 거절 문구.
pub(super) fn in_flight_message() -> String {
    // 전송엔 시간 상한이 있어(넘기면 「불명」) 이 거절은 곧 풀린다 — 「한참 이대로면」 은 만일을 위한 안내.
    ts!(
        "결제를 아직 처리하는 중입니다. 끝난 뒤 다시 시도하십시오. 한참 이대로면 앱을 다시 시작해 주십시오.",
        "A payment is still being processed. Try again once it finishes — and if it stays this way, restart the app."
    )
    .into()
}

/// 승인 처리를 끝낸다 — 결제 시도 기록에 결말을 적고, 요청이 아직 대기 중이면 결과 파일을 쓴다.
///
/// **기록을 먼저 쓴다.** MCP 가 시간 초과로 요청을 거둔 뒤라면 `resolve_request` 는 조용히 아무것도 안
/// 쓰는데(남의 결과를 덮지 않으려고), 그때 MCP 가 결말을 알 수 있는 곳은 이 기록뿐이다.
///   Ok(approved) → done  ·  Ok(unknown) → unknown(요청은 소비한다 — 다시 승인하면 두 번째 결제)
///   Err          → failed(요청은 남는다 — 확실히 안 나갔으니 다시 승인·거부할 수 있다)
///   Err(NEEDS_PASSWORD) → handed(자율이 사람에게 넘김 — 시작한 것 없음)
pub(crate) fn finish_approval(
    req: &PaymentRequest,
    outcome: Result<PaymentResult, String>,
) -> Result<PaymentResult, String> {
    let started = read_attempt(&req.id)
        .ok()
        .flatten()
        .map(|r| r.started)
        .unwrap_or_else(now_secs);
    let mut rec = crate::policy::AttemptRecord {
        v: 1,
        id: req.id.clone(),
        state: String::new(),
        kind: req.kind.clone(),
        chain_id: req.chain_id,
        started,
        updated: now_secs(),
        status: String::new(),
        tx_hash: String::new(),
        detail: String::new(),
        x402: None,
        mandate: None,
        mandate_id: None,
    };
    match outcome {
        Ok(r) => {
            rec.state = if r.status == "unknown" {
                crate::policy::ATTEMPT_UNKNOWN
            } else {
                crate::policy::ATTEMPT_DONE
            }
            .into();
            rec.status = r.status.clone();
            rec.tx_hash = r.tx_hash.clone();
            rec.detail = r.detail.clone();
            rec.x402 = r.x402.as_ref().and_then(|p| serde_json::to_value(p).ok());
            rec.mandate_id = r.mandate_id.clone();
            let _ = write_attempt(&rec);
            // 결과 파일만 못 썼어도 결제는 끝났다 — 오류로 돌리면 화면이 「실패」로 보인다.
            // MCP 는 결과가 안 오면 시간 초과 뒤 위 기록을 읽고, 남은 요청의 거부·감시 실패는 `settled_attempt_result` 가 막는다.
            if let Err(e) = resolve_request(&r) {
                eprintln!("[ipc] 결과 파일을 못 씀: {e}");
            }
            Ok(r)
        }
        // 자율이 사람에게 넘긴 것(NEEDS_PASSWORD)은 실패가 아니다 — 「넘김」으로 적는다.
        Err(e) if e == crate::session::NEEDS_PASSWORD => {
            rec.state = crate::policy::ATTEMPT_HANDED.into();
            let _ = write_attempt(&rec);
            Err(e)
        }
        Err(e) => {
            rec.state = crate::policy::ATTEMPT_FAILED.into();
            rec.status = "failed".into();
            rec.detail = e.clone();
            let _ = write_attempt(&rec);
            // 위임장 밖(서명 직전 검사, 기록·알림은 거기서 함) — 승인 창으로 넘기지 않고 요청을 끝내 AI가 이유를 바로 받게.
            if crate::agents::is_outside(&e) {
                let _ = resolve_request(&PaymentResult {
                    id: req.id.clone(),
                    status: "failed".into(),
                    tx_hash: String::new(),
                    detail: e.clone(),
                    x402: None,
                    mandate_id: None,
                });
            }
            Err(e)
        }
    }
}

/// 승인 창이 떠 있는 사이 위임장 밖이 된 결제(예산이 줄었거나 기간이 끝남) — 창 전 거절(`refuse_over_limit`)과 같은 모양으로
/// 끝낸다: 중재 잠금 안에서, 다른 승인이 진행 중이 아니고, 같은 요청이고, 시도 기록에 결말이 없을 때만 «막힘» 기록·알림 후
/// 실패로 끝낸다. 🔴 이미 나간 결제(결과 파일만 못 써 요청이 남음)는 사용액에 잡혀 이 검사에 걸리는데, 그걸 «안 나감» 으로
/// 덮으면 AI가 다시 결제한다 — 결말이 있으면 그 결과를 다시 전한다. 돌려주는 값 = 창에 보일 문장.
pub(super) fn refuse_outside_mandate(
    req: &PaymentRequest,
    who: &crate::agents::Who,
    deny: &crate::agents::MandateDeny,
) -> String {
    let why = deny.message();
    let msg = crate::agents::outside_message(&why);
    let Ok(_lock) = APPROVAL_ARBITER.lock() else {
        return msg;
    };
    if approval_in_flight() || read_request().map(|r| r.id) != Some(req.id.clone()) {
        return msg;
    }
    match settled_attempt_result(&req.id) {
        Ok(None) => {}
        Ok(Some(r)) => {
            let _ = resolve_request(&r);
            return msg;
        }
        Err(()) => return msg,
    }
    crate::history::log_attempt_for_agent(
        "USDC",
        req.to.trim(),
        req.amount.trim(),
        "blocked",
        &deny.code(),
        &req.resource,
        &req.job,
        &who.agent,
        who.mandate_id(),
    );
    crate::agents::notify_blocked(&who.agent, &why, req.amount.trim());
    let _ = resolve_request(&PaymentResult {
        id: req.id.clone(),
        status: "failed".into(),
        tx_hash: String::new(),
        detail: msg.clone(),
        x402: None,
        mandate_id: None,
    });
    msg
}
