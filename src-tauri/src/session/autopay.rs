// 자율 결제 실행 — 전역 자율 한도 승인 및 작업 예산 승인.

use super::*;

/// 자율 한도 이하인지 — 순수 판정(테스트용). USDC 표시 결제만, 한도>0, 금액≤한도.
pub(super) fn within_auto_limit(token: &str, amount: u128, auto_limit: u128) -> bool {
    token == "USDC" && auto_limit != 0 && amount <= auto_limit
}

/// 체인이 고정된 채로 도는 자율 승인 본체 — 한도·잔액·서명·전송·장부가 모두 같은 체인을 본다.
pub(super) async fn auto_approve_pinned(
    req: crate::ipc::PaymentRequest,
    session: tauri::State<'_, SessionKey>,
) -> Result<PaymentResult, String> {
    // 🔴 **외부 응답 출처 추적(연쇄 결제 차단)** — 다른 출처의 외부 응답·교차 출처 리다이렉트에서
    // 이어졌거나, 출처 추적 서명(`taint_checked`)이 없는 구버전 MCP 요청은 전역 자율 한도와
    // 프로젝트 예산 모두 막고 사람 승인 창으로 돌린다.
    if !req.taint_clear() {
        return Err(NEEDS_PASSWORD.into());
    }
    // 사람이 연 작업 예산이 이 요청을 덮으면 그 길로 간다 — 전역 자율 한도보다 먼저. 못 덮으면 아래 예전 규칙.
    if crate::job::covers(&req) {
        return job_approve(req).await;
    }
    // 자율 한도 판정 — USDC 표시 결제(x402 서명·USDC 송금)만, 한도 이하만.
    // 음수 한도는 0(자율 꺼짐)으로, 음수 금액은 오류로 — 거대 수 둔갑 함정 차단(parse_usdc_nonneg).
    // 🔴 **설정 보호** — 지갑 키로 서명된 설정보다 파일이 느슨하면(앱 밖에서 한도를 올리거나 주소·AI 키를 넣음) 자율로 처리하지 않는다.
    // 값은 그대로 쓰되 이 결제는 사람이 승인 창에서 보고, 큰 창에는 바뀐 값 팝업이 뜬다(`seal_store`).
    // 통과하면 그 **서명된 값**으로 아래 판정을 한 번 더 하고 결제 끝까지 들고 간다 — 검사와 판정 사이에 파일을 바꿔치기해도 안 먹힌다.
    let sealed = match peek_phrase() {
        Some(p) => match crate::seal_store::autopay_sealed(&p) {
            Some(s) => s,
            None => {
                crate::seal_store::refused();
                return Err(NEEDS_PASSWORD.into());
            }
        },
        None => return Err(NEEDS_PASSWORD.into()),
    };
    let chain_id = active_chain().chain_id;
    let dec = active_chain().usdc_decimals;
    let settings = crate::settings::read_settings_for_active_chain();
    let auto_limit: u128 = parse_usdc_nonneg(
        &crate::seal_store::sealed_auto(&sealed, chain_id, &settings.auto_approve_usdc),
        dec,
    )
    .unwrap_or(0);
    let amount: u128 = parse_usdc_nonneg(&req.amount, dec)?;
    if !within_auto_limit(&req.token, amount, auto_limit) {
        return Err(NEEDS_PASSWORD.into());
    }

    // 🔴 자율 결제는 **등록된 에이전트 키로 서명한 요청만**. 키 없는 연결(옛 사이드카·다시 등록 안 한 AI)과
    // 등록 안 된 키는 늘 사람에게 묻는다 — 요청 파일은 같은 사용자의 아무 프로세스나 쓸 수 있다.
    // 그 키가 서명된 등록부의 그 이름 키여야 한다(등록부 파일만 바꿔치기한 키는 사람에게).
    let (agent_id, agent_pubkey) = match crate::agents::verdict(&req) {
        crate::agents::Verdict::Registered { id, pubkey }
            if sealed.agents.get(&id) == Some(&pubkey) =>
        {
            (id, pubkey)
        }
        _ => return Err(NEEDS_PASSWORD.into()),
    };

    // 화이트리스트 가드 — 목록에 없는 주소는 자율 대상이 아니다(금액 한도만으로는 처음 보는 주소로도 비번 없이
    // 나가는 구멍). 목록은 사용자가 직접 넣는다(승인 때 자동 학습은 옵션, 기본 꺼짐).
    if (settings.auto_trusted_only || sealed.auto_trusted_only)
        && !(is_trusted(&req.to) && crate::seal_store::sealed_trusts(&sealed, chain_id, &req.to))
    {
        return Err(NEEDS_PASSWORD.into());
    }

    // 🔴 **유사 주소 경고(상시 활성)** — 기존 화이트리스트(서명 원본 포함)·결제·송금·내 계정과 앞뒤가 비슷한 주소면
    // 주소 오염(Address Poisoning)일 수 있으므로 자율 결제를 막고 사람 승인 창으로 넘긴다.
    let sealed_trusted = sealed.trusted.get(&chain_id.to_string()).map(Vec::as_slice);
    if crate::similar::autopay_needs_human_with(&req.to, sealed_trusted) {
        return Err(NEEDS_PASSWORD.into());
    }

    // 🔴 **같은 결제를 짧은 시간에 두 번이면 사람에게 묻는다**.
    // 자율 결제가 성공한 뒤 AI가 그 응답을 못 받으면(죽었다 켜짐·시간 초과) 「아까 실패했다」고 알고 같은 결제를 또
    // 요청한다 — 겹침 거절(`begin_approval`)은 **겹치는 창**만 닫고, 끝난 뒤의 재요청은 한도 안이면 조용히 또 나갔다.
    // 같은 토큰·받는 곳·금액이 10분 안에 나갔으면
    // (나갔을 수 있는 「불명」 포함) 자율로 처리하지 않는다 — 막는 게 아니라 사람이 승인 창에서 그 사실을 보고 정한다.
    // 내역을 못 읽어 모르는 것도 사람에게.
    // 🔴 **상시 안전장치**(연타 차단 · 판매자 주소 고정 — `ipc/risk.rs`)도 같은 자리에서 본다. 금액만 바꾼 반복, 같은 판매자에게
    // 연달아 나간 결제, 전에 결제한 판매자의 받는 주소가 바뀐 결제는 자율로 처리하지 않는다 — 승인 창이 같은 판정을 경고로 보인다.
    if autopay_held(&req) {
        return Err(NEEDS_PASSWORD.into());
    }

    // 여기서부터는 돈이 나갈 수 있는 구간 — 감시 스레드가 이 요청을 실패로 끝내면 안 된다
    // (자율 경로는 창이 없어 「프론트가 잔다」와 구별이 더 어렵다).
    let _in_flight = crate::ipc::begin_approval(&req)?;
    // 여기서부터의 결말은 전부 결제 시도 기록에 남는다(ipc::finish_approval) — 사람 승인과
    // **같은 함수**로 끝낸다. NEEDS_PASSWORD 도 기록상 「실패(안 나감)」라 곧이어 사람이 승인할 수 있다.
    let outcome = crate::seal_store::with_autopay_seal(
        sealed,
        auto_work(&req, &session, &settings, &agent_id, &agent_pubkey),
    )
    .await;
    let result = crate::ipc::finish_approval(&req, outcome)?;

    // 자율 결제 사후 통지 — 비번 없이 돈이 나간 유일한 경로이므로,
    // 보호자가 자리에 없어도 OS 알림으로 인지하게 한다. 알림 실패가 결제를 막으면 안 된다.
    // 불명(unknown)은 전송 쪽이 이미 「확인 필요」 알림을 띄웠다 — 「자동으로 결제했어요」를 겹쳐 말하지 않는다.
    let agent_opt = req.agent.as_ref().map(|a| a.id.as_str());
    if crate::notify::should_notify(&settings, crate::notify::NotifyKind::AutoPay, Some(req.account), agent_opt)
        && result.status == "approved"
    {
        let notice = auto_pay_notice(
            &req.kind,
            &req.token,
            &req.amount,
            &req.to,
            &req.resource,
            settings.notify_hide_amount,
        );
        show_notification(&notice.0, &notice.1);
    }
    Ok(result)
}

