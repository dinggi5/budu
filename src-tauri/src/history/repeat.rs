// 같은 결제를 짧은 시간에 두 번 — 최근 결제 메모리 사본 및 10분 중복 결제 검사.

use super::*;

/// 자율 결제를 사람 앞으로 돌리는 창 — 같은 받는 곳·같은 금액이 이 안에 이미 나갔으면(10분).
pub(crate) const REPEAT_WINDOW_SECS: u64 = 600;

/// 「돈이 나갔거나 나갔을 수 있는」 기록인가 — 차단·실패·되돌려짐·만료는 아니다.
pub(crate) fn counts_as_paid(status: &str) -> bool {
    // 「정산 실패」도 넣는다 — 서버 말만으로는 서명이 죽지 않는다. 체인 확인이 결말을 적을 때까지는 나갔을 수 있다.
    matches!(
        status,
        "sent" | "signed" | "settled" | "unknown" | "settle_failed"
    )
}

/// 이 프로세스가 최근에 적으려 한 「나갔거나 나갔을 수 있는」 기록 — (체인, 기록). 10분 창만큼만 든다.
/// 중복 검사는 디스크 내역만 봤다 — 송금 뒤 내역 저장이 실패하면(디스크 꽉 참 등) 방금 나간 결제가 없는 셈이 되어
/// 같은 결제가 다시 자율로 나갔다. 자율 결제는 이 프로세스에서만 나가므로 메모리 사본이면 그 구멍을 닫는다.
static RECENT_PAID: std::sync::Mutex<Vec<(u64, HistoryEntry)>> = std::sync::Mutex::new(Vec::new());

pub(super) fn remember_recent(entry: &HistoryEntry) {
    if !counts_as_paid(&entry.status) {
        return;
    }
    let chain = crate::chain::active_chain().chain_id;
    let mut list = RECENT_PAID.lock().unwrap_or_else(|e| e.into_inner());
    let now = now_secs();
    list.retain(|(_, e)| now.saturating_sub(e.ts) <= REPEAT_WINDOW_SECS);
    list.push((chain, entry.clone()));
}

pub(super) fn forget_recent(id: &str) {
    RECENT_PAID
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(_, e)| e.id != id);
}

pub(super) fn recent_in_memory() -> Vec<HistoryEntry> {
    let chain = crate::chain::active_chain().chain_id;
    RECENT_PAID
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(c, _)| *c == chain)
        .map(|(_, e)| e.clone())
        .collect()
}

/// 깨진 내역을 `window` 안에 옆으로 치웠나 — 치운 파일에 방금 나간 결제가 있었을 수 있는데
/// 새로 시작한 본 파일엔 없다. 치운 시각은 이름(`<본 이름>.broken.<초>.json`)에 있다.
pub(super) fn set_aside_recently(hot: &std::path::Path, now: u64, window: u64) -> bool {
    let (Some(dir), Some(stem)) = (hot.parent(), hot.file_stem().and_then(|s| s.to_str())) else {
        return true; // 경로를 못 풀면 증명 못 함 — 사람에게
    };
    let Ok(rd) = fs::read_dir(dir) else {
        return true;
    };
    let prefix = format!("{stem}.broken.");
    rd.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(".json"))
            .and_then(|secs| secs.parse::<u64>().ok())
            .is_some_and(|at| now.saturating_sub(at) <= window)
    })
}

/// «같은 결제 대상» 열쇠 — http(s) URL 이면 출처 + 경로(`guard::target_of`, 끝의 점·기본 포트·끝 슬래시를 접는다),
/// 아니면 사용자 정보·쿼리·프래그먼트만 뗀 값.
fn norm_resource_key(raw: &str) -> String {
    if let Some(k) = super::guard::target_of(raw) {
        return k;
    }
    let clipped = crate::policy::clip_resource(raw);
    match reqwest::Url::parse(&clipped) {
        Ok(mut u) => {
            let _ = u.set_username("");
            let _ = u.set_password(None);
            u.set_query(None);
            u.set_fragment(None);
            crate::policy::clip_resource(u.as_str())
        }
        Err(_) => clipped,
    }
}

