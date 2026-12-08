// 작업 예산 상태(메모리 키·사용액·만료·차감·환불).

use super::*;

/// 작업 예산의 시간 상한 = 설정의 «자동 잠금» 과 같은 값(시간 손잡이는 하나).
/// 마지막으로 쓴(열거나 늘리거나 예산으로 결제한) 뒤 이만큼 아무 결제도 없으면 닫는다. 0(«잠그지 않음») 이면 시간으로는 안 닫는다.
/// 설정을 바꾸면 바로 적용되게 저장하지 않고 볼 때마다 읽는다(깨진 값은 자율 세션과 같이 30분).
pub(super) fn idle_secs() -> u64 {
    crate::session::auto_lock_secs(&crate::settings::read_settings())
}

/// USDC 소수 자릿수 — 솔라나 USDC 민트는 데브넷·메인넷 모두 6.
pub(super) const USDC_DEC: u8 = 6;

pub(super) struct Grant {
    /// 예산을 열 때마다 새 번호 — 떼어 둔 몫을 돌려줄 때 「그 사이 다른 예산으로 바뀌지 않았나」 를 본다.
    pub(super) generation: u64,
    pub(super) job: String,
    /// 예산을 연 결제의 체인·계정 주소 — 다른 체인·계정의 요청에는 안 쓴다.
    pub(super) chain_id: u64,
    pub(super) from: String,
    /// base unit(6자리).
    pub(super) budget: u64,
    pub(super) spent: u64,
    /// 사람이 이 작업에서 비번으로 승인한 판매자(payTo, base58 정확 일치).
    pub(super) sellers: Vec<String>,
    /// 마지막으로 쓴 시각(유닉스 초) — `idle_secs` 동안 쓰지 않으면 닫는다.
    pub(super) last_active: u64,
    pub(super) mnemonic: Zeroizing<String>,
    /// 이 예산의 사용액에 넣은 서명과 금액 — 체인 확인이 「안 나감」 으로 닫으면 이것만 돌려준다.
    pub(super) charged: Vec<(String, u64)>,
    /// 예산을 연 요청의 에이전트 공개키. None = 키 없는 연결이 연 예산(키 없는 요청만 덮는다).
    /// 같은 이름표를 아는 다른 프로세스는 이 키로 서명할 수 없으니 예산에 못 올라탄다(`matches`).
    pub(super) agent_key: Option<String>,
}

pub(super) static NEXT_GENERATION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);

pub(super) static GRANT: Mutex<Option<Grant>> = Mutex::new(None);

/// «끝내기» 를 실수로 눌렀을 때 «다시 열기» 로 되돌릴 수 있는 시간. 이 동안만 끝낸 예산(과 키)을 메모리에 둔다 —
/// 끝낸 예산은 어떤 결제도 덮지 않는다(`covers`·`claim` 은 GRANT 만 본다). 긴급 잠금·세션 잠금·새 예산이 열리면 바로 버린다.
pub(super) const RESUME_SECS: u64 = 10 * 60;

pub(super) struct Ended {
    pub(super) grant: Grant,
    pub(super) at: u64,
}

pub(super) static ENDED: Mutex<Option<Ended>> = Mutex::new(None);

pub(super) fn ended() -> std::sync::MutexGuard<'static, Option<Ended>> {
    ENDED.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn guard() -> std::sync::MutexGuard<'static, Option<Grant>> {
    GRANT.lock().unwrap_or_else(|e| e.into_inner())
}

/// 십진 USDC → base unit. 음수·형식 오류·자릿수 초과는 None.
pub(crate) fn usdc_units(s: &str) -> Option<u64> {
    let v = crate::limits::parse_usdc_nonneg(s.trim(), USDC_DEC).ok()?;
    u64::try_from(v).ok()
}

