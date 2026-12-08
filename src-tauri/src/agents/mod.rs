// 에이전트 등록부 · 위임장 — GUI 쪽(형식·검증은 `budu-shared/agent_shared.rs`).
//
// 불변식:
//   - 🔴 **위임장은 울타리다.** 위임장이 있는 에이전트의 결제가 그 밖(판매자·예산·하루 한도·만료)이면 승인 창 없이 거절하고
//     사람에게 알림으로 알린다. 안이면 지금 규칙(승인 창 · 프로젝트 예산 · 자율 결제)을 **그대로** 따른다 —
//     위임장이 비밀번호 없이 돈이 나가는 길을 새로 열지 않는다.
//   - 위임장은 사람이 비밀번호로만 쓴다(지갑 키 서명). 덧붙이기만 하는 파일 `mandates[-체인].jsonl`, 마지막 판이 지금 것.
//   - 위임장은 **에이전트 키**에 묶인다. 키를 회수(지움)하거나 다시 만들면 옛 위임장은 아무 요청에도 안 맞는다.
//   - 키 없는 요청(옛 사이드카·다시 등록 안 한 AI)은 막지 않되 늘 사람에게 묻는다 — 자율 결제를 안 타고,
//     키 없이 연 프로젝트 예산만 덮는다. 다음 버전에서 거절로 바꾼다.
//   - 서명이 틀린 요청(키는 있는데 서명이 안 맞음)은 누가 요청을 고친 것이다 — 창 없이 거절.

use crate::agent_shared::{self as a, MandateBody, SignedNote};
use crate::i18n::{tf, ts};
use crate::ipc::PaymentRequest;
use crate::store::{budu_dir, now_secs, write_json};
use serde::Serialize;
use std::io::Write as _;
use std::path::PathBuf;

mod mandate;
mod registry;
mod verdict;
mod view;
pub(crate) use mandate::*;
pub(crate) use registry::*;
pub(crate) use verdict::*;
pub(crate) use view::*;
use zeroize::Zeroizing;

/// 등록부를 고치는 건 한 번에 하나(등록 버튼 두 개가 겹쳐도 한쪽 키가 사라지지 않게).
static REG: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// 위임장 쓰기 한 번에 하나 — 사슬의 앞 판 읽기부터 덧붙이기(끊긴 조각 잘라 내기 포함)까지. 겹치면 한쪽이 잘라 낸 자리를
/// 다른 쪽이 또 잘라 막 쓴 줄을 지우거나, 두 판이 같은 `prev` 를 물어 한쪽이 조용히 버려진다.
static MANDATE_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 손으로 등록하는 경우(CLI 를 못 찾음) — 명령을 복사할 때 키를 먼저 만들어 둔다. 공개키 끝 4자를 돌려준다.
#[tauri::command]
pub(crate) fn prepare_agent_key(id: String) -> Result<String, String> {
    ensure_key(&id).map(|pk| a::key_tail(&pk))
}

/// «키 회수» — 키 파일과 등록을 지운다. 떠 있는 사이드카도 다음 요청부터 키 없는 연결이 되고, 이 키의 위임장은 풀린다.
/// 설정 보호가 서 있고 잠겨 있으면 비밀번호부터(회수도 서명에 남아야 앱 밖에서 되살린 등록을 가려낸다). 다시 쓰려면 AI 연결 화면에서 «다시 등록».
#[tauri::command]
pub(crate) fn revoke_agent_key(id: String) -> Result<(), String> {
    if !a::agent_id_ok(&id) {
        return Err(tf!("모르는 AI 이름입니다: {id}", "Unknown AI name: {id}"));
    }
    let change = crate::seal_store::Change::begin(
        |v| {
            v.agents.remove(&id);
        },
        None,
    )?;
    let _g = reg_lock();
    let dir = budu_dir()?;
    let mut reg = read_registry_strict(&dir)?;
    reg.agents.retain(|e| e.id != id);
    write_json(a::registry_path(&dir), &reg)?;
    if let Some(p) = a::key_path(&dir, &id) {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(tf!("키 파일을 지우지 못했습니다: {e}", "Couldn't delete the key file: {e}")),
        }
    }
    drop(_g);
    change.done();
    Ok(())
}