/// 같은 토큰·받는 곳·금액의 결제가 `window` 안에 있었으면 몇 초 전인지 (순수 함수 — 테스트용).
/// 금액은 숫자로 비교한다("0.01" 과 "0.010" 은 같다). 기록 쪽 금액을 `parse` 가 못 읽으면 **같은 것으로 본다**
/// — 「다르다」로 치면 깨진 금액 한 칸이 중복 검사를 연다. 모르면 사람에게.
#[allow(clippy::too_many_arguments)]
pub(super) fn last_same_payment(
    list: &[HistoryEntry],
    token: &str,
    to: &str,
    amount: &str,
    now: u64,
    window: u64,
    resource: Option<&str>,
    parse: impl Fn(&str) -> Option<u128>,
) -> Option<u64> {
    let want = parse(amount)?;
    // 결제 대상 URL 까지 같아야 「같은 결제」 로 보는 경우(작업 예산). 옛 사이드카의 쿼리 포함 기록과도 일치하게 정규화한다.
    let job_path = resource.is_some();
    let resource = resource.map(norm_resource_key);
    list.iter()
        .filter(|e| counts_as_paid(&e.status))
        // 작업 예산: 앞의 같은 결제가 **체인에서 확정됐고(`checked`) 내용도 받았으면** 재시도가 아니라 새로 사는 것이다.
        // 판매자가 임의의 tx id 를 돌려준 것만으로는 중복 확인을 풀지 않는다 — `confirm/mod.rs` 가 체인에서 우리 서명을 확인한 뒤에만.
        .filter(|e| {
            let receipt_ok = e.agent.is_empty()
                || e.receipt.as_ref().is_some_and(|n| {
                    crate::agent_shared::parse_receipt(n)
                        .is_some_and(|r| e.settle_tx.is_empty() || r.settle_tx == e.settle_tx)
                });
            !(job_path && e.status == "settled" && e.checked && e.delivered && !e.undelivered && receipt_ok)
        })
        .filter(|e| {
            resource
                .as_deref()
                .is_none_or(|r| norm_resource_key(&e.resource) == r)
        })
        // 받는 주소는 정확히 같아야 같은 결제다 — base58 은 대소문자가 다르면 다른 주소.
        .filter(|e| e.token == token && e.to.trim() == to.trim())
        .filter(|e| e.ts <= now && now - e.ts <= window)
        .filter(|e| parse(&e.amount).is_none_or(|a| a == want))
        .map(|e| now - e.ts)
        .min()
}

/// 지금 계정(작업이 고정했으면 그 계정)의 기록 `list` 에서 `last_same_payment`.
fn same_payment_in(
    mut list: Vec<HistoryEntry>,
    token: &str,
    to: &str,
    amount: &str,
    resource: Option<&str>,
) -> Option<u64> {
    let owner = crate::wallet::active_account()
        .map(|a| a.address)
        .unwrap_or_default();
    list.retain(|e| crate::policy::history_owned_by(e, &owner));
    let dec = crate::chain::active_chain().usdc_decimals;
    last_same_payment(
        &list,
        token,
        to,
        amount,
        now_secs(),
        REPEAT_WINDOW_SECS,
        resource,
        |a| crate::limits::parse_usdc_nonneg(a, dec).ok(),
    )
}

/// 본 파일 + **보관 파일 끝부분**에서 같은 결제(승인 창의 「N분 전에…」 줄 — 보여 주기용이라 못 읽으면 없음).
/// 「10분 창이면 본 파일(최신 200건)로 충분하다」는 가정이었다 — AI가 차단당하는 시도를
/// 10분 안에 200번 넘게 쌓으면 방금 나간 결제가 보관 파일로 밀려나, 같은 결제가 다시 자율로 나갔다.
pub(crate) fn recent_same_payment(token: &str, to: &str, amount: &str) -> Option<u64> {
    let hot = history_path().ok()?;
    let mut list = read_history_at(&hot);
    list.extend(archive_tail(&crate::policy::history_archive_path(&hot)));
    same_payment_in(list, token, to, amount, None)
}

