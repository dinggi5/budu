// 결제 승인 IPC + AI 연결 배지.
//
// AI 에이전트가 MCP로 결제를 "요청"하면, 별도 프로세스인 MCP 서버가 ~/.budu에 요청 파일을
// 쓴다. GUI 앱(이 프로세스)이 1초마다 폴링해 발견 → 승인 시트 → 사용자가 비번 입력 → x402 결제
// 서명(x402/mod.rs) → 결과 파일 작성 → MCP가 읽어 판매자에 다시 요청하고 에이전트에 반환.
//
// 핵심 보안: 비번은 절대 요청/결과 파일이나 MCP에 들어가지 않는다. 키 접근(서명)은 오직 이
// GUI 프로세스만 한다 → MCP는 "요청"만, 승인은 사람이. 잠금·한도·내역은 모든 승인 경로가
// 같은 `x402::do_sign_x402` 를 거치므로 자동 적용된다.

use crate::i18n::{tf, ts};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::policy::SvmSigned;
use crate::store::{budu_dir, now_secs, write_json};
use crate::x402::sign_x402_payment;

mod arbiter;
mod attempts;
mod precheck;
mod risk;
mod types;
mod watchdog;

pub(crate) use arbiter::{approval_in_flight, begin_approval, finish_approval};
use arbiter::{in_flight_message, refuse_outside_mandate, APPROVAL_ARBITER};
#[cfg(test)]
use arbiter::ApprovalGuard;
use attempts::*;
use precheck::refuse_over_limit;
pub(crate) use risk::{assess, holds_autopay, holds_job, Risk};
pub(crate) use types::{
    ensure_request_account, ensure_request_chain, lease_dead, live_request, read_request,
    request_account_index, resolve_request, same_request, secs_left, AgentStatus, PaymentRequest,
    PaymentResult,
};
use types::{
    changed_message, heartbeat_path, lease_lapsed, mcp_alive_path, request_path, supported_kinds,
    Heartbeat, McpAlive, APPROVAL_WINDOW_SECS, STALE_GRACE_SECS,
};
#[cfg(test)]
use types::{is_stale, owns_pending, result_path};
pub(crate) use watchdog::spawn_watchdog;
use watchdog::LAST_POLL;

