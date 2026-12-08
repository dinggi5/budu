// 작업 예산 — 자율 승인 세션(`session/mod.rs`)을 **작업 하나**로 좁힌 것.
//
// 사람이 승인 창에서 «이 작업 전체를 N USDC 까지» 를 고르고 비번을 넣으면, 그 키를 GUI 프로세스 **메모리에만** 들고
// 같은 작업 이름표 · 이미 승인한 판매자 · 남은 예산 · 시간 상한 안의 다음 결제를 비번 없이 서명한다.
//
// 불변식:
//   - 🔴 예산은 **사람만** 연다 — 승인 창의 비번 승인에서만 생긴다. AI가 보낸 `job` 문자열은 이름표일 뿐이다.
//   - 키는 디스크에 안 나간다(zeroize). 앱 종료·긴급 잠금·수동 세션 잠금·자리비움 잠금·시간 상한이면 소멸.
//     「작업 끝내기」 는 «다시 열기» 를 위해 `RESUME_SECS`(또는 시간 상한 중 먼저 오는 것)까지만 들고 있다가 버린다.
//     시간 상한 = 설정의 자동 잠금(마지막 사용부터). 0 이면 시간으로는 안 닫힌다(예산 상한·끝내기·잠금·앱 종료만).
//   - 예산을 돌려주는 건 **그 예산에 실제로 넣은 서명**만이다 — 이름이 같다고 다른 결제의 만료로 예산을 늘리지 않는다.
//   - 작업 예산 결제도 `do_sign_x402` 를 그대로 거친다 — 긴급 잠금 · 건당/일일 한도 · 내역 · 자체 검증이 같다.
//   - 예산 차감은 서명 **전에** 잡고(두 결제가 겹쳐도 예산을 넘지 않게), 서명이 안 됐으면(Err = 확실히 안 나감) 돌려준다.
//   - 한 번에 작업 하나 — 새 작업에 예산을 열면 앞의 것은 닫힌다(데모 범위, 메뉴바 한 줄).

use crate::i18n::ts;
use serde::Serialize;
use std::sync::Mutex;
use zeroize::Zeroizing;

use crate::store::now_secs;

mod grant;
pub(crate) use grant::{
    attach, claim, clear, covers, fmt_units, release_claim, release_signature, sweep, usdc_units,
};
use grant::{ended, expire, guard, idle_secs, resumable, Ended, Grant, NEXT_GENERATION};
#[cfg(test)]
use grant::idle_over_at;

/// 승인 창에서 고른 예산이 이 결제에 쓸 수 있는 값인지 — **서명 전에** 본다(틀렸으면 아무것도 서명하지 않는다).
pub(crate) fn check_budget(job: &str, budget_usdc: &str, amount_usdc: &str) -> Result<u64, String> {
    if crate::policy::clip_job(job).is_empty() {
        return Err(ts!(
            "프로젝트 이름이 없는 결제라 프로젝트 예산을 열 수 없습니다. 아무것도 결제하지 않았습니다.",
            "This payment has no project name, so a project budget can't be set. Nothing was paid."
        )
        .into());
    }
    let budget = usdc_units(budget_usdc).filter(|b| *b > 0).ok_or_else(|| {
        ts!(
            "프로젝트 예산은 0보다 큰 USDC 금액이어야 합니다(소수 6자리까지). 아무것도 결제하지 않았습니다.",
            "The project budget must be a USDC amount above 0 (up to 6 decimals). Nothing was paid."
        )
        .to_string()
    })?;
    let amount = usdc_units(amount_usdc).unwrap_or(u64::MAX);
    if budget < amount {
        return Err(ts!(
            "프로젝트 예산이 이 결제 금액보다 작습니다. 아무것도 결제하지 않았습니다.",
            "The project budget is smaller than this payment. Nothing was paid."
        )
        .into());
    }
    Ok(budget)
}