/// 읽은 보관 끝부분이 10분 창을 다 덮는가 (순수 함수 — 테스트용). 파일 전체를 읽었으면 덮는다.
/// 끝부분만 읽었으면 그 가장 오래된 기록이 창 밖이어야 덮는다 — 보관 파일은 밀려난 순서(오래된 순)로 쌓이니
/// 그보다 앞은 더 오래됐다. 끝부분에 기록이 하나도 없으면 증명할 수 없다.
/// 창 밖은 **엄격히 넘어야**(`>`) 한다 — `last_same_payment` 는 정확히 창 길이 전도 창 안으로 세서, 가장 오래된 게
/// 딱 그 초면 잘린 앞쪽에 같은 초의 기록이 더 있을 수 있다.
pub(super) fn archive_covers_window(
    tail: &[HistoryEntry],
    whole: bool,
    now: u64,
    window: u64,
) -> bool {
    whole
        || tail
            .iter()
            .map(|e| e.ts)
            .min()
            .is_some_and(|oldest| now.saturating_sub(oldest) > window)
}

/// 10분 창을 덮는 디스크 기록(본 파일 + 보관 파일 끝부분). **확인할 수 없으면** None — 부르는 쪽이 사람에게 넘긴다.
/// 확인할 수 없는 셋은 `autopay_needs_human_for_repeat` 의 설명과 같다.
pub(super) fn window_on_disk() -> Option<Vec<HistoryEntry>> {
    let hot = history_path().ok()?;
    if history_unreadable(&hot) || set_aside_recently(&hot, now_secs(), REPEAT_WINDOW_SECS) {
        return None;
    }
    let (tail, whole) = archive_tail_checked(&crate::policy::history_archive_path(&hot)).ok()?;
    if !archive_covers_window(&tail, whole, now_secs(), REPEAT_WINDOW_SECS) {
        return None;
    }
    let mut list = read_history_at(&hot);
    list.extend(tail);
    Some(list)
}

/// 자율 결제의 문 — 같은 결제가 10분 안에 있었거나, **그걸 확인할 수 없으면** 사람에게 넘긴다.
/// 확인할 수 없는 셋: 본 파일이 있는데 못 읽음 · 보관 파일이 있는데 못 읽음 ·
/// 보관 파일이 커서 끝 256KB 에 10분 창이 다 안 들어옴.
/// 못 읽는 내역을 「중복 없음」으로 치면 안전장치가 조용히 열린다(「못 읽으면 빈 값」).
pub(crate) fn autopay_needs_human_for_repeat(token: &str, to: &str, amount: &str) -> bool {
    autopay_needs_human_for_repeat_of(token, to, amount, None)
}

/// `autopay_needs_human_for_repeat` + `resource` 가 있으면 결제 대상 URL 까지 같은 기록만 「같은 결제」 로 본다(작업 예산).
pub(crate) fn autopay_needs_human_for_repeat_of(
    token: &str,
    to: &str,
    amount: &str,
    resource: Option<&str>,
) -> bool {
    let Some(mut list) = window_on_disk() else {
        return true;
    };
    // 메모리 사본은 서명 순간의 «정산 대기» 그대로다 — 디스크 기록이 정산·내용 받음으로 바뀌어도 사본은 안 바뀐다.
    // 작업 예산은 그 결말을 보고 판정하므로 디스크에 같은 id 가 있으면 디스크 쪽을 믿는다. 디스크에 없으면
    // (내역 저장 실패 — 사본이 있는 이유) 사본이 남아 사람에게 간다.
    let memory = recent_in_memory();
    if resource.is_some() {
        let on_disk: std::collections::HashSet<String> = list
            .iter()
            .filter(|e| !e.id.is_empty())
            .map(|e| e.id.clone())
            .collect();
        list.extend(
            memory
                .into_iter()
                .filter(|e| e.id.is_empty() || !on_disk.contains(&e.id)),
        );
    } else {
        list.extend(memory);
    }
    same_payment_in(list, token, to, amount, resource).is_some()
}
