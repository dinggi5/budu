// 자율 결제 — 세션 잠금 해제 + 소액 자동 승인.
//
// 컨셉: 부두 = AI 에이전트 전용 지갑, 사람은 수호자. 매 결제마다 비번을 누르면 자율성이 없다.
// → 보호자가 비번을 "한 번" 입력해 세션을 잠금 해제하면, 그 키를 GUI 프로세스 "메모리에만"
//   (zeroize 보호) 들고 있다가, 자율 한도 이하의 AI 결제 요청은 비번 없이 자동 승인한다.
//
// 보안 불변식:
//   - 키(니모닉)는 디스크에 평문으로 절대 안 나간다. 잠금 해제 동안만 RAM에 존재.
//   - 앱 종료 → 메모리 소멸. 긴급 잠금 → 즉시 소멸(set_locked). 유휴 타임아웃 → 자동 소멸.
//   - 한도 초과는 자율 불가 → 항상 사람 비번(승인 창). 자율 한도 0 = 자율 꺼짐(=기존 동작).
//   - 자율 승인도 do_sign_x402 를 그대로 거치므로 긴급잠금·단일/일일 한도·내역이 동일 적용.

use crate::i18n::ts;
use serde::Serialize;
use std::sync::Mutex;
use zeroize::Zeroizing;

use crate::chain::active_chain;
use crate::ipc::{read_request, PaymentResult};
use crate::keys::SolKeypair;
use crate::limits::parse_usdc_nonneg;
use crate::notify::{auto_pay_notice, show_notification};
use crate::settings::{read_settings, Settings};
use crate::store::now_secs;
use crate::trusted::is_trusted;
use crate::wallet::{read_encrypted, with_pinned_account};
use crate::x402::do_sign_x402;

mod autopay;
use autopay::auto_approve_pinned;
#[cfg(test)]
use autopay::{autopay_held, job_approve, job_held, job_work, within_auto_limit};

/// 자율 승인 불가(세션 잠김·한도 초과·자율 꺼짐) 신호. 프론트가 이걸 보면 사람 승인 모달을 띄운다.
pub(crate) const NEEDS_PASSWORD: &str = "NEEDS_PASSWORD";

/// 세션·작업 예산 잠금이 발생할 때마다 올라가는 세대 번호.
/// RPC 왕복 도중 자리비움 잠금이나 수동 잠금이 걸리면, 뒤늦게 완료된 승인이 새 작업 예산이나 자율 서명을
/// 되살리지 못하게 대조한다.
static LOCK_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn lock_gen() -> u64 {
    LOCK_GEN.load(std::sync::atomic::Ordering::SeqCst)
}

pub(crate) fn bump_lock_gen() {
    LOCK_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// 잠금 해제된 세션 키(니모닉)를 메모리에만 보관한다. 디스크에 절대 쓰지 않는다.
#[derive(Default)]
pub(crate) struct SessionKey(pub(crate) Mutex<Option<SessionInner>>);

pub(crate) struct SessionInner {
    /// 복호화된 12단어 니모닉. Drop 시 메모리를 0으로 지운다(zeroize).
    mnemonic: Zeroizing<String>,
    /// 마지막 자율 결제 시각(유닉스 초). 유휴 타임아웃 계산용.
    last_active: u64,
    /// 잠금 해제 시점의 자동 잠금 시간(초) — 외부에서 `settings.json` 을 편집해 이미 풀린 세션을 연장하지 못하게 고정한다.
    idle_secs: u64,
    /// 잠금 해제 시점의 자리비움 잠금 여부 — 외부에서 꺼도 이미 풀린 세션은 계속 잠긴다.
    lock_on_blur: bool,
}

/// 잠금 해제 시점에 고정한 자동 잠금 시간과 현재 설정 중 더 엄격한(짧은) 쪽.
/// 0 은 무제한이므로 어느 한쪽이라도 0 보다 크면 짧은 쪽을 적용한다.
fn effective_idle_secs(pinned: u64, live: u64) -> u64 {
    match (pinned, live) {
        (0, b) => b,
        (a, 0) => a,
        (a, b) => a.min(b),
    }
}

/// 창이 포커스를 잃었을 때 세션을 잠가야 하는가 — 현재 설정 또는 잠금 해제 시점에 켜져 있었으면 잠근다.
pub(crate) fn should_lock_on_blur(state: &SessionKey) -> bool {
    if read_settings().lock_on_blur {
        return true;
    }
    state
        .0
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|i| i.lock_on_blur))
        .unwrap_or(false)
}