/// 사람이 비번으로 승인한 결제가 서명된 **뒤** — 작업 예산을 열거나(같은 작업이면 늘리고) 이 결제를 예산에 넣는다.
/// `budget` = Some(사람이 고른 예산, base unit) 이면 열기/늘리기, None 이면 «이 결제만» — 같은 작업의 열린 예산이 있으면
/// 그 사용액에만 더한다(판매자는 안 더한다: 사람이 «이번만» 이라고 했다).
///
/// `seen` = 사람이 예산을 고를 때 본 것(`seen_generation` 이 승인 직전에 확인한 그것). `Some(Some(n))` = 번호 n 의 열린 예산을 봤다,
/// `Some(None)` = 열린 예산이 없는 걸 봤다, `None` = «이 결제만»(기준이 필요 없다).
/// 본 것과 지금이 다르면 — 본 예산이 끝나거나 시간이 지났거나 다른 번호로 바뀌었거나, 없던 예산이 그 사이 «다시 열기» 로 생겼으면 —
/// **열기·늘리기를 하지 않는다** —
/// «총 0.23(쓴 0.18 포함)» 으로 고른 금액이 0.05 부터 새로 열리면 사람이 끝낸 예산이 되살아나 허락한 것보다 더 쓸 수 있다.
/// 서명은 이미 나갔으니 이 결제는 «이 결제만» 으로 적는다(닫힌 쪽).
/// 따로 알리지 않는다: 이 틈을 만드는 건 사람이 서명 중에 누른 «끝내기»(그가 원한 결과)나 시간 상한이고, 다음 결제의 승인 창이
/// «열린 예산 없음» 으로 뜨니 사람이 그 자리에서 본다.
#[allow(clippy::too_many_arguments)]
pub(crate) fn after_human_approval(
    job: &str,
    chain_id: u64,
    from: &str,
    to: &str,
    amount_usdc: &str,
    signature: &str,
    budget: Option<u64>,
    phrase: Option<Zeroizing<String>>,
    seen: Option<Option<u64>>,
    agent_key: Option<String>,
) {
    let job = crate::policy::clip_job(job);
    if job.is_empty() {
        return;
    }
    let amount = usdc_units(amount_usdc).unwrap_or(0);
    let mut g = guard();
    // 시간이 지난 예산은 감시 스레드(1초 주기)를 기다리지 않고 여기서 치운다 — 남아 있으면 «같은 예산» 으로 보여 되살아난다.
    expire(&mut g, idle_secs());
    let same = g.as_ref().is_some_and(|x| {
        x.job == job && x.chain_id == chain_id && x.from == from.trim() && x.agent_key == agent_key
    });
    // 본 예산이 사라졌거나 다른 번호로 바뀌었으면 열기·늘리기를 하지 않는다(위 설명). 키도 받지 않는다 — 아래 `_` 갈래로.
    let as_seen = match seen {
        None => true,
        Some(None) => !same,
        Some(Some(n)) => same && g.as_ref().is_some_and(|x| x.generation == n),
    };
    let (budget, phrase) = if as_seen {
        (budget, phrase)
    } else {
        (None, None)
    };
    match (budget, phrase) {
        (Some(budget), Some(mnemonic)) => {
            let now = now_secs();
            if same {
                let x = g.as_mut().expect("same 이면 있다");
                x.budget = budget;
                x.spent = x.spent.saturating_add(amount);
                if !x.sellers.iter().any(|s| s == to.trim()) {
                    x.sellers.push(to.trim().to_string());
                }
                x.last_active = now;
                x.mnemonic = mnemonic;
                if !signature.is_empty() {
                    x.charged.push((signature.to_string(), amount));
                }
            } else {
                *ended() = None; // 새 예산이 열렸다 — 끝낸 예산은 되돌릴 일이 없다(키를 오래 들고 있지 않게)
                *g = Some(Grant {
                    generation: NEXT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                    job,
                    chain_id,
                    from: from.trim().to_string(),
                    budget,
                    spent: amount,
                    sellers: vec![to.trim().to_string()],
                    last_active: now,
                    mnemonic,
                    charged: if signature.is_empty() {
                        Vec::new()
                    } else {
                        vec![(signature.to_string(), amount)]
                    },
                    agent_key,
                });
            }
        }
        _ => {
            let add = |x: &mut Grant| {
                x.spent = x.spent.saturating_add(amount);
                if !signature.is_empty() {
                    x.charged.push((signature.to_string(), amount));
                }
            };
            if same {
                add(g.as_mut().expect("same 이면 있다"));
            } else if let Some(e) = ended().as_mut().filter(|e| {
                e.grant.job == job
                    && e.grant.chain_id == chain_id
                    && e.grant.from == from.trim()
                    && e.grant.agent_key == agent_key
            }) {
                // 끝낸 동안 «이 결제만» 승인한 같은 프로젝트 결제 — «다시 열기» 하면 그 사용액에 들어 있어야 한다.
                add(&mut e.grant);
            }
        }
    }
}

/// 승인 창이 예산을 고를 때 본 «이미 쓴 돈»(`base` — 열린 같은 예산이 없었으면 None)이 지금도 같은가.
/// 같은 예산 = 이름표·체인·계정이 같은 열린 예산(`after_human_approval` 의 «같음» 과 같은 기준).
///
/// 같으면 `Some(그 예산의 번호 — 없었으면 None)`, 다르면 `None`. 번호는 서명 뒤 `after_human_approval` 이 «사람이 본 그 예산인가»
/// 를 다시 볼 때 쓴다(이름표만 같고 끝낸 뒤 새로 열린 예산을 본 것으로 치지 않게).
pub(crate) fn seen_generation(
    job: &str,
    chain_id: u64,
    from: &str,
    agent_key: Option<&str>,
    base: Option<&str>,
) -> Option<Option<u64>> {
    let job = crate::policy::clip_job(job);
    let idle = idle_secs();
    let mut g = guard();
    expire(&mut g, idle);
    let now = g
        .as_ref()
        .filter(|x| {
            x.job == job
                && x.chain_id == chain_id
                && x.from == from.trim()
                && x.agent_key.as_deref() == agent_key
        })
        .map(|x| (x.spent, x.generation));
    match (now, base) {
        (None, None) => Some(None),
        (Some((spent, n)), Some(b)) if usdc_units(b) == Some(spent) => Some(Some(n)),
        _ => None,
    }
}