/// 위임장을 쓰거나 바꾼다(비밀번호 → 지갑 키 서명). 금액은 십진 USDC, 빈 값·0 = 제한 없음. `expires_days` 0 = 만료 없음.
#[tauri::command]
pub(crate) async fn set_mandate(
    agent: String,
    password: String,
    budget: String,
    daily: String,
    sellers: Vec<String>,
    expires_days: u64,
    preserve_expires_at: Option<u64>,
) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let reg = registry();
    let Some(agent_key) = reg.key_of(&agent).map(String::from) else {
        return Err(ts!("먼저 이 AI를 등록하십시오.", "Register this AI first.").into());
    };
    let to_units = |s: &str| -> Result<String, String> {
        let s = s.trim();
        if s.is_empty() {
            return Ok("0".into());
        }
        crate::job::usdc_units(s)
            .map(|u| u.to_string())
            .ok_or_else(|| tf!("금액이 올바르지 않습니다: {s}", "That amount isn't valid: {s}"))
    };
    let budget = to_units(&budget)?;
    let daily = to_units(&daily)?;
    let sellers = clean_sellers(&sellers)?;
    if expires_days > 3650 {
        return Err(ts!("기간이 너무 깁니다", "That period is too long").into());
    }
    write_mandate(&password, &agent, &agent_key, budget, daily, sellers, expires_days, preserve_expires_at, false)
}

/// 위임장을 끝낸다(끝낸 판을 서명해 덧붙인다). 이 뒤로 이 AI는 위임장 없이 지갑 한도만 받는다.
#[tauri::command]
pub(crate) async fn end_mandate(agent: String, password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let reg = registry();
    let agent_key = reg.key_of(&agent).unwrap_or_default().to_string();
    write_mandate(&password, &agent, &agent_key, "0".into(), "0".into(), Vec::new(), 0, None, true)
}

/// AI 연결 화면의 목록 — 부두가 등록을 대행하는 AI마다 한 줄.
#[tauri::command]
pub(crate) fn get_agents() -> Vec<AgentView> {
    let reg = registry();
    let chain_id = crate::chain::active_chain().chain_id;
    let from = crate::wallet::active_account().map(|a| a.address).unwrap_or_default();
    a::AGENTS.iter().map(|id| view(id, &reg, chain_id, from.trim())).collect()
}

/// 승인 창 한 줄 — 이 요청을 누가 보냈나.
#[derive(Serialize)]
pub(crate) struct RequestAgentView {
    /// "registered" | "unregistered" | "keyless" | "bad"
    state: &'static str,
    id: String,
    key_tail: String,
    /// 위임장이 있고 이 결제가 지금 그 안이면 그 id(창에 «위임장 안» 표시).
    mandate: String,
}

#[tauri::command]
pub(crate) fn get_request_agent(id: String) -> Option<RequestAgentView> {
    let req = crate::ipc::read_request().filter(|r| r.id == id)?;
    Some(match verdict(&req) {
        Verdict::Keyless => RequestAgentView { state: "keyless", id: String::new(), key_tail: String::new(), mandate: String::new() },
        Verdict::BadSig => RequestAgentView { state: "bad", id: String::new(), key_tail: String::new(), mandate: String::new() },
        Verdict::Unregistered { id, pubkey } => {
            RequestAgentView { state: "unregistered", id, key_tail: a::key_tail(&pubkey), mandate: String::new() }
        }
        Verdict::Registered { id, pubkey } => {
            let w = who(&req).unwrap_or_default();
            let units = crate::job::usdc_units(&req.amount).unwrap_or(u64::MAX);
            let inside = w.mandate.is_some() && w.check(&req.to, units).is_ok();
            let mandate = if inside { w.mandate_id().to_string() } else { String::new() };
            RequestAgentView { state: "registered", id, key_tail: a::key_tail(&pubkey), mandate }
        }
    })
}

/// 영수증 검증 — 위임장·영수증 원문(JSON)을 받아 «사람이 서명한 범위 안의 결제» 인가. 검증 페이지(신원 단계)가 같은 판정을 쓴다.
#[derive(Serialize)]
pub(crate) struct ReceiptCheck {
    ok: bool,
    reason: String,
    agent: String,
    url: String,
    sha256: String,
    amount: String,
    budget: String,
}

#[tauri::command]
pub(crate) fn verify_receipt(mandate: String, receipt: String) -> ReceiptCheck {
    let parse = |s: &str| serde_json::from_str::<SignedNote>(s).ok();
    let (Some(m), Some(r)) = (parse(&mandate), parse(&receipt)) else {
        return ReceiptCheck {
            ok: false,
            reason: "format".into(),
            agent: String::new(),
            url: String::new(),
            sha256: String::new(),
            amount: String::new(),
            budget: String::new(),
        };
    };
    match a::receipt_within(&m, &r) {
        Ok((m, r)) => ReceiptCheck {
            ok: true,
            reason: String::new(),
            agent: r.agent,
            url: r.url,
            sha256: r.sha256,
            amount: fmt_units(units(&r.amount)),
            budget: fmt_units(units(&m.budget)),
        },
        Err(why) => ReceiptCheck {
            ok: false,
            reason: why.into(),
            agent: String::new(),
            url: String::new(),
            sha256: String::new(),
            amount: String::new(),
            budget: String::new(),
        },
    }
}

#[cfg(test)]
mod tests;
