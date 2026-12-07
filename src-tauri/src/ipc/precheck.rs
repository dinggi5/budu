// 승인 창 전 한도·에이전트·위임장 검사 — 한도·위임장 밖 요청을 창 없이 돌려보낸다.

use super::*;

/// 창 전에 돌려보내는 이유 갈래 — AI에게 할 말이 다르다.
#[derive(PartialEq, Clone, Copy)]
enum Refusal {
    Over,
    Unreadable,
    /// 에이전트 서명이 틀렸다(요청을 누가 고쳤다).
    Agent,
    /// 이 AI의 위임장 밖.
    Mandate,
}

/// 승인 전 한도 검사를 이미 통과한 요청 id. **요청마다 한 번만** 본다 — 창이 뜬 뒤 다른 결제로 한도가 줄었다고
/// 사람이 비번을 넣는 중인 창을 치우지 않는다(그 경우는 서명 직전의 `reserve_spend` 가 이유와 함께 막는다).
pub(super) static PRECHECKED: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// 🔴 **한도를 넘는 결제는 승인 창을 띄우지 않고 돌려보낸다**.
///
/// Kura 는 한도를 비번 뒤 서명 단계에서만 걸었다 — 그러면 50 USDC 를 달라는 프롬프트 주입 결제에도 창이 떠서, 사람이
/// 실수로 비번을 넣거나(서명 단계가 막긴 한다) 쓸데없이 판단을 강요받는다. 여기서는 요청을 처음 볼 때 한 번 한도와
/// 대조해, 넘으면 「failed + 이유」 로 끝낸다 — AI는 이유를 읽고, 사람은 창을 보지 않는다. **읽기만 한다**(예약 없음).
///
/// 승인 진행 중·이미 결말이 적힌 요청은 건드리지 않는다(`reject_payment` 와 같은 잠금·같은 판정). 요청의 체인이 지금과
/// 다르면 손대지 않는다 — 장부가 체인별이라 엉뚱한 장부로 판정하게 되고, 그 요청은 승인 단계가 어차피 거부한다.
pub(super) fn refuse_over_limit() {
    let Some(req) = live_request() else {
        return;
    };
    if let Ok(done) = PRECHECKED.lock() {
        if *done == req.id {
            return;
        }
    }
    let who = crate::agents::who(&req);
    let agent = who.as_ref().map(|w| w.agent.clone()).unwrap_or_default();
    let mandate_id = who
        .as_ref()
        .map(|w| w.mandate_id().to_string())
        .unwrap_or_default();
    // 계정도 같아야 판정한다 — 한도·위임장 사용액·«막힘» 기록이 모두 **활성 계정**의 파일을 본다. 다른 계정의 요청이면
    // 남의 장부로 판정하고 남의 내역에 적게 된다. 그 요청은 승인 단계가 어차피 거부한다(`ensure_request_account`).
    if req.kind != crate::policy::KIND_X402
        || ensure_request_chain(&req).is_err()
        || ensure_request_account(&req).is_err()
    {
        return;
    }
    let verdict = crate::limits::precheck_usdc(&req.amount)
        .map(|_| ())
        .map_err(|v| match v {
            crate::limits::Precheck::Over { message, code } => (message, code, Refusal::Over),
            crate::limits::Precheck::Unreadable { message, code } => {
                (message, code, Refusal::Unreadable)
            }
        })
        .and_then(|_| match &who {
            Err(m) => {
                let code = matches!(crate::agents::verdict(&req), crate::agents::Verdict::BadSig)
                    .then(|| "reason:precheck.agent.bad_sig".to_string());
                Err((m.clone(), code, Refusal::Agent))
            }
            // 위임장 밖이면 창을 띄우지 않는다 — 대신 알림으로 사람에게 알린다(아래).
            Ok(w) => w
                .check_reason(
                    &req.to,
                    crate::job::usdc_units(&req.amount).unwrap_or(u64::MAX),
                )
                .map_err(|deny| (deny.message(), Some(deny.code()), Refusal::Mandate)),
        });
    let Ok(_lock) = APPROVAL_ARBITER.lock() else {
        return;
    };
    if approval_in_flight() {
        return;
    }
    // 잠금을 잡는 사이 요청이 바뀌었으면 다음 차례에 다시 본다.
    if read_request().map(|r| r.id) != Some(req.id.clone()) {
        return;
    }
    if let Ok(mut done) = PRECHECKED.lock() {
        *done = req.id.clone();
    }
    let Err((why, code, kind)) = verdict else {
        return;
    };
    let why = why.trim_end_matches(['.', ' ']).to_string();
    if !matches!(settled_attempt_result(&req.id), Ok(None)) {
        return;
    }
    let history_detail = code.unwrap_or_else(|| {
        format!(
            "{} — {why}",
            match kind {
                Refusal::Agent => ts!("승인 창 전 에이전트 검사", "Agent check before approval"),
                Refusal::Mandate => ts!("AI 예산 밖", "Outside the mandate"),
                _ => ts!("승인 창 전 한도 검사", "Limit check before approval"),
            }
        )
    });
    crate::history::log_attempt_for_agent(
        "USDC",
        req.to.trim(),
        req.amount.trim(),
        "blocked",
        &history_detail,
        &req.resource,
        &req.job,
        &agent,
        &mandate_id,
    );
    if kind == Refusal::Mandate {
        crate::agents::notify_blocked(&agent, &why, req.amount.trim());
    } else if kind == Refusal::Over {
        let settings = crate::settings::read_settings();
        let agent_opt = (!agent.is_empty()).then_some(agent.as_str());
        if crate::notify::should_notify(&settings, crate::notify::NotifyKind::Limit, Some(req.account), agent_opt) {
            let amt = req.amount.trim();
            let body = if settings.notify_hide_amount {
                ts!("설정한 결제 한도를 넘어 결제를 막았습니다", "Blocked: over your spending limit").to_string()
            } else {
                tf!("{why} · {amt} USDC", "{why} · {amt} USDC")
            };
            crate::notify::show_notification(
                ts!("한도 초과로 결제를 막았습니다", "Payment blocked by limit"),
                &body,
            );
        }
    }
    let _ = resolve_request(&PaymentResult {
        id: req.id,
        status: "failed".into(),
        tx_hash: String::new(),
        detail: if kind == Refusal::Mandate {
            crate::agents::outside_message(&why)
        } else if kind == Refusal::Agent {
            why.clone()
        } else if kind == Refusal::Over {
            tf!(
                "{why}. 한도를 넘는 결제라 승인 창을 띄우지 않았어요 — 아무것도 결제하지 않았습니다. 같은 결제를 다시 시도하지 말고 사용자에게 알리세요.",
                "{why}. This payment is over the wallet's limits, so no approval prompt was shown and nothing was paid. Don't retry it — tell the user."
            )
        } else {
            tf!(
                "{why}. 한도와 대조할 수 없어 승인 창을 띄우지 않았어요 — 아무것도 결제하지 않았습니다. 사용자에게 알리세요.",
                "{why}. This payment couldn't be checked against the limits, so no approval prompt was shown and nothing was paid. Tell the user."
            )
        },
        x402: None,
        mandate_id: None,
    });
}
