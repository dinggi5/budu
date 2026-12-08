// 체인 확인 결과 반영 (`confirm/mod.rs` 가 호출) — 확인할 기록 선별, 판정 반영, 환불 대상 조회·해제.

use super::*;

/// 체인에서 결말을 찾아야 하는 서명 기록인가 — 정산 대기·정산(판매자 말뿐)·정산 실패 가운데 아직 확인 안 했고,
/// 우리 서명과 마지막 유효 블록 높이가 있는 것. 옛 기록(높이 0)은 판정할 수 없어 건드리지 않는다.
pub(crate) fn needs_chain_check(e: &HistoryEntry) -> bool {
    matches!(e.status.as_str(), "signed" | "settled" | "settle_failed")
        && !e.checked
        && e.valid_until > 0
        && crate::solana::is_signature(&e.detail)
}

/// 내역을 볼 계정들 — 활성 계정 먼저, 그다음 지갑의 다른 계정.
pub(super) fn history_indices() -> Vec<u32> {
    let mut indices = vec![crate::wallet::active_account_index()];
    if let Ok(w) = crate::wallet::read_encrypted() {
        for a in w.accounts() {
            if !indices.contains(&a.index) {
                indices.push(a.index);
            }
        }
    }
    indices
}

/// 7일이 지난 보관 기록의 저빈도 재확인 간격(1시간) — 영영 포기하지 않고 아카이브 RPC 가 생겼을 때 복구한다.
const OLD_ARCHIVE_RECHECK_SECS: u64 = 3600;

/// 확인할 기록들 — (계정 번호, 기록). 활성 체인의 모든 계정 본 파일을 먼저(오래된 보관 기록이 새 결제의 확인을 늦추지 않게),
/// 그다음 보관 파일. 본 파일에 같은 서명이 있으면 보관 사본은 빼고 본 파일 것을 믿는다(사본이 따로 판정돼 엇갈리지 않게).
pub(crate) fn chain_candidates() -> Vec<(u32, HistoryEntry)> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST_OLD_CHECK: AtomicU64 = AtomicU64::new(0);
    let now = now_secs();
    let prev_old = LAST_OLD_CHECK.load(Ordering::Relaxed);
    let check_old = prev_old == 0 || now.saturating_sub(prev_old) >= OLD_ARCHIVE_RECHECK_SECS;
    if check_old {
        LAST_OLD_CHECK.store(now, Ordering::Relaxed);
    }
    let mut out = Vec::new();
    let mut archived = Vec::new();
    for i in history_indices() {
        let Ok(p) = history_path_for(i) else { continue };
        let hot = read_history_at(&p);
        let hot_sigs: std::collections::HashSet<String> =
            hot.iter().map(|e| e.detail.clone()).collect();
        out.extend(hot.into_iter().filter(needs_chain_check).map(|e| (i, e)));
        archived.extend(
            archive_work(&p)
                .into_iter()
                .filter(|e| needs_chain_check(e) && !hot_sigs.contains(&e.detail))
                .filter(|e| check_old || e.ts.saturating_add(ARCHIVE_CHECK_SECS) >= now)
                .map(|e| (i, e)),
        );
    }
    out.extend(archived);
    out
}

/// 체인이 정한 결말 하나를 목록에 적는다 (순수 — 테스트용). 바뀐 기록(바뀐 뒤 모양)을 돌려준다.
/// 그 사이 다른 길(정산 반영 등)이 이미 확인했으면 손대지 않는다.
pub(super) fn apply_verdict(
    list: &mut [HistoryEntry],
    sig: &str,
    v: &crate::confirm::Verdict,
) -> Option<HistoryEntry> {
    use crate::confirm::Verdict;
    let e = list
        .iter_mut()
        .find(|e| e.detail == sig && needs_chain_check(e))?;
    match v {
        Verdict::SettledConfirmed { tx } => {
            // confirmed 단계는 잠정 성공만 표시하고 finalized 까지 계속 추적한다.
            let stale_receipt = e
                .receipt
                .as_ref()
                .is_some_and(|n| crate::agent_shared::parse_receipt(n).is_none_or(|r| r.settle_tx != *tx));
            if e.status == "settled" && e.settle_tx == *tx && !stale_receipt {
                return None;
            }
            e.status = "settled".into();
            e.settle_tx = tx.clone();
            if stale_receipt {
                e.receipt = None;
                e.delivered = false;
            }
            return Some(e.clone());
        }
        Verdict::Settled { tx } => {
            e.status = "settled".into();
            e.settle_tx = tx.clone();
            if e.receipt
                .as_ref()
                .is_some_and(|n| crate::agent_shared::parse_receipt(n).is_none_or(|r| r.settle_tx != *tx))
            {
                e.receipt = None;
                e.delivered = false;
            }
        }
        Verdict::Reverted { tx } => {
            e.status = "reverted".into();
            e.settle_tx = tx.clone();
            e.receipt = None;
            e.delivered = false;
        }
        Verdict::Expired => {
            e.status = "expired".into();
            // 만료 확정 시 판매자가 임의로 적어 둔 tx 힌트와 영수증을 비운다.
            e.settle_tx.clear();
            e.receipt = None;
            e.delivered = false;
        }
    }
    e.checked = true;
    e.refund_due = matches!(e.status.as_str(), "expired" | "reverted");
    Some(e.clone())
}

