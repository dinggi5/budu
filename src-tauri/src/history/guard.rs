// 상시 안전장치가 내역에서 읽는 사실 — 10분 안의 연속 결제(연타 차단)와 판매자 출처별 받는 주소(판매자 주소 고정).
//
// 새 장부를 두지 않고 결제 내역에서 읽는다: 서명은 내역에 디스크까지 적힌 뒤에만 나가고(`log_signed`), 그 줄에
// 결제 대상 URL 과 받는 주소가 같이 남는다. 내역은 설정 보호(서명) 대상이 아니다 — 같은 PC 의 다른 프로세스가
// 고칠 수 있다는 한계는 10분 중복 검사와 같다(`docs/SECURITY.md` «남아 있는 한계»).

use super::*;

/// 연속 결제 상한 — 같은 판매자에게 10분 안에 이만큼 나갔으면 그다음 결제부터 사람에게 묻는다.
/// 데모 판매자 budu-port 의 유료 경로가 넷(`/wave`·`/tide`·`/congestion`·`/busan-arrival-brief`)이라
/// 한 번씩 다 사도 걸리지 않는 값이다.
pub(crate) const RAPID_MAX: usize = 4;

/// 결제 대상 URL 의 출처(`scheme://host[:port]`) — 판매자를 가르는 단위. http(s) 가 아니거나 못 읽으면 None.
/// 호스트는 소문자·punycode 로, 기본 포트는 빼고, 끝의 점(`example.com.`)은 뗀다 — 같은 서버를 다른 글자로 적어
/// 처음 보는 판매자처럼 보이지 않게. 포트·서브도메인이 다르면 다른 출처다(다른 서비스일 수 있다).
pub(crate) fn origin_of(resource: &str) -> Option<String> {
    origin_from(&reqwest::Url::parse(resource.trim()).ok()?)
}

fn origin_from(u: &reqwest::Url) -> Option<String> {
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let host = u.host_str()?.trim_end_matches('.');
    if host.is_empty() {
        return None;
    }
    Some(match u.port() {
        Some(p) => format!("{}://{host}:{p}", u.scheme()),
        None => format!("{}://{host}", u.scheme()),
    })
}

/// «같은 결제 대상» 을 가르는 열쇠 — 출처 + 경로. 쿼리·프래그먼트·사용자 정보는 빼고 경로 끝의 `/` 는 접는다.
/// 출처와 **같은 정규화**를 쓴다 — 끝의 점·포트 표기·끝 슬래시만 바꾼 URL 이 «다른 대상» 이 되어 검사를 지나가지 않게.
/// 내역은 URL 을 잘라 적으므로(`clip_resource`) 요청 쪽도 같은 길이로 자른 뒤 비교한다. http(s) 가 아니면 None.
pub(crate) fn target_of(resource: &str) -> Option<String> {
    let u = reqwest::Url::parse(&crate::policy::clip_resource(resource)).ok()?;
    Some(format!("{}{}", origin_from(&u)?, u.path().trim_end_matches('/')))
}

/// 10분 창에서 본 연속 결제.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Burst {
    /// 같은 결제 대상(URL)에 **다른 금액**으로 나간 가장 최근 결제 — (몇 초 전, 그때 금액).
    pub(crate) other_amount: Option<(u64, String)>,
    /// 같은 판매자(받는 주소 또는 출처)에게 창 안에 나간 결제 수.
    pub(crate) count: usize,
}

/// `list` 에서 이 결제와 이어지는 창 안의 결제를 센다 (순수 함수 — 테스트용).
///
/// - 금액만 바꾼 반복: 결제 대상 URL(쿼리 제외)이 같은데 금액이 다른 결제. 금액이 같은 반복은 10분 중복 검사가 잡는데,
///   판매자가 부르는 값을 조금씩 바꾸면(0.09 → 0.08 → 0.07) 그 검사를 지나간다. 기록의 금액을 못 읽으면 다른 금액으로 본다.
/// - 판매자별 건수: 받는 주소가 같거나 출처가 같은 결제. 경로를 바꿔 가며 부르는 연타는 URL 로는 못 묶는다.
#[allow(clippy::too_many_arguments)]
pub(super) fn burst_in(
    list: &[HistoryEntry],
    token: &str,
    to: &str,
    amount: &str,
    resource: &str,
    now: u64,
    window: u64,
    parse: impl Fn(&str) -> Option<u128>,
) -> Burst {
    let want = parse(amount);
    let origin = origin_of(resource);
    // 출처를 못 읽는 URL 은 «같은 대상» 을 말할 수 없다 — 그 경우는 부르는 쪽이 따로 사람에게 넘긴다.
    let key = target_of(resource);
    let mut out = Burst::default();
    for e in list {
        if !repeat::counts_as_paid(&e.status) || e.token != token || e.ts > now || now - e.ts > window {
            continue;
        }
        let ago = now - e.ts;
        let same_target = key.is_some() && target_of(&e.resource) == key;
        if same_target
            && (want.is_none() || parse(&e.amount) != want)
            && out.other_amount.as_ref().is_none_or(|(s, _)| ago < *s)
        {
            out.other_amount = Some((ago, e.amount.clone()));
        }
        let same_seller =
            e.to.trim() == to.trim() || origin.as_ref().is_some_and(|o| origin_of(&e.resource).as_ref() == Some(o));
        if same_seller {
            out.count += 1;
        }
    }
    out
}

