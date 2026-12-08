// 요청 파일 내걸기 · 차지하기 · 거두기와 결과 기다리기의 속알맹이.

use super::*;

/// 요청 파일 작성기 — single-flight 로 요청 하나를 내건다. 반환 = 요청 id + 각인한 계정.
/// `pin` = 요구를 고른 체인. 지금 활성 체인과 다르면 쓰지 않는다.
#[allow(clippy::too_many_arguments)]
pub(super) fn write_request(
    token: &str,
    to: &str,
    amount: &str,
    memo: &str,
    kind: &str,
    resource: &str,
    pin: Option<u64>,
    svm: Option<crate::policy::SvmTerms>,
    job: &str,
    tainted_from: &str,
    biz_meta: &str,
) -> Result<WrittenRequest, String> {
    let id = new_id();
    let chain = crate::chain::active_chain();
    let chain_id = chain.chain_id;
    // 🔴 x402 는 **요구를 고른 체인**과 지금 각인할 체인이 같아야 한다 — 각인하는 값과 대조하는 값이
    // 같은 한 번의 읽기다. 호출자가 따로 대조하고 여기서 다시 읽으면, 그 사이 전환된 체인이 각인되어 테스트넷 요구가
    // 메인넷 요청으로 나갈 수 있었다.
    if pin.is_some_and(|p| p != chain_id) {
        return Err(ts!(
            "결제를 준비하는 사이 네트워크가 바뀌었어요. 아무것도 결제하지 않았습니다 — 다시 시도하세요.",
            "The network changed while this payment was being prepared. Nothing was paid — try again."
        )
        .into());
    }
    // 활성 계정 각인. 여기서 못 읽으면(지갑 파일 없음·깨짐) 요청을 만들지 않는다 —
    // 어느 계정에서 나갈지 모르는 결제를 사람 앞에 띄우지 않는다.
    let account = crate::wallet::active_account()?;
    // 요청 파일을 내걸기 **전에** 각인할 계정·체인 기준으로 판매자 1분 빈도 한도를 검사해 초과 요청이 GUI 에 노출되지 않게 한다.
    if kind == crate::policy::KIND_X402
        && crate::saving::seller_rate_exceeded_for(chain_id, account.index, &account.address, to)
    {
        return Err(tf!(
            "이 판매자에게 1분 안에 {}건을 이미 결제했어요. 같은 데이터를 되풀이 사고 있지 않은지 확인하고 잠시 뒤 다시 시도하세요. 아무것도 결제하지 않았습니다.",
            "Already {} payments to this seller within a minute. Check you aren't buying the same data in a loop, then try again shortly. Nothing was paid.",
            crate::saving::SELLER_PER_MIN
        ));
    }
    let biz_meta = budu_shared::biz_memo::validate_biz_meta(biz_meta)
        .map(str::to_string)
        .map_err(|_| {
            ts!(
                "비즈니스 데이터 첨부는 2,048바이트 이하의 일반 텍스트여야 해요.",
                "biz_meta must be valid UTF-8 up to 2,048 bytes without control or bidi characters."
            )
            .to_string()
        })?;
    let req = PaymentRequest {
        id: id.clone(),
        token: token.to_string(),
        to: to.to_string(),
        amount: amount.to_string(),
        memo: memo.to_string(),
        created: now_secs(),
        kind: kind.to_string(),
        resource: resource.to_string(),
        chain_id,               // 요청 시점 활성 체인 각인(승인 시 GUI가 대조)
        account: account.index, // 요청 시점 활성 계정 각인(승인 시 GUI가 대조)
        from: account.address.clone(),
        lease: true,
        svm,
        job: crate::policy::clip_job(job),
        tainted_from: crate::policy::clip_tainted_from(tainted_from),
        taint_checked: true,
        biz_meta,
        agent: None,
    };
    let mut req = req;
    req.agent = crate::agent::sign_request(&req.agent_fields());
    // 🔴 키가 있는데 서명을 못 만들면(요청이 너무 길어 서명 형식 한도를 넘는 등) 키 없이 보내지 않는다 — 키 없는 요청은
    // 위임장 검사를 건너뛰고 키 없이 연 프로젝트 예산을 탈 수 있어, 서명 실패가 울타리를 벗어나는 길이 된다.
    if req.agent.is_none() && crate::agent::current().is_some() {
        return Err(ts!(
            "결제 요청이 너무 길어 에이전트 키로 서명하지 못했어요(메모나 URL 이 너무 깁니다). 아무것도 결제하지 않았습니다 — 메모를 줄여 다시 시도하세요.",
            "The payment request was too long to sign with the agent key (the memo or URL is too long). Nothing was paid — shorten the memo and try again."
        )
        .into());
    }
    let json = serde_json::to_string_pretty(&req)
        .map_err(|e| tf!("직렬화 실패: {e}", "Couldn't serialize the request: {e}"))?;

    // 원자적 single-flight 획득: 요청 파일을 create_new(O_EXCL)로 만든다. 이미 있으면(대기 중) 거절.
    // has_pending() 사전검사와 파일 쓰기 사이의 경합(동시 호출 둘 다 통과해 한쪽 유실)을 닫는다.
    claim_request_file(&request_path()?, json.as_bytes())?;

    // 옛 결과 파일은 치우지 않는다 — 받는 쪽(`take_result`)이 id 로 거르니 남아 있어도 잡히지 않는다.
    // 여기서 지우면 앞 MCP 가 읽기 전에 **앞 요청의 결과를 지워** 그 결제가 «나갔을 수 있음» 이 된다.
    let agent_pubkey = req.agent.as_ref().map(|a| a.pubkey.clone());
    Ok(WrittenRequest { id, account, agent_pubkey })
}