/// 자율 한도 길의 서명 전 문 — 10분 안의 같은 결제(받는 곳·금액)이거나 상시 안전장치에 걸리면 사람에게.
pub(super) fn autopay_held(req: &crate::ipc::PaymentRequest) -> bool {
    crate::history::autopay_needs_human_for_repeat(&req.token, &req.to, &req.amount)
        || crate::ipc::holds_autopay(&crate::ipc::assess(req))
}

/// 프로젝트 예산 길의 서명 전 문 — 10분 안의 같은 결제(결제 대상 URL 까지 같을 때)이거나, 예산이 덮는 결제라도
/// 금액만 바꾼 반복·받는 주소가 바뀐 판매자면 사람에게(`ipc::holds_job` — 건수 상한은 예산이 맡으므로 뺀다).
pub(super) fn job_held(req: &crate::ipc::PaymentRequest) -> bool {
    crate::history::autopay_needs_human_for_repeat_of(&req.token, &req.to, &req.amount, Some(&req.resource))
        || crate::ipc::holds_job(&crate::ipc::assess(req))
}

/// 작업 예산으로 처리한다 — 비번 없이 나가는 두 번째 길이라 자율 경로와 같은 문을 다 거친다:
/// 같은 결제 10분 재요청 검사(결제 대상 URL 까지 같을 때만 — 한 작업이 같은 판매자에게 같은 값의 다른 데이터를 사는 게 정상이다.
/// 앞의 같은 결제가 «정산됨 + 내용 받음» 이면 새로 사는 것으로 보고 통과 — `history::last_same_payment`),
/// 상시 안전장치(연타 차단 · 판매자 주소 고정), 승인 진행 중 표식, 요청 재확인, `do_sign_x402`(잠금·한도·내역), 결말 기록, 사후 알림.
pub(super) async fn job_approve(req: crate::ipc::PaymentRequest) -> Result<PaymentResult, String> {
    if !req.taint_clear() {
        return Err(NEEDS_PASSWORD.into());
    }
    if crate::similar::autopay_needs_human(&req.to) {
        return Err(NEEDS_PASSWORD.into());
    }
    if job_held(&req) {
        return Err(NEEDS_PASSWORD.into());
    }
    let settings = read_settings();
    let _in_flight = crate::ipc::begin_approval(&req)?;
    let outcome = job_work(&req).await;
    let result = crate::ipc::finish_approval(&req, outcome)?;
    let agent_opt = req.agent.as_ref().map(|a| a.id.as_str());
    if crate::notify::should_notify(&settings, crate::notify::NotifyKind::AutoPay, Some(req.account), agent_opt)
        && result.status == "approved"
    {
        let notice = auto_pay_notice(
            &req.kind,
            &req.token,
            &req.amount,
            &req.to,
            &req.resource,
            settings.notify_hide_amount,
        );
        show_notification(&notice.0, &notice.1);
    }
    Ok(result)
}