/// GUI가 1초마다 폴링한다. 대기 요청을 돌려준다.
///
/// **하트비트는 여기서 찍지 않는다**. WebView 의 타이머는 창이 숨은 채 5분이 지나면
/// 멎어서 하트비트가 같이 멎었고,
/// 그동안 MCP 가 결제를 「앱이 실행 중이 아니에요」로 거절했다 — 앱은 멀쩡히 떠 있는데도.
/// 지금은 러스트 스레드(watchdog)가 찍고, 이 커맨드는 **프론트가 아직 깨어 있다는 표식**만
/// 남긴다. watchdog 이 그 표식을 보고 "WebView 가 잠들었는지"를 판단한다.
///
/// **표식은 승인 창(`appwin::APPROVER` = 큰 창)이 부를 때만 남긴다**. 팝오버도
/// 「승인하러 가기」 띠 때문에 이 커맨드를 부르는데, 팝오버는 승인을 안 한다 — 그 폴링이 표식을 갱신하면 큰 창
/// 웹뷰가 잠든 동안에도 watchdog 이 「프론트가 깨어 있다」고 보고 큰 창을 안 깨워, 결제가 아무도 안 보는 채로
/// 5분을 흘려보낸다. 고정·창 전 한도 검사도 승인 창의 폴링에서만.
#[tauri::command]
pub(crate) fn get_pending_request(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Option<PaymentRequest> {
    if window.label() != crate::appwin::APPROVER {
        return live_request();
    }
    LAST_POLL.store(now_secs(), Ordering::Relaxed);
    // 한도를 넘는 요청은 모달이 뜨기 전에 돌려보낸다. 자율 결제도 이 폴링이 고르므로 같이 막힌다.
    refuse_over_limit();
    // 파일은 한 번만 읽고 그 값으로 둘 다 정한다 — 두 번 읽으면 그 사이에 요청이
    // 생기거나 사라질 때 한 폴링 안에서 "모달은 뜨는데 고정은 꺼진" 상태가 나온다.
    let pending = live_request();
    // 승인 대기 여부에 맞춰 "항상 위" 고정을 매 초 다시 맞춘다.
    // raise/release 커맨드는 프론트에서 비동기로 날아와 도착 순서가 뒤집힐 수 있는데,
    // 이 폴링이 상태에서 다시 파생시키므로 어긋나도 1초 안에 스스로 고쳐진다.
    crate::appwin::set_pinned(&app, crate::appwin::should_pin(&app, pending.as_ref()));
    pending
}

/// 승인 창이 묻는다 — 늘 켜져 있는 안전장치(연타 차단 · 판매자 주소 고정)가 이 요청에 건 경고들(`ipc/risk.rs`).
#[tauri::command]
pub(crate) fn payment_risks(id: String) -> Vec<Risk> {
    risk::risks_of_pending(&id)
}

/// 결제 요청을 승인한다 — 비번으로 키를 열어 x402 결제에 서명하고 결과를 기록한다.
/// `sign_x402_payment` 를 거치므로 긴급잠금·한도·거래내역이 자동 적용된다.
/// 실패(비번 오류·잠금·한도 등) 시엔 요청을 치우지 않는다 → 팝업에서 재시도하거나 거부할 수 있다.
#[tauri::command]
pub(crate) async fn approve_payment(
    id: String,
    password: String,
    job_budget: Option<String>,
    seen: PaymentRequest,
    job_base: Option<String>,
) -> Result<PaymentResult, String> {
    let req = read_request().ok_or(ts!(
        "대기 중인 결제 요청이 없습니다",
        "There's no payment request waiting"
    ))?;
    if req.id != id {
        return Err(ts!(
            "요청 ID가 일치하지 않습니다",
            "That request ID doesn't match"
        )
        .into());
    }
    // 🔴 사람이 본 요청 그대로인가 — 요청 파일은 아무나 쓸 수 있어서, 승인 창이 떠 있는 사이 **같은 id** 로 받는 곳·금액을
    // 바꿔 넣으면 화면은 옛 내용을 보이고 서명은 새 파일로 나갔다. 창이 그린 요청 전체를 받아 파일과 대조한다.
    // (잠금 안에서 한 번 더 — `begin_approval`.)
    if !same_request(&seen, &req) {
        return Err(changed_message());
    }
    ensure_request_chain(&req)?; // 요청 시점 체인 ≠ 현재 체인이면 거부(메인넷 오발사 차단)
    ensure_request_account(&req)?; // 요청 시점 계정 ≠ 현재 계정이면 거부
    // 누가 보냈나 — 서명이 틀리면 거절. 위임장 밖이면(창이 뜬 뒤 예산이 줄었을 수 있다) 서명하지 않는다 — 서명 직전에도 다시 본다.
    let who = crate::agents::who(&req)?;
    let units = crate::job::usdc_units(&req.amount).unwrap_or(u64::MAX);
    if let Err(deny) = who.check_reason(&req.to, units) {
        return Err(refuse_outside_mandate(&req, &who, &deny));
    }
    // 프로젝트 예산은 그 예산을 연 등록 에이전트 키에 묶인다 — 키가 없거나 등록 안 된 키로는 예산을 열지 않는다(해당 결제만은 된다).
    let agent_key = crate::agents::grant_key(&req).ok().flatten();
    if job_budget.is_some() && agent_key.is_none() {
        return Err(ts!(
            "등록된 AI 에이전트 키가 없어 프로젝트 예산을 열 수 없습니다. «해당 결제만» 으로 승인하거나, AI 연결 화면에서 이 AI를 다시 등록하십시오.",
            "No registered agent key is present, so a project budget can't be opened. Approve «Just this one», or re-register the AI in Connect an AI."
        )
        .into());
    }
    if job_budget.is_some() && !req.taint_clear() {
        return Err(if !req.tainted_from.is_empty() {
            ts!(
                "외부 응답에서 이어진 결제 요청에서는 프로젝트 예산을 열거나 확대할 수 없습니다. «이 결제만» 으로 승인하십시오.",
                "A project budget can't be opened or expanded from a payment chained from an external response. Approve «Just this one» instead."
            )
        } else {
            ts!(
                "출처 검증 정보가 없는 구버전 요청에서는 프로젝트 예산을 열 수 없습니다. «이 결제만» 으로 승인하십시오.",
                "A project budget can't be opened from a legacy request without origin-tracking verification. Approve «Just this one» instead."
            )
        }
        .into());
    }
    // 작업 예산은 **서명 전에** 검사한다 — 틀린 예산이면 아무것도 서명하지 않는다.
    let budget = job_budget
        .as_deref()
        .map(|b| crate::job::check_budget(&req.job, b, &req.amount))
        .transpose()?;

    // 🔴 **여기서부터 계정을 못박는다**. 위 검사는 *그 순간*만 본다 — 아래 비번 검증·
    // RPC 왕복 사이에 사용자가 계정을 바꾸면 `unlock_signer` 가 **그때 활성인 계정의 키**로
    // 서명하고 내역도 그 계정 파일에 적힌다. 요청의 계정으로 작업 전체를 묶으면 그 창이 사라진다.
    // 🔴 **체인도 여기서 못박는다**. 안쪽 do_* 에 맡기면 위 검사와 그 고정 사이의 비번 복호화 틈에
    // 설정에서 체인을 바꿀 때 **바뀐** 체인이 고정된다 — 연습용으로 만든 요청이 메인넷에서 서명된다.
    // 자율 경로(session/mod.rs)와 같은 모양: 요청의 체인으로 작업 전체를 묶는다(0 = 옛 미각인 요청 → 지금 체인).
    let chain = if req.chain_id != 0 {
        req.chain_id
    } else {
        crate::chain::active_chain().chain_id
    };
    // 예산을 고를 때 본 «이미 쓴 돈» 이 지금도 같은가 — 창이 떠 있는 사이 예산이 끝나거나 시간이 지나면
    // «총 0.20(쓴 0.18 포함)» 으로 고른 예산이 0 부터 새로 열려 사람이 허락한 것보다 더 쓸 수 있었다.
    let seen = match budget {
        None => None, // «이 결제만» — 예산을 열지 않으니 기준이 필요 없다
        Some(_) => match crate::job::seen_generation(
            &req.job,
            chain,
            &req.from,
            agent_key.as_deref(),
            job_base.as_deref(),
        ) {
            Some(n) => Some(n),
            None => {
                return Err(ts!(
                    "그 사이 프로젝트 예산이 바뀌었습니다. 바뀐 예산을 확인하고 다시 승인해 주십시오. 아무것도 결제하지 않았습니다.",
                    "The project budget changed in the meantime. Check the updated budget and approve again. Nothing was paid."
                )
                .into())
            }
        },
    };
    let lock_gen = crate::session::lock_gen();
    let pinned = request_account_index(&req);
    crate::chain::with_pinned_chain(
        chain,
        crate::wallet::with_pinned_account(
            pinned,
            Box::pin(approve_pinned(req, password, budget, seen, who, agent_key, lock_gen)),
        ),
    )
    .await
}

/// 계정이 고정된 채로 도는 승인 본체 — 서명 키·내역 파일이 모두 요청의 계정을 본다.
async fn approve_pinned(
    req: PaymentRequest,
    password: String,
    budget: Option<u64>,
    seen: Option<Option<u64>>,
    who: crate::agents::Who,
    agent_key: Option<String>,
    lock_gen: u64,
) -> Result<PaymentResult, String> {
    // 여기서부터는 돈이 나갈 수 있는 구간 — 감시 스레드가 이 요청을 실패로 끝내면 안 된다.
    // (감시 스레드가 이미 끝낸 뒤면 여기서 거절된다 — 그 경우 상대는 재시도했을 수 있다.)
    let _in_flight = begin_approval(&req)?;
    let outcome = approve_kind(&req, password, budget.is_some(), who).await;
    // 작업 예산 — 서명이 됐을 때만 연다/더한다. 단 서명 도중 자리비움 잠금·수동 잠금이 걸렸으면
    // 새 프로젝트 예산과 메모리 키를 설치하지 않는다.
    let outcome = outcome.map(|(r, phrase)| {
        if r.status == "approved" {
            let still_unlocked = crate::session::lock_gen() == lock_gen;
            crate::job::after_human_approval(
                &req.job,
                crate::chain::active_chain().chain_id,
                &req.from,
                &req.to,
                &req.amount,
                r.x402.as_ref().map(|p| p.signature.as_str()).unwrap_or_default(),
                if still_unlocked { budget } else { None },
                if still_unlocked { phrase } else { None },
                seen,
                agent_key.clone(),
            );
        }
        r
    });
    finish_approval(&req, outcome)
}

/// kind 에 따라 처리한다. 둘 다 잠금·한도·내역을 자동 적용한다(같은 하부 함수 재사용).
/// `Err` = 확실히 안 나감(요청 유지 → 팝업에서 재시도/거부 가능). 불명은 `Ok(status: "unknown")`.
async fn approve_kind(
    req: &PaymentRequest,
    password: String,
    keep_key: bool,
    who: crate::agents::Who,
) -> Result<(PaymentResult, Option<zeroize::Zeroizing<String>>), String> {
    use crate::policy::KIND_X402;
    match req.kind.as_str() {
        // x402 솔라나: 트랜잭션을 조립해 우리 몫만 부분 서명한다(페이실리테이터가 수수료 서명을 더해 정산).
        KIND_X402 => {
            // x402 서명은 언제나 USDC 다 — 다른 토큰 표시로 온 요청을 화면만 믿고 서명하지 않는다
            // (자율·작업 예산 경로는 이미 USDC 만 받는다).
            if req.token != "USDC" {
                return Err(ts!(
                    "USDC 가 아닌 결제 요청이라 서명하지 않았습니다. 아무것도 결제하지 않았습니다.",
                    "This request isn't in USDC, so nothing was signed or paid."
                )
                .into());
            }
            let terms = req.svm.clone().ok_or(ts!(
                "결제 조건이 비어 있어 서명하지 않았습니다. 아무것도 결제하지 않았습니다.",
                "The payment terms are missing, so nothing was signed or paid."
            ))?;
            let (payment, phrase) = sign_x402_payment(
                password,
                req.to.clone(),
                req.amount.clone(),
                terms,
                req.resource.clone(),
                req.job.clone(),
                req.biz_meta.clone(),
                keep_key,
                req.taint_clear() && !who.agent.is_empty(),
                who.clone(),
            )
            .await?;
            Ok((
                PaymentResult {
                    id: req.id.clone(),
                    status: "approved".into(),
                    tx_hash: String::new(),
                    detail: String::new(),
                    x402: Some(payment),
                    mandate_id: who.mandate_id_opt(),
                },
                phrase,
            ))
        }
        // 🔴 모르는 kind 는 거절하고 이유를 말한다 — 송금 등으로 떨어뜨리지 않는다.
        other => Err(tf!(
            "이 앱이 모르는 결제 방식입니다({other}). 지갑 앱을 최신 버전으로 업데이트해 주십시오.",
            "This app doesn't know that payment kind ({other}). Please update the wallet app."
        )),
    }
}

/// 결제 요청을 거부한다 — MCP에 "거부됨"을 알리고 대기 요청을 치운다.
///
/// 🔴 **진행 중인 승인이 있으면 거부도 받지 않는다**. 거부는 요청 파일을 치우고
/// 결과 칸에 「거부됨」을 쓴다 — 그게 전송 중인 승인과 겹치면 **돈은 나갔는데 상대는
/// 「거부됨」으로 읽고**, 그 뒤 도착한 진짜 결과는 `resolve_request` 가 조용히 버린다.
/// 지금은 프론트가 이 상황을 안 만들지만(승인 중 버튼 잠금·자율 처리 중 모달 없음),
/// 돈의 경계는 프론트가 아니라 여기다 — 승인과 같은 문을 쓰게 한다.
#[tauri::command]
pub(crate) fn reject_payment(id: String, reason: Option<String>) -> Result<(), String> {
    let req = read_request().ok_or(ts!(
        "대기 중인 결제 요청이 없습니다",
        "There's no payment request waiting"
    ))?;
    if req.id != id {
        return Err(ts!(
            "요청 ID가 일치하지 않습니다",
            "That request ID doesn't match"
        )
        .into());
    }
    // 🔴 판정과 행동을 **한 잠금 안에서** 한다. 보고 나서 놓으면 그 틈에
    // `begin_approval` 이 승인을 시작해, 아래 `resolve_request` 가 「거부됨」을 쓰고 요청을
    // 치운 뒤 **진짜 결제가 체인으로 나간다** — 상대는 거부로 읽고 재시도한다. 감시 스레드가
    // 실패를 적을 때 쓰는 것과 같은 모양이다. `resolve_request` 는 이 잠금을 안 잡으므로
    // 겹쳐 잠길 일이 없다.
    let _lock = APPROVAL_ARBITER.lock().map_err(|_| {
        ts!(
            "거부를 처리할 수 없습니다. 앱을 다시 시작해 주십시오.",
            "Couldn't process the rejection. Please restart the app."
        )
    })?;
    if approval_in_flight() {
        return Err(ts!(
            "결제를 처리하는 중이라 지금은 거부할 수 없습니다. 한참 이대로면 앱을 다시 시작해 주십시오.",
            "That payment is being processed right now, so it can't be rejected — and if it stays this way, restart the app."
        )
        .into());
    }
    match settled_attempt_result(&req.id) {
        Ok(None) => {}
        Ok(Some(r)) => {
            resolve_request(&r)?;
            return Err(ts!(
                "이 결제는 이미 처리돼서 거부할 수 없습니다. 처리 결과를 AI에게 다시 전했습니다 — 내역을 확인하십시오.",
                "This payment was already processed, so it can't be rejected. Its result was passed to the AI again — check the history."
            )
            .into());
        }
        Err(()) => {
            return Err(ts!(
                "이 결제는 나갔는지 확인하지 못한 상태라 거부할 수 없습니다 — 내역을 확인하십시오.",
                "This payment's outcome couldn't be confirmed, so it can't be rejected — check the history."
            )
            .into());
        }
    }
    resolve_request(&PaymentResult {
        id: req.id,
        status: "rejected".into(),
        tx_hash: String::new(),
        detail: reason
            .unwrap_or_else(|| ts!("사용자가 거부했습니다", "Rejected by the user").into()),
        x402: None,
        mandate_id: None,
    })
}

/// AI 에이전트(MCP)가 지금 이 지갑에 연결돼 있는지 알려준다.
/// MCP가 5초마다 하트비트를 쓰므로, 15초 이내면 "연결됨"으로 본다(3회 여유).
#[tauri::command]
pub(crate) fn get_agent_status() -> AgentStatus {
    let alive = mcp_alive_path()
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<McpAlive>(&s).ok());
    match alive {
        Some(a) if now_secs().saturating_sub(a.ts) <= 15 => AgentStatus {
            connected: true,
            client: a.client,
        },
        _ => AgentStatus {
            connected: false,
            client: String::new(),
        },
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod future_size_guard;