/// 요청 파일을 create_new(O_EXCL)로 원자적으로 만들어 single-flight 슬롯을 획득한다.
/// 이미 존재하면(다른 요청이 대기 중) AlreadyExists → 사용자에게 안내.
pub(super) fn claim_request_file(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let _ipc_lock = path.parent().and_then(crate::policy::lock_payment_ipc);
    // 🔴 **다 쓴 뒤에 등록한다**. 자리를 먼저 잡고 쓰다 강제 종료되면 반쪽 파일이 자리에 남아
    // 새 요청이 계속 거절된다. 옆의 임시 파일에 다 쓰고 `hard_link` 로 자리에 건다 — 링크는 자리가 차 있으면 실패하니(O_EXCL 과 같다)
    // single-flight 는 그대로이고, 자리에 놓이는 건 언제나 완성된 파일이다.
    let tmp = unique_tmp(path);
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let written = opts.open(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(tf!(
            "요청 파일 저장 실패: {e}",
            "Couldn't write the request file: {e}"
        ));
    }
    let linked = fs::hard_link(&tmp, path);
    let _ = fs::remove_file(&tmp);
    match linked {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(ts!("이미 승인 대기 중인 결제가 있어요. 먼저 처리한 뒤 다시 요청하세요.", "A payment is already waiting for approval. Let the user handle it, then ask again.").into())
        }
        Err(e) => Err(tf!(
            "요청 파일 생성 실패: {e}",
            "Couldn't create the request file: {e}"
        )),
    }
}

/// 내 요청 파일을 거둔다(파일 안의 id 가 내 것일 때만) — 경로를 받는다. **경로를 안에서 구하면 테스트가 실지갑
/// (`~/.budu`)을 건드리게 되므로** 여기를 갈라 두고 테스트는 임시 폴더를 넘긴다
/// (`claim_request_file` 과 같은 이음매). 파일 안의 id 가 내 것일 때만 지운다.
///
/// 확인과 삭제를 한 걸음으로(`policy::remove_request_if_mine`) — 둘 사이에 남의 새 요청이 들어와도 안 지운다.
pub(super) fn cancel_request_at(path: &Path, id: &str) {
    crate::policy::remove_request_if_mine(path, id);
}