/// 설정의 자동 잠금(분)을 초로 환산한다. 0이면 유휴 잠금 안 함.
/// 깨진 값(수동 편집 등)이면 기본 30분 — 보안 기능의 실패 방향이 "조용히 꺼짐"이면 안 된다.
pub(crate) fn auto_lock_secs(settings: &Settings) -> u64 {
    settings
        .auto_lock_mins
        .trim()
        .parse::<u64>()
        .unwrap_or(30)
        .saturating_mul(60)
}

/// 세션에 보관된 키로 **활성 계정**(작업이 고정했으면 그 계정)의 서명자를 만든다.
/// 세션은 지갑 하나에 하나다 — 비번 한 번이면 어느 계정이든 자율 결제가 된다. 유휴 타임아웃이
/// 지났으면 자동 잠그고 None. 성공 시 마지막 활동 시각을 갱신한다(MutexGuard 는 .await 전에 반드시 해제).
fn session_signer(state: &SessionKey, live_idle_secs: u64) -> Option<SolKeypair> {
    let phrase = {
        let mut g = state.0.lock().ok()?;
        let expired = g
            .as_ref()
            .map(|inner| {
                let idle = effective_idle_secs(inner.idle_secs, live_idle_secs);
                idle > 0 && now_secs().saturating_sub(inner.last_active) > idle
            })
            .unwrap_or(true);
        if expired {
            *g = None;
            return None;
        }
        let inner = g.as_mut()?;
        inner.last_active = now_secs();
        inner.mnemonic.clone()
    };
    crate::wallet::session_signer_for(&phrase).ok()
}

/// 세션이 풀려 있으면 그 니모닉(유휴 시간이 지났으면 잠그고 None). 마지막 활동 시각은 건드리지 않는다 —
/// 설정 보호가 «다시 서명할 수 있나» 를 볼 때 쓴다(명령 인자로 세션을 받지 못하는 곳이라 앱 핸들로 찾는다).
pub(crate) fn peek_phrase() -> Option<Zeroizing<String>> {
    use tauri::Manager as _;
    let app = crate::APP.get()?;
    let state = app.state::<SessionKey>();
    let live_idle = auto_lock_secs(&read_settings());
    let mut g = state.0.lock().ok()?;
    let expired = g
        .as_ref()
        .map(|inner| {
            let idle = effective_idle_secs(inner.idle_secs, live_idle);
            idle > 0 && now_secs().saturating_sub(inner.last_active) > idle
        })
        .unwrap_or(true);
    if expired {
        *g = None;
        return None;
    }
    g.as_ref().map(|inner| inner.mnemonic.clone())
}

/// 비번으로 세션을 잠금 해제한다 — 복호화한 니모닉을 메모리에만 보관(디스크 X).
/// 이후 자율 한도 이하 결제는 비번 없이 자동 승인된다. 비번이 틀리면 복호화에서 거부.
#[tauri::command]
pub(crate) fn unlock_session(
    password: String,
    session: tauri::State<'_, SessionKey>,
) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let w = read_encrypted()?;
    let (phrase, marked) = crate::wallet::decrypt_wallet_marked(&w, &password)?; // 비번 검증(틀리면 GCM 실패)
    // 설정 보호 — 처음이면 지금 값으로 세우고, 앱 밖에서 느슨해졌으면 팝업. 지갑 파일 표시(v4)는 그 결과를 따른다.
    let protect = crate::seal_store::on_unlock(&phrase, marked);
    crate::wallet::maybe_upgrade_kdf(&w, &phrase, &password, marked, protect); // 옛 KDF(v2)면 v3로, 보호를 세웠으면 v4로
    let settings = read_settings();
    let mut g = session
        .0
        .lock()
        .map_err(|_| ts!("세션 상태 잠금 실패", "Couldn't read the session state").to_string())?;
    *g = Some(SessionInner {
        mnemonic: phrase,
        last_active: now_secs(),
        idle_secs: auto_lock_secs(&settings),
        lock_on_blur: settings.lock_on_blur,
    });
    Ok(())
}