/// 지금 계정의 10분 창에서 본 연속 결제. 내역을 확인할 수 없으면 Err — 부르는 쪽이 사람에게 넘긴다.
pub(crate) fn recent_burst(token: &str, to: &str, amount: &str, resource: &str) -> Result<Burst, ()> {
    let mut list = repeat::window_on_disk().ok_or(())?;
    // 메모리 사본은 내역 저장이 실패했을 때를 위한 것 — 디스크에 같은 줄이 있으면 디스크 쪽(결말이 적힌 쪽)만 센다.
    let on_disk: std::collections::HashSet<String> =
        list.iter().filter(|e| !e.id.is_empty()).map(|e| e.id.clone()).collect();
    list.extend(recent_in_memory().into_iter().filter(|e| e.id.is_empty() || !on_disk.contains(&e.id)));
    let owner = crate::wallet::active_account().map(|a| a.address).unwrap_or_default();
    list.retain(|e| crate::policy::history_owned_by(e, &owner));
    let dec = crate::chain::active_chain().usdc_decimals;
    Ok(burst_in(&list, token, to, amount, resource, now_secs(), repeat::REPEAT_WINDOW_SECS, |a| {
        crate::limits::parse_usdc_nonneg(a, dec).ok()
    }))
}

/// 돈이 나갔거나 나갔을 수 있는 기록 한 줄에서 뽑은 것 — 판매자 출처(송금·옛 기록은 None)와 받는 주소.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Paid {
    pub(crate) origin: Option<String>,
    pub(crate) to: String,
}

fn paid_of(e: &HistoryEntry, owner: &str) -> Option<Paid> {
    let to = e.to.trim();
    (repeat::counts_as_paid(&e.status) && !to.is_empty() && crate::policy::history_owned_by(e, owner))
        .then(|| Paid { origin: origin_of(&e.resource), to: to.to_string() })
}

/// 내역 파일 한 벌(본 파일 + 보관 파일 **전체**)의 `Paid`. 파일이 있는데 못 읽으면 Err.
/// 보관 파일의 깨진 줄은 건너뛴다(덧붙이다 끊긴 줄 하나로 판정 전체를 멈추지 않는다).
fn paid_in_files(hot: &PathBuf, owner: &str) -> Result<Vec<Paid>, ()> {
    if history_unreadable(hot) {
        return Err(());
    }
    let mut out: Vec<Paid> = read_history_at(hot).iter().filter_map(|e| paid_of(e, owner)).collect();
    let rows = read_archive_rows(&crate::policy::history_archive_path(hot)).map_err(|_| ())?;
    out.extend(rows.iter().filter_map(|(_, e)| e.as_ref()).filter_map(|e| paid_of(e, owner)));
    Ok(out)
}

/// 이 체인에서 이 지갑이 돈을 보낸 곳 전부 — 모든 계정의 내역과 메모리 사본. 지금 계정의 내역을 못 읽으면 Err.
/// 계정마다 내역 파일이 따로라, 한 계정만 보면 다른 계정으로 결제해 본 판매자를 처음 보는 곳으로 안다.
pub(crate) fn paid_everywhere() -> Result<Vec<Paid>, ()> {
    let own = history_path().map_err(|_| ())?;
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    if let Ok(w) = crate::wallet::read_encrypted() {
        for a in w.accounts() {
            files.push((history_path_for(a.index).map_err(|_| ())?, a.address));
        }
    }
    if !files.iter().any(|(p, _)| *p == own) {
        // 지갑 파일을 못 읽었거나 지금 계정이 거기 없다 — 지금 계정의 파일은 주인 대조 없이라도 본다.
        files.push((own.clone(), String::new()));
    }
    let mut out = paid_in_all(&files, &own)?;
    // 메모리 사본 — 내역 저장이 실패한 방금 결제. 이 지갑 계정의 것만(주인이 적혀 있지 않으면 그대로 둔다).
    let owners: Vec<&str> = files.iter().map(|(_, o)| o.as_str()).collect();
    out.extend(recent_in_memory().iter().filter_map(|e| {
        (e.from.is_empty() || owners.iter().any(|o| o.is_empty() || *o == e.from.trim()))
            .then(|| paid_of(e, ""))
            .flatten()
    }));
    Ok(out)
}

/// 내역 파일 여러 벌(`(본 파일, 주인 주소)`)의 `Paid`. **지금 계정(`own`)의 파일**을 못 읽으면 Err(사람에게),
/// 다른 계정의 파일을 못 읽으면 그 계정만 건너뛴다 — 안 쓰는 계정의 깨진 파일 하나가 모든 계정의 자율 결제를
/// 계속 세우지 않게(그 파일은 그 계정으로 결제할 때에야 치워진다). 그 계정의 결제 이력은 그동안 근거에서 빠진다.
pub(super) fn paid_in_all(files: &[(PathBuf, String)], own: &PathBuf) -> Result<Vec<Paid>, ()> {
    let mut out = Vec::new();
    for (hot, owner) in files {
        match paid_in_files(hot, owner) {
            Ok(v) => out.extend(v),
            Err(()) if hot != own => {}
            Err(()) => return Err(()),
        }
    }
    Ok(out)
}

/// `paid` 중 이 출처로 결제한 받는 주소들(겹침 없이, 처음 본 순서) — 순수 함수(테스트용).
pub(crate) fn pay_tos_of(paid: &[Paid], origin: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in paid.iter().filter(|p| p.origin.as_deref() == Some(origin)) {
        if !out.contains(&p.to) {
            out.push(p.to.clone());
        }
    }
    out
}

/// 이 출처(판매자)에 전에 결제한 받는 주소들. 빈 목록 = 처음 결제하는 판매자. 내역을 못 읽으면 Err(사람에게).
/// 사람이 바뀐 주소를 승인해 결제하면 그 주소도 여기에 든다 — 그다음부터는 두 주소 모두 아는 주소다.
#[cfg(test)]
pub(super) fn known_pay_tos(origin: &str) -> Result<Vec<String>, ()> {
    Ok(pay_tos_of(&paid_everywhere()?, origin))
}