/// 계정 `index` 의 내역에 결말들을 적는다 — 본 파일에 없는 서명은 보관 파일에서 찾는다. 바뀐 기록을 돌려준다.
/// 「안 나감」 은 같은 쓰기에 `refund_due` 가 실린다(돌려주기는 `confirm::settle_refunds`). 못 쓴 쪽은 다음 확인 때 다시 판정한다.
pub(crate) fn apply_chain_verdicts(
    index: u32,
    verdicts: &[(String, crate::confirm::Verdict)],
) -> Vec<HistoryEntry> {
    let _g = history_guard();
    let Ok(p) = history_path_for(index) else {
        return Vec::new();
    };
    let mut changed = Vec::new();
    let mut rest = Vec::new();
    // 본 파일이 깨져 있으면 본 파일엔 손대지 않고(다음 기록이 옆으로 치운다) 보관 파일 쪽 결말만 적는다.
    if history_unreadable(&p) {
        rest.extend(verdicts.iter().map(|(sig, v)| (sig, v)));
    } else {
        let mut list = read_history_at(&p);
        for (sig, v) in verdicts {
            match apply_verdict(&mut list, sig, v) {
                Some(e) => changed.push(e),
                None => rest.push((sig, v)),
            }
        }
        if !changed.is_empty() && write_json(p.clone(), &list).is_err() {
            changed.clear();
        }
    }
    if !rest.is_empty() {
        let in_archive = rewrite_archive(&p, |e| {
            rest.iter()
                .any(|(sig, v)| apply_verdict(std::slice::from_mut(e), sig, v).is_some())
        });
        changed.extend(in_archive.unwrap_or_default());
    }
    changed
}

/// 돌려줄 게 남은 「안 나감」 기록들 — (계정 번호, 기록). 본 파일 + 보관 파일. 본 파일에 같은 서명이 있으면 보관 사본은 뺀다
/// (본 파일 것이 결말의 정본 — 나간 결제의 옛 사본이 «안 나감» 으로 돌려받지 않게).
/// 체인 확인(`checked`)을 거쳐 `expired`·`reverted` 로 닫힌 기록만 고른다.
pub(crate) fn refunds_due() -> Vec<(u32, HistoryEntry)> {
    let eligible = |e: &HistoryEntry| {
        e.refund_due && e.checked && matches!(e.status.as_str(), "expired" | "reverted")
    };
    let mut out = Vec::new();
    for i in history_indices() {
        let Ok(p) = history_path_for(i) else { continue };
        let hot = read_history_at(&p);
        let hot_sigs: std::collections::HashSet<String> =
            hot.iter().map(|e| e.detail.clone()).collect();
        out.extend(hot.into_iter().filter(&eligible).map(|e| (i, e)));
        out.extend(
            archive_work(&p)
                .into_iter()
                .filter(|e| eligible(e) && !hot_sigs.contains(&e.detail))
                .map(|e| (i, e)),
        );
    }
    out
}

/// 돌려준 기록들의 `refund_due` 를 내린다(본 파일, 거기 없는 건 보관 파일 — 파일마다 한 번에). 못 썼으면 다음 확인 때
/// 한 번 더 돌려준다(기록 키로 한 번만이라 무해).
pub(crate) fn clear_refund_due(index: u32, sigs: &[String]) {
    if sigs.is_empty() {
        return;
    }
    let _g = history_guard();
    let Ok(p) = history_path_for(index) else {
        return;
    };
    let mut rest: Vec<&String> = sigs.iter().collect();
    if !history_unreadable(&p) {
        let mut list = read_history_at(&p);
        let mut hit = false;
        for e in list
            .iter_mut()
            .filter(|e| e.refund_due && sigs.contains(&e.detail))
        {
            e.refund_due = false;
            hit = true;
            rest.retain(|s| **s != e.detail);
        }
        if hit {
            let _ = write_json(p.clone(), &list);
        }
    }
    if rest.is_empty() {
        return;
    }
    let _ = rewrite_archive(&p, |e| {
        let due = e.refund_due && rest.iter().any(|s| **s == e.detail);
        if due {
            e.refund_due = false;
        }
        due
    });
}