/// 기다리는 동안 앱 하트비트가(신선도 10초가 지난 뒤로) 이만큼 **더** 끊겨 있으면 — 실제로는 앱이 죽고 약 30초 뒤 — 5분을 다 채우지 않고 거둔다(실측 —
/// 승인 직후 앱이 죽었는데 5분 뒤 «사용자가 응답하지 않았어요» 로 답했다). 하트비트 신선도(10초)보다 넉넉히.
pub const APP_GONE_GRACE: Duration = Duration::from_secs(20);

/// `await_result` 의 속알맹이 — 데이터 디렉터리와 늦은 전송 대기를 받는다. **경로를 안에서 구하면 테스트가
/// 실지갑(`~/.budu`)을 건드리게 되므로** 갈라 둔다(`cancel_request_at` 과 같은 이음매).
#[cfg(test)]
pub(super) async fn await_result_in(
    dir: &Path,
    id: &str,
    timeout: Duration,
    late_wait: Duration,
    app_gone: &(dyn Fn() -> bool + Sync),
    gone_grace: Duration,
    withdrew_for_gone: &std::sync::atomic::AtomicBool,
) -> Option<PaymentResult> {
    await_result_in_checked(dir, id, None, 0, timeout, late_wait, app_gone, gone_grace, withdrew_for_gone).await
}