/// 세션을 수동으로 잠근다 — 메모리의 키를 즉시 소멸시킨다.
#[tauri::command]
pub(crate) fn lock_session(session: tauri::State<'_, SessionKey>) {
    let _gate = crate::lock::lock_gate();
    bump_lock_gen();
    if let Ok(mut g) = session.0.lock() {
        *g = None;
    }
    crate::job::clear(); // 작업 예산의 키도 같이 버린다
}

/// 프론트로 주는 자율 결제 세션 상태.
#[derive(Serialize)]
pub(crate) struct SessionStatus {
    /// 세션이 잠금 해제돼 있는지(=자율 결제 가능).
    unlocked: bool,
    /// 자동 잠금까지 남은 초. 유휴 타임아웃 0이거나 잠겨 있으면 0.
    remaining_secs: u64,
    /// 자율 결제 한도(USDC, 십진수). "0"이면 자율 결제 꺼짐.
    auto_limit: String,
}

/// 세션 상태를 알려준다(프론트 1초 폴링). 유휴 타임아웃이 지났으면 여기서도 자동 잠근다.
/// 단순 조회이므로 last_active 는 갱신하지 않는다(폴링이 세션을 영원히 살리지 않게).
#[tauri::command]
pub(crate) fn session_status(session: tauri::State<'_, SessionKey>) -> SessionStatus {
    let settings = read_settings();
    let live_idle = auto_lock_secs(&settings);
    let (unlocked, remaining) = match session.0.lock() {
        Ok(mut g) => match g.as_ref() {
            Some(inner) => {
                let idle = effective_idle_secs(inner.idle_secs, live_idle);
                let elapsed = now_secs().saturating_sub(inner.last_active);
                if idle > 0 && elapsed > idle {
                    *g = None; // 유휴 → 자동 잠금
                    bump_lock_gen();
                    (false, 0)
                } else {
                    let rem = if idle > 0 {
                        idle.saturating_sub(elapsed)
                    } else {
                        0
                    };
                    (true, rem)
                }
            }
            None => (false, 0),
        },
        Err(_) => (false, 0),
    };
    SessionStatus {
        unlocked,
        remaining_secs: remaining,
        auto_limit: settings.auto_approve_usdc,
    }
}

/// 대기 중인 AI 결제 요청을 "자율 승인"으로 처리 시도한다(비번 없이).
/// 자율 불가(세션 잠김·한도 초과·자율 꺼짐·ETH 송금)면 NEEDS_PASSWORD 를 돌려준다
/// → 프론트가 사람 승인 모달을 띄운다. do_* 가 긴급잠금·한도·내역을 그대로 적용한다.
#[tauri::command]
pub(crate) async fn auto_approve_payment(
    id: String,
    session: tauri::State<'_, SessionKey>,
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
    crate::ipc::ensure_request_chain(&req)?; // 요청 시점 체인 ≠ 현재 체인이면 거부(자율 경로도 동일)
    crate::ipc::ensure_request_account(&req)?; // 요청 시점 계정 ≠ 현재 계정이면 거부

    // 🔴 **여기서부터 체인을 못박는다**. 위 검사는 *그 순간*만 본다 —
    // 그 뒤로 잔액 조회·서명·전송에 `.await` 가 여러 번 있고, 그동안 사용자가 네트워크를 바꾸면
    // 서명 경로가 **그때 활성인 체인**을 고정해 버린다. 즉 데브넷에서 만들어진 자율 결제가
    // 비번 없이 **메인넷에서 서명될 수 있다** — 요청-체인 가드가 있으나 마나가 된다.
    // 작업 전체를 요청의 체인으로 묶으면 그 창이 사라진다(안쪽 do_* 의 고정은 같은 값이 된다).
    // chain_id 0 = 옛 미각인 요청 → 예전대로 활성 체인을 쓴다.
    let pinned = if req.chain_id != 0 {
        req.chain_id
    } else {
        active_chain().chain_id
    };
    // 계정도 같은 이유로 못박는다 — 자율 경로는 창이 없어 사용자가 계정을 바꾸는 사이에
    // 조용히 지나간다. 요청의 계정으로 묶으면 세션 키에서 파생하는 서명자와 내역 파일이 그 계정이다.
    let account = crate::ipc::request_account_index(&req);
    crate::chain::with_pinned_chain(
        pinned,
        with_pinned_account(account, auto_approve_pinned(req, session)),
    )
    .await
}

#[cfg(test)]
mod tests;