pub(super) async fn job_work(req: &crate::ipc::PaymentRequest) -> Result<PaymentResult, String> {
    let terms = req.svm.clone().ok_or(NEEDS_PASSWORD)?;
    let who = crate::agents::who(req)?;
    let gen = lock_gen();
    // 예산을 **먼저 뗀다** — 겹친 두 결제가 둘 다 「남은 예산 안」 으로 보고 예산을 넘지 않게.
    let (phrase, claim) = crate::job::claim(req).ok_or(NEEDS_PASSWORD)?;
    let signed = async {
        let signer = crate::wallet::session_signer_for(&phrase)?;
        // await 를 지나기 전에 요청이 아직 그대로인지 본다(자율 경로와 같은 이유 — 상대가 거둬 간 뒤 서명하면 이중 결제).
        if read_request().map(|r| r.id).as_deref() != Some(req.id.as_str()) {
            return Err(ts!(
                "결제 요청이 이미 취소됐거나 시간이 지났습니다.",
                "That payment request was already cancelled or timed out."
            )
            .to_string());
        }
        if lock_gen() != gen {
            return Err(NEEDS_PASSWORD.into());
        }
        do_sign_x402(
            &signer,
            req.to.clone(),
            req.amount.clone(),
            terms,
            req.resource.clone(),
            req.job.clone(),
            req.biz_meta.clone(),
            &who,
            Some(gen),
        )
        .await
    }
    .await;
    match signed {
        Ok(payment) => {
            crate::job::attach(claim, &payment.signature);
            Ok(PaymentResult {
                id: req.id.clone(),
                status: "approved".into(),
                tx_hash: String::new(),
                detail: String::new(),
                x402: Some(payment),
                mandate_id: who.mandate_id_opt(),
            })
        }
        Err(e) => {
            // Err = 서명이 안 나갔다 → 떼어 둔 몫을 돌려준다. 기록이 「정산 대기」 로 남은 경우(`log_signed` 의 Err(Some))에도
            // 그 서명은 예산의 몫으로 적히지 않았으니 체인 확인이 다시 돌려주지 않는다(두 번 돌려주지 않게).
            crate::job::release_claim(claim);
            Err(e)
        }
    }
}