fn attempt_matches(rec: &crate::policy::AttemptRecord, id: &str, expected_kind: Option<&str>, expected_chain: u64) -> bool {
    if rec.id != id {
        return false;
    }
    if let Some(k) = expected_kind {
        if rec.kind != k {
            return false;
        }
    }
    if expected_chain != 0 && rec.chain_id != expected_chain {
        return false;
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn await_result_in_checked(
    dir: &Path,
    id: &str,
    expected_kind: Option<&str>,
    expected_chain: u64,
    timeout: Duration,
    late_wait: Duration,
    app_gone: &(dyn Fn() -> bool + Sync),
    gone_grace: Duration,
    withdrew_for_gone: &std::sync::atomic::AtomicBool,
) -> Option<PaymentResult> {
    let req_path = dir.join("payment_request.json");
    let res_path = dir.join("payment_result.json");
    let mut guard = CancelOnDrop {
        id,
        path: &req_path,
        armed: true,
    };
    let start = std::time::Instant::now();
    let mut last_touch = start;
    let mut gone_since: Option<std::time::Instant> = None;
    loop {
        if let Some(r) = take_result(&res_path, id) {
            guard.armed = false;
            return Some(r);
        }
        // 다른 요청의 결과가 `payment_result.json` 을 덮었더라도 요청별 영속 기록(`<id>.json`)에서 즉시 결말을 회수한다.
        if let Ok(Some(rec)) = crate::policy::read_attempt_at(dir, id) {
            if attempt_matches(&rec, id, expected_kind, expected_chain)
                && matches!(
                    rec.state.as_str(),
                    crate::policy::ATTEMPT_DONE | crate::policy::ATTEMPT_UNKNOWN
                )
            {
                let _ = take_result(&res_path, id);
                guard.armed = false;
                return Some(PaymentResult::from_record(rec));
            }
        }
        if start.elapsed() >= timeout {
            break;
        }
        // 앱이 죽었으면 일찍 거둔다 — 거두는 길은 시간 초과와 **똑같다**(요청을 먼저 지우고 결제 시도 기록을 본다).
        // 그래서 앱이 전송 중에 죽었으면(`sending`) 「안 나감」 이 아니라 늦은 대기 끝에 「불명」 으로 답한다.
        if app_gone() {
            let since = *gone_since.get_or_insert_with(std::time::Instant::now);
            if since.elapsed() >= gone_grace {
                eprintln!("[budu] 요청 {id}: 지갑 앱 하트비트가 끊겼다 — 일찍 거둔다");
                withdrew_for_gone.store(true, std::sync::atomic::Ordering::Relaxed);
                break;
            }
        } else {
            gone_since = None;
        }
        // 임대 갱신 — 「아직 기다리고 있다」를 GUI 에 알린다. 이 프로세스가 SIGKILL 로 죽으면 갱신이
        // 멎고, GUI 는 곧 그 요청을 승인하지 못하게 된다(`policy::lease_lapsed`).
        if last_touch.elapsed() >= Duration::from_secs(crate::policy::LEASE_TOUCH_SECS) {
            last_touch = std::time::Instant::now();
            touch_if_mine(&req_path, id);
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
    // ① 거두기 — 여기서부터 GUI 는 이 요청의 새 승인을 시작하지 못한다.
    cancel_request_at(&req_path, id);
    guard.armed = false;
    // 어느 갈래로 끝났는지 남긴다. stdout 은 MCP 프로토콜이라 stderr.
    eprintln!("[budu] 요청 {id}: 승인 대기 시간이 다 됐다 — 거두고 결제 시도 기록을 본다");
    // ② 기록 읽기. 거두기 직전에 결과가 들어왔을 수도 있으니 결과 파일도 같이 본다.
    let late_start = std::time::Instant::now();
    loop {
        if let Some(r) = take_result(&res_path, id) {
            eprintln!("[budu] 요청 {id}: 거두기 직전에 온 결과 파일로 끝남");
            return Some(r);
        }
        // 기록이 있는데 못 읽으면 「아무것도 안 나감」이 아니라 「아직 처리 중」으로 본다 —
        // 깨진 게 `sending`·`done` 이었을 수 있다. 끝내 못 읽으면 늦은 대기 끝에 불명으로 답한다.
        let (rec, verdict) = match crate::policy::read_attempt_at(dir, id) {
            Ok(Some(rec)) if !attempt_matches(&rec, id, expected_kind, expected_chain) => {
                (None, crate::policy::AfterTimeout::StillSending)
            }
            Ok(rec) => {
                let v = crate::policy::after_timeout(rec.as_ref());
                (rec, v)
            }
            Err(_) => (None, crate::policy::AfterTimeout::StillSending),
        };
        match verdict {
            crate::policy::AfterTimeout::NothingSent => {
                eprintln!("[budu] 요청 {id}: 아무것도 안 나감으로 끝남");
                return None;
            }
            crate::policy::AfterTimeout::Finished => {
                eprintln!("[budu] 요청 {id}: 결제 시도 기록에서 결말을 받음(늦은 전송 갈래)");
                return rec.map(PaymentResult::from_record);
            }
            crate::policy::AfterTimeout::StillSending => {
                if late_start.elapsed() >= late_wait {
                    eprintln!("[budu] 요청 {id}: 늦은 전송을 기다리다 끝남 — 불명");
                    return Some(PaymentResult::still_sending(id, rec));
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
}

/// 요청 파일이 **내 것일 때만** 같은 열린 파일 디스크립터에서 id 를 검증하고 수정 시각을 갱신한다.
pub(super) fn touch_if_mine(path: &Path, id: &str) {
    use std::io::Read as _;
    let Ok(mut f) = fs::OpenOptions::new().read(true).write(true).open(path) else {
        return;
    };
    let mut s = String::new();
    if f.read_to_string(&mut s).is_err() {
        return;
    }
    let mine = serde_json::from_str::<PaymentRequest>(&s)
        .ok()
        .is_some_and(|r| r.id == id);
    if mine {
        let _ = f.set_modified(SystemTime::now());
    }
}

/// 내 결과가 와 있으면 IPC 잠금 아래 원자적으로 떼어 와 돌려준다 — 다른 요청의 새 결과를 지우지 않게 rename 후 id 를 확인한다.
fn take_result(path: &Path, id: &str) -> Option<PaymentResult> {
    let _ipc_lock = path.parent().and_then(crate::policy::lock_payment_ipc);
    let taken = unique_tmp(path);
    if fs::rename(path, &taken).is_err() {
        return None;
    }
    let parsed = fs::read_to_string(&taken)
        .ok()
        .and_then(|s| serde_json::from_str::<PaymentResult>(&s).ok());
    if let Some(r) = parsed.filter(|r| r.id == id) {
        let _ = fs::remove_file(&taken);
        return Some(r);
    }
    // 남의 결과면 제자리로 되돌린다 — 복원이 실패하면 파일이 증발하지 않도록 남긴다.
    if fs::hard_link(&taken, path).is_ok() {
        let _ = fs::remove_file(&taken);
    }
    None
}
