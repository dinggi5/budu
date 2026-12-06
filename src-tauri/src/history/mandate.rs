// 위임장 사용액 집계 및 에이전트별 최근 기록 조회.

use super::*;

/// 위임장 사용액을 못 센 이유 — 화면·AI에게 고칠 길을 다르게 말한다(`agents.rs usage_reason`).
#[derive(Debug, PartialEq)]
pub(crate) enum UsageError {
    /// 본 파일을 못 읽음·위임장을 준 뒤 깨져 옆으로 치움·보관 파일을 못 읽음.
    Unreadable,
    /// 보관 파일에 이 위임장 줄기와 관련 있어 보이는 깨진 줄이 있다(`damage_touches`). 값 = 보관 파일 경로.
    ArchiveDamaged(PathBuf),
}

/// 위임장 사용액 — (전체, 오늘) USDC base unit. 그 위임장 줄기(`ids`)가 적힌 서명 기록 중 «안 나감» 이 아닌 것만 센다
/// (정산 대기·정산·정산 실패·모름). 만료·되돌림으로 닫힌 결제는 저절로 빠진다 — 따로 환불 장부가 필요 없다.
/// 본 파일 + 보관 파일(넘친 기록도 센다). 오늘 = 예약한 날(없으면 기록 시각)의 UTC 일. 셀 수 없으면 Err — 부르는 쪽이 막는다.
pub(crate) fn mandate_usage(ids: &[String], since: u64, today: u64) -> Result<(u64, u64), UsageError> {
    if ids.is_empty() {
        return Ok((0, 0));
    }
    let hot = history_path().map_err(|_| UsageError::Unreadable)?;
    // 닫힌 쪽 — 못 읽는 본 파일, 위임장을 준 뒤 깨져 옆으로 치운 본 파일엔 이 위임장으로 나간 결제가 있었을 수 있다.
    if history_unreadable(&hot)
        || set_aside_recently(&hot, now_secs(), now_secs().saturating_sub(since))
    {
        return Err(UsageError::Unreadable);
    }
    let mut list = read_history_at(&hot);
    let arch = crate::policy::history_archive_path(&hot);
    // 보관 파일의 깨진 줄 — 이 줄기와 관련 있어 보이면 막는다(그 줄이 이 위임장으로 나간 결제였을 수 있다).
    // 관련 없어 보이면 건너뛴다: 한 줄 깨졌다고 모든 AI 예산을 멈추지 않는다. 판정 근거가 남지 않을 만큼 잘린 줄은 알 길이 없다.
    let mut damaged: Vec<String> = Vec::new();
    let mut note = |line: &str| {
        if damage_touches(line, ids) {
            damaged.push(line.to_string());
        }
        false
    };
    // 보관 파일 끝(256KB)이 줄기 첫 판 시각보다 옛 기록까지 닿으면 그걸로 충분하고, 아니면 보관 파일 전체를 읽는다
    // — 끝만 읽으면 오래 쓴 위임장의 옛 결제가 창 밖으로 밀려 사용액이 줄었다(예산 상한이 사라짐).
    let (tail, whole) = read_archive_tail(&arch, &mut note).map_err(|_| UsageError::Unreadable)?;
    if whole || tail.first().is_some_and(|e| e.ts < since) {
        list.extend(tail);
    } else {
        damaged.clear(); // 끝부분에서 본 줄은 아래 전체 읽기에서 다시 본다
        for (raw, e) in read_archive_rows(&arch).map_err(|_| UsageError::Unreadable)? {
            match e {
                Some(e) => list.push(e),
                None => {
                    let line = String::from_utf8_lossy(&raw);
                    if damage_touches(&line, ids) {
                        damaged.push(line.into_owned());
                    }
                }
            }
        }
    }
    // 덧붙이다 죽은 반쪽 줄은 다음 덧붙이기가 온전한 줄로 다시 적는다(`append_archive`) — 그 서명이 온전한 줄에 있으면 봐준다.
    // 서명(detail)은 직렬화에서 위임장 칸보다 앞이라, 위임장 칸이 보이는 반쪽 줄엔 서명이 통째로 들어 있다.
    let recorded = |sig: &str| list.iter().any(|e| e.detail == sig);
    if damaged.iter().any(|l| !damaged_detail(l).is_some_and(&recorded)) {
        return Err(UsageError::ArchiveDamaged(arch));
    }
    sum_mandate(&list, ids, today).map_err(|()| UsageError::Unreadable)
}

/// 깨진 줄에서 서명(detail) 값 — 닫는 따옴표까지 온전할 때만.
pub(super) fn damaged_detail(line: &str) -> Option<&str> {
    let i = line.find("\"detail\":\"")? + "\"detail\":\"".len();
    let rest = &line[i..];
    let v = &rest[..rest.find('"')?];
    (!v.is_empty() && !v.contains('\\')).then_some(v)
}

/// 깨진 보관 줄이 이 위임장 줄기와 관련 있어 보이나 — 줄기의 판 id 가 들어 있거나, 위임장 칸이 비어 있지 않다(다른 판이라도 닫힌 쪽).
pub(super) fn damage_touches(line: &str, ids: &[String]) -> bool {
    if ids.iter().any(|id| !id.is_empty() && line.contains(id.as_str())) {
        return true;
    }
    line.match_indices("\"mandate\"").any(|(i, k)| {
        let rest = line[i + k.len()..].trim_start();
        rest.strip_prefix(':')
            .map(str::trim_start)
            .is_some_and(|v| v.starts_with('"') && !v.starts_with("\"\""))
    })
}

/// 사용액 합 (순수 함수 — 테스트용). 본 파일·보관 파일 겹침은 서명(detail)으로 한 번만.
/// 위임장에 속한 기록의 금액이 파싱되지 않으면 0 으로 삼키지 않고 Err(())(닫힌 쪽).
pub(super) fn sum_mandate(list: &[HistoryEntry], ids: &[String], today: u64) -> Result<(u64, u64), ()> {
    let mut seen = std::collections::HashSet::new();
    let (mut all, mut day) = (0u64, 0u64);
    for e in list.iter().filter(|e| !e.mandate.is_empty() && ids.contains(&e.mandate)) {
        if !matches!(
            e.status.as_str(),
            "signed" | "settled" | "settle_failed" | "unknown"
        ) {
            continue;
        }
        if !seen.insert(e.detail.clone()) {
            continue;
        }
        let u = crate::job::usdc_units(&e.amount).ok_or(())?;
        all = all.saturating_add(u);
        let d = if e.reserved_day > 0 {
            e.reserved_day
        } else {
            e.ts / 86_400
        };
        if d == today {
            day = day.saturating_add(u);
        }
    }
    Ok((all, day))
}

/// 이 에이전트의 최근 기록 n 건(새것 먼저) — AI 연결 화면.
/// 내역 화면(`get_history`)과 같은 거름 — 주인이 다른 기록은 빼고, 사유에 섞인 URL 의 비밀은 가린다.
pub(crate) fn recent_for_agent(agent: &str, n: usize) -> Vec<HistoryEntry> {
    let Ok(hot) = history_path() else {
        return Vec::new();
    };
    let owner = crate::wallet::active_account()
        .map(|a| a.address)
        .unwrap_or_default();
    let mut list: Vec<HistoryEntry> = read_history_at(&hot)
        .into_iter()
        .filter(|e| e.agent == agent && crate::policy::history_owned_by(e, &owner))
        .collect();
    list.sort_by_key(|e| std::cmp::Reverse(e.ts));
    list.truncate(n);
    redact_details(list)
}