/// 승인이 시작된 뒤의 자율 처리 본체 — 세션 키·재확인·서명. 결말은 호출자가 기록한다.
async fn auto_work(
    req: &crate::ipc::PaymentRequest,
    session: &tauri::State<'_, SessionKey>,
    settings: &Settings,
    agent_id: &str,
    agent_pubkey: &str,
) -> Result<PaymentResult, String> {
    // 세션이 잠금 해제돼 있어야 키가 메모리에 있다(유휴 타임아웃도 여기서 검사).
    let gen = lock_gen();
    let idle = auto_lock_secs(settings);
    let signer = session_signer(session, idle).ok_or_else(|| NEEDS_PASSWORD.to_string())?;

    // 🔴 **await 를 지나온 뒤, 그 요청이 아직 대기 중인지 다시 본다**.
    // 서명 경로는 요청 파일을 보지 않으므로, 세션 확인이 늦어 상대가 시간 초과로 요청을
    // 거둬간 뒤에도 그대로 돈을 보내 버린다 — 그쪽은 이미 재시도했을 수 있다(이중 결제).
    // 사라졌거나 다른 요청으로 바뀌었으면 여기서 멈춘다(아무도 승인하지 않은 자율 처리다).
    if read_request().map(|r| r.id).as_deref() != Some(req.id.as_str()) {
        return Err(ts!(
            "결제 요청이 이미 취소됐거나 시간이 지났습니다.",
            "That payment request was already cancelled or timed out."
        )
        .into());
    }

    // 실제 처리 — 긴급잠금·단일/일일 한도·내역·누적은 do_* 가 송금과 동일하게 적용.
    // 여기서 Err(잠금·한도 등)이면 요청을 치우지 않는다 → 프론트가 모달로 사람에게 넘긴다.
    use crate::policy::KIND_X402;
    match req.kind.as_str() {
        KIND_X402 => {
            // 조건이 없으면 자율로 처리하지 않고 사람에게 넘긴다(승인 경로가 정직하게 거절한다).
            let terms = req.svm.clone().ok_or(NEEDS_PASSWORD)?;
            let who = crate::agents::who_registered(req, agent_id, agent_pubkey)?;
            if lock_gen() != gen {
                return Err(NEEDS_PASSWORD.into());
            }
            let payment = do_sign_x402(
                &signer,
                req.to.clone(),
                req.amount.clone(),
                terms,
                req.resource.clone(),
                req.job.clone(),
                req.biz_meta.clone(),
                &who,
                Some(gen),
            )
            .await?;
            Ok(PaymentResult {
                id: req.id.clone(),
                status: "approved".into(),
                tx_hash: String::new(),
                detail: String::new(),
                x402: Some(payment),
                mandate_id: who.mandate_id_opt(),
            })
        }
        // 🔴 모르는 kind 는 자율로 처리하지 않는다 — 자율 경로는 창이 없어 사람이 볼 기회조차 없다.
        _ => Err(NEEDS_PASSWORD.into()),
    }
}