/// base unit → 사람이 읽는 십진(끝의 0 은 뗀다: 0.060000 → 0.06, 1.000000 → 1).
pub(crate) fn fmt_units(v: u64) -> String {
    let s = crate::solana::format_units(v, USDC_DEC);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// 작업 예산을 닫는다 — 긴급 잠금·세션 잠금·「작업 끝내기」.
pub(crate) fn clear() {
    crate::session::bump_lock_gen();
    *guard() = None;
    *ended() = None;
}

/// 시간이 지난 예산·끝낸 예산(과 키)을 버린다 — 감시 스레드가 1초마다. 화면 폴링은 창을 숨기면 멎어서
/// 그것만 믿으면 키가 시간 상한을 넘겨 메모리에 남았다(판정은 쓸 때마다 다시 하므로 기능 문제는 아니다).
pub(crate) fn sweep() {
    let idle = idle_secs();
    let mut g = guard();
    expire(&mut g, idle);
    let mut e = ended();
    if e.as_ref().is_some_and(|x| !resumable(x, idle)) {
        *e = None;
    }
}

/// 작업 예산이 이 요청을 덮는가 — 차감 없이 보기만(자율 경로가 먼저 고르는 데 쓴다).
pub(crate) fn covers(req: &crate::ipc::PaymentRequest) -> bool {
    let idle = idle_secs();
    let mut g = guard();
    expire(&mut g, idle);
    g.as_ref().is_some_and(|x| matches(x, req).is_ok())
}

/// 마지막 사용부터 `idle` 초를 **넘겼나** — 자율 세션(`session/mod.rs`)과 같은 경계(`>`). 0 = 시간으로 안 닫음.
pub(super) fn idle_over(last_active: u64, idle: u64) -> bool {
    idle_over_at(now_secs(), last_active, idle)
}

pub(super) fn idle_over_at(now: u64, last_active: u64, idle: u64) -> bool {
    idle > 0 && now.saturating_sub(last_active) > idle
}

pub(super) fn expire(g: &mut Option<Grant>, idle: u64) {
    if g.as_ref().is_some_and(|x| idle_over(x.last_active, idle)) {
        *g = None;
        crate::session::bump_lock_gen();
    }
}

/// 끝낸 예산이 아직 되돌릴 수 있는가 — 되돌릴 시간(`RESUME_SECS`)과 시간 상한(마지막 사용부터) 둘 다 안 지났어야 한다.
pub(super) fn resumable(e: &Ended, idle: u64) -> bool {
    let now = now_secs();
    // 경계는 열린 예산과 같다(`idle_over`) — 열린 채였으면 아직 살아 있을 예산만 되살린다.
    now.saturating_sub(e.at) < RESUME_SECS && !idle_over(e.grant.last_active, idle)
}

/// 떼어 둔 몫·넣은 서명의 주인 예산 — 열린 예산이 아니면 끝낸 예산(같은 번호)에서 찾는다.
/// 결제 도중 «끝내기» 가 끼면 몫이 끝낸 예산으로 옮겨 가 있다 — 거기서 맞춰야 «다시 열기» 한 장부가 맞는다.
/// 잠그는 순서는 GRANT → ENDED(`clear`·`end_job` 과 같음).
fn with_generation(generation: u64, f: impl FnOnce(&mut Grant)) {
    let mut g = guard();
    if let Some(x) = g.as_mut().filter(|x| x.generation == generation) {
        f(x);
        return;
    }
    if let Some(e) = ended().as_mut().filter(|e| e.grant.generation == generation) {
        f(&mut e.grant);
    }
}

/// 요청이 예산 안인가 — 맞으면 이 결제 금액(base unit).
fn matches(x: &Grant, req: &crate::ipc::PaymentRequest) -> Result<u64, ()> {
    let job = crate::policy::clip_job(&req.job);
    let ok = !job.is_empty()
        && job == x.job
        && req.kind == crate::policy::KIND_X402
        && req.token == "USDC"
        // 체인·계정을 각인하지 않은 옛 요청은 예산으로 처리하지 않는다(사람에게).
        && req.chain_id != 0
        && req.chain_id == x.chain_id
        && !req.from.is_empty()
        && req.from.trim() == x.from
        // 외부 응답 본문에서 이어진 교차 출처 연쇄 결제 및 출처 미검증 구버전 요청은 프로젝트 예산 자동 승인을 막는다.
        && req.taint_clear()
        && x.sellers.iter().any(|s| s == req.to.trim())
        // 예산을 연 에이전트 키로 서명한 요청만(키 없이 연 예산은 키 없는 요청만). 등록 안 된 키·틀린 서명은 어떤 예산도 못 쓴다.
        && crate::agents::grant_key(req).is_ok_and(|k| k == x.agent_key);
    if !ok {
        return Err(());
    }
    let amount = usdc_units(&req.amount).filter(|a| *a > 0).ok_or(())?;
    if x.spent.checked_add(amount).is_none_or(|t| t > x.budget) {
        return Err(());
    }
    Ok(amount)
}

/// 예산에서 떼어 둔 몫 — 서명되면 `attach`, 안 되면 `release_claim`.
pub(crate) struct Claim {
    generation: u64,
    pub(super) units: u64,
}

/// 예산에서 이 결제 금액을 **먼저 떼고** 키를 내준다. 못 덮으면 None(→ 사람에게).
pub(crate) fn claim(req: &crate::ipc::PaymentRequest) -> Option<(Zeroizing<String>, Claim)> {
    let idle = idle_secs();
    let mut g = guard();
    expire(&mut g, idle);
    let x = g.as_mut()?;
    let units = matches(x, req).ok()?;
    x.spent += units;
    x.last_active = now_secs();
    Some((
        x.mnemonic.clone(),
        Claim {
            generation: x.generation,
            units,
        },
    ))
}

/// 떼어 둔 몫이 서명됐다 — 그 서명을 이 예산의 몫으로 적는다(체인 확인이 「안 나감」 이면 돌려받는다).
pub(crate) fn attach(claim: Claim, signature: &str) {
    if signature.is_empty() {
        return;
    }
    with_generation(claim.generation, |x| {
        x.charged.push((signature.to_string(), claim.units))
    });
}

/// 떼어 둔 몫을 돌려준다 — 서명이 안 나갔다(`do_sign_x402` 의 Err = 확실히 안 나감). 그 사이 예산이 바뀌었으면 아무것도 안 한다.
pub(crate) fn release_claim(claim: Claim) {
    with_generation(claim.generation, |x| {
        x.spent = x.spent.saturating_sub(claim.units)
    });
}

/// 체인 확인이 「만료·안 나감」 으로 닫은 서명 — **이 예산에 넣은 서명일 때만** 그 몫을 돌려준다(한 번).
pub(crate) fn release_signature(signature: &str) {
    if signature.is_empty() {
        return; // 빈 서명은 어떤 몫과도 안 맞춘다
    }
    let refund = |x: &mut Grant| -> bool {
        match x.charged.iter().position(|(s, _)| s == signature) {
            Some(i) => {
                let (_, units) = x.charged.remove(i);
                x.spent = x.spent.saturating_sub(units);
                true
            }
            None => false,
        }
    };
    let mut g = guard();
    if g.as_mut().is_some_and(refund) {
        return;
    }
    if let Some(e) = ended().as_mut() {
        refund(&mut e.grant); // 끝낸 예산의 서명이면 «다시 열기» 할 때 돌려받은 채로
    }
}