#[cfg(test)]
fn base_matches(job: &str, chain_id: u64, from: &str, base: Option<&str>) -> bool {
    seen_generation(job, chain_id, from, None, base).is_some()
}

/// 메뉴바·승인 창에 보이는 작업 예산 상태.
#[derive(Serialize, Debug, PartialEq)]
pub(crate) struct JobView {
    job: String,
    spent: String,
    budget: String,
    left: String,
    secs_left: u64,
    sellers: usize,
    /// 사람이 승인한 판매자(payTo) — 큰 창의 판매자 화면이 «이 작업에선 창 없이» 를 표시한다. 공개 주소라 비밀 아님.
    seller_addrs: Vec<String>,
    chain_id: u64,
    /// 예산을 연 계정 주소 — 승인 시트·판매자 화면이 «같은 체인·같은 계정의 작업» 인지 맞춰 본다.
    from: String,
    /// 예산을 연 요청의 에이전트 공개키(None = 키 없는 연결). 승인 시트가 «같은 AI의 예산» 인지도 맞춰 본다 —
    /// 안 보면 다른 AI가 같은 이름표로 요청할 때 남의 «이미 쓴 돈» 을 기준으로 보내 `seen_generation` 이 늘 거절했다.
    agent_key: Option<String>,
}

#[tauri::command]
pub(crate) fn job_status() -> Option<JobView> {
    let idle = idle_secs();
    {
        let mut e = ended();
        if e.as_ref().is_some_and(|x| !resumable(x, idle)) {
            *e = None; // 끝낸 예산의 키를 되돌릴 시간 뒤까지 들고 있지 않게(1초 폴링이 치운다)
        }
    }
    let mut g = guard();
    expire(&mut g, idle);
    g.as_ref().map(|x| JobView {
        job: x.job.clone(),
        spent: fmt_units(x.spent),
        budget: fmt_units(x.budget),
        left: fmt_units(x.budget.saturating_sub(x.spent)),
        secs_left: if idle == 0 {
            0
        } else {
            (x.last_active + idle).saturating_sub(now_secs())
        },
        sellers: x.sellers.len(),
        seller_addrs: x.sellers.clone(),
        chain_id: x.chain_id,
        from: x.from.clone(),
        agent_key: x.agent_key.clone(),
    })
}

/// 「작업 끝내기」 — 예산을 닫는다. 결제는 지금부터 다시 승인 창으로 가고, `RESUME_SECS` 동안만 «다시 열기» 로 되돌릴 수 있다.
#[tauri::command]
pub(crate) fn end_job() {
    let idle = idle_secs();
    // GRANT 를 쥔 채 ENDED 에 쓴다(순서 GRANT→ENDED, clear 와 같음) — 그 사이 긴급 잠금이 끼어 끝낸 키를 되살리지 않게.
    let mut g = guard();
    expire(&mut g, idle); // 이미 시간이 지난 예산은 끝내기로 옮기지 않는다(다시 열기로 되살아나지 않게)
    if let Some(grant) = g.take() {
        *ended() = Some(Ended {
            grant,
            at: now_secs(),
        });
    }
}

/// 시간이 지난 끝낸 예산(과 키)을 버린다. 되돌릴 수 있으면 true. 프론트가 «다시 열기» 를 보이는 동안 1초마다 부른다.
#[tauri::command]
pub(crate) fn can_resume_job() -> bool {
    let idle = idle_secs();
    let mut e = ended();
    if e.as_ref().is_some_and(|x| !resumable(x, idle)) {
        *e = None;
    }
    e.is_some()
}

/// 「다시 열기」 — 방금 끝낸 예산을 그대로 되살린다(사용액·판매자·키·마지막 사용 시각 그대로 — 끝낸 동안도 유휴로 센다).
/// 되돌릴 시간이 지났거나, 시간 상한이 지났거나, 그 사이 잠겼거나, 다른 예산이 열렸으면 false.
#[tauri::command]
pub(crate) fn resume_job() -> bool {
    let idle = idle_secs();
    let taken = ended().take();
    let Some(e) = taken else { return false };
    if !resumable(&e, idle) {
        return false;
    }
    let mut g = guard();
    if g.is_some() {
        return false;
    }
    *g = Some(e.grant);
    true
}

#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests;
