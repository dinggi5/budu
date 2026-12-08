// x402 정산 결과(MCP `x402_settlements.json`)를 내역에 반영한다. `history` 의 하위 모듈.

use super::*;

/// 우리 서명이 detail 에 든 x402 서명 기록의 상태들 — 정산 대기·정산·정산 실패·만료·체인 실패.
pub(crate) fn is_signature_row(status: &str) -> bool {
    matches!(
        status,
        "signed" | "settled" | "settle_failed" | "expired" | "reverted"
    )
}

/// MCP가 기록한 정산 결과 1건. nonce 로 "signed" 내역과 매칭한다.
#[derive(Deserialize)]
pub(super) struct Settlement {
    /// 서명 인가의 nonce("0x..") — history 의 detail 과 일치해야 매칭.
    pub(super) nonce: String,
    /// 온체인 정산 tx 해시.
    pub(super) tx: String,
    /// 페이실리테이터 정산 성공 여부.
    pub(super) success: bool,
    /// 응답 내용을 끝까지 못 받았다. `tx` 가 비고 `success` 가 거짓이면 **표시만** 하는 기록 — 상태는 그대로 둔다.
    #[serde(default)]
    pub(super) undelivered: bool,
    /// 내용을 끝까지 받았다 — MCP 가 성공 정산과 함께만 싣는 긍정 신호. 옛 MCP 는 안 실어 false.
    #[serde(default)]
    pub(super) delivered: bool,
    /// 조달 영수증(에이전트 키 서명) — 내용을 끝까지 받은 결제만 온다.
    #[serde(default)]
    pub(super) receipt: Option<crate::agent_shared::SignedNote>,
    /// 결제 시점 계정 인덱스 힌트(있으면 해당 계정 내역부터 우선 탐색).
    #[serde(default)]
    pub(super) account: Option<u32>,
}

/// 영수증을 기록에 붙인다 — 서명·이 결제·에이전트·지불 지갑·체인이 모두 일치할 때만.
/// 위임장 파일 일시적 읽기 오류는 Err(())로 올려 정산 묶음을 지우지 않고 다음 폴링에 재시도한다.
pub(super) fn take_receipt_ctx(e: &mut HistoryEntry, s: &Settlement, chain_id: u64, owner: &str) -> Result<bool, ()> {
    if s.receipt.is_none() || e.receipt.is_some() || e.agent.is_empty() {
        return Ok(false);
    }
    if !e.mandate.is_empty() {
        let from = if !e.from.is_empty() { e.from.as_str() } else { owner };
        let key = crate::agents::mandate_agent_key(chain_id, &e.mandate, &e.agent, from).map_err(|_| ())?;
        return Ok(take_receipt_with(e, s, key.as_deref()));
    }
    let reg = crate::agents::registry();
    Ok(take_receipt_with(e, s, reg.key_of(&e.agent)))
}

/// `take_receipt` 의 순수 부분 — 기대하는 에이전트 공개키를 받는다.
pub(super) fn take_receipt_with(
    e: &mut HistoryEntry,
    s: &Settlement,
    registered_key: Option<&str>,
) -> bool {
    let Some(note) = &s.receipt else {
        return false;
    };
    if e.receipt.is_some() || e.agent.is_empty() {
        return false;
    }
    let Some(r) = crate::agent_shared::parse_receipt(note) else {
        return false;
    };
    let key_ok = registered_key == Some(note.signer.as_str());
    // 받는 곳·금액·정산 거래 ID 도 이 줄과 같아야 한다 — 다르면 다른 결제의 영수증이거나 판매자가 정산 ID 를 속인 것이다.
    let same_pay = r.pay_to == e.to.trim()
        && crate::job::usdc_units(&e.amount).is_some_and(|u| r.amount == u.to_string());
    let expected_tx = if !e.settle_tx.is_empty() {
        e.settle_tx.as_str()
    } else {
        s.tx.as_str()
    };
    let same_tx = expected_tx.is_empty() || r.settle_tx == expected_tx;
    if r.payment_sig != e.detail
        || r.agent != e.agent
        || r.mandate != e.mandate
        || !key_ok
        || !same_pay
        || !same_tx
    {
        return false;
    }
    e.receipt = Some(note.clone());
    true
}

impl Settlement {
    /// 이 정산이 «내용 받음» 을 신뢰할 수 있는가:
    /// - 받음과 못 받음이 같이 오면 못 받음이 이긴다.
    /// - 등록된 에이전트 결제(`!e.agent.is_empty()`)는 검증 통과한 에이전트 서명 영수증(`e.receipt.is_some()`)이 있어야만 인정한다.
    /// - 영수증이 첨부됐는데 검증에 실패했다면(`s.receipt.is_some()` && `e.receipt.is_none()`) 인정하지 않는다.
    fn verified_delivered(&self, e: &HistoryEntry) -> bool {
        if !(self.success && self.delivered && !self.undelivered) {
            return false;
        }
        if !e.agent.is_empty() || self.receipt.is_some() {
            return e.receipt.is_some();
        }
        true
    }

    /// 상태는 건드리지 않고 「내용 못 받음」 만 붙이는 기록인가.
    fn mark_only(&self) -> bool {
        self.undelivered && self.tx.is_empty() && !self.success
    }
}

pub(super) fn settlements_path_for(chain_id: u64) -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(crate::policy::chain_file_name(chain_id, "x402_settlements")))
}

#[cfg(test)]
pub(super) fn apply_settlement(list: &mut [HistoryEntry], s: &Settlement) -> bool {
    apply_settlement_ctx(list, s, crate::chain::active_chain().chain_id, "").unwrap_or(false)
}

pub(super) fn apply_settlement_ctx(list: &mut [HistoryEntry], s: &Settlement, chain_id: u64, owner: &str) -> Result<bool, ()> {
    if s.mark_only() {
        return Ok(match list.iter_mut().find(|e| e.detail == s.nonce && is_signature_row(&e.status)) {
            Some(e) => {
                let before = (e.undelivered, e.delivered);
                e.undelivered = true;
                e.delivered = false;
                (e.undelivered, e.delivered) != before
            }
            None => false,
        });
    }
    for e in list.iter_mut() {
        if s.success && e.status == "settled" && e.settle_tx.is_empty() && e.detail == s.nonce {
            take_receipt_ctx(e, s, chain_id, owner)?;
            e.settle_tx = s.tx.clone();
            e.undelivered |= s.undelivered;
            e.delivered = (e.delivered || s.verified_delivered(e)) && !e.undelivered;
            return Ok(true);
        }
        if e.status == "settled" && !e.settle_tx.is_empty() && e.detail == s.nonce {
            let before = (e.undelivered, e.delivered);
            let got = if s.success { take_receipt_ctx(e, s, chain_id, owner)? } else { false };
            e.undelivered |= s.undelivered;
            e.delivered = (e.delivered || s.verified_delivered(e)) && !e.undelivered;
            return Ok(got || (e.undelivered, e.delivered) != before);
        }
        if e.status == "signed" && e.detail == s.nonce {
            if s.success {
                take_receipt_ctx(e, s, chain_id, owner)?;
            }
            e.undelivered |= s.undelivered;
            e.delivered = s.verified_delivered(e) && !e.undelivered;
            e.status = if s.success { "settled" } else { "settle_failed" }.into();
            e.settle_tx = s.tx.clone();
            return Ok(true);
        }
    }
    Ok(false)
}

/// 정산 파일을 고유한 이름으로 가져와(rename) 가져온 묶음 전부를 읽는다 — 전에 읽다 실패해 남겨 둔 묶음 포함.
/// 반환 = (정산들, 다 읽어서 지워도 되는 파일들). **경로를 받는다** — 테스트가 실지갑을 안 건드리게.
pub(super) fn claim_settlements(path: &std::path::Path) -> (Vec<Settlement>, Vec<PathBuf>) {
    let Some(dir) = path.parent().map(PathBuf::from) else {
        return (Vec::new(), Vec::new());
    };
    let stem = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let claim_prefix = format!(".{stem}.claimed.");
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if fs::metadata(path).is_ok() {
        // 이름은 가져올 때마다 다르다(초 단위로 지으면 같은 초의 두 번째가 첫 번째를 덮었다).
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // 프로세스 id 도 싣는다 — 순번은 프로세스마다 0 부터라, 같은 초에 앱이 재시작하면 남겨 둔 묶음을 덮는다.
        let name = format!("{claim_prefix}{}.{}.{n}", now_secs(), std::process::id());
        let _ = fs::rename(path, dir.join(name));
    }
    // 가져온 묶음 전부 — 방금 것과, 전에 **읽다 실패해 남겨 둔** 것(못 읽었다고 지우면 영영 잃는다).
    let mut settlements: Vec<Settlement> = Vec::new();
    let mut consumed: Vec<PathBuf> = Vec::new();
    for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
        if !e.file_name().to_string_lossy().starts_with(&claim_prefix) {
            continue;
        }
        let Ok(raw_bytes) = fs::read(e.path()) else {
            continue; // 다음 폴링에 다시
        };
        let is_stale = || {
            e.metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > std::time::Duration::from_secs(60))
        };
        // 배열의 원소 하나가 깨졌더라도 같은 묶음의 멀쩡한 정산은 살린다.
        // 깨진 묶음은 claim 접두사 **밖**(`quarantine_...`)으로 격리해 다음 폴링에 반복 집히지 않게 한다.
        let Ok(items) = serde_json::from_slice::<Vec<serde_json::Value>>(&raw_bytes) else {
            if is_stale() {
                let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let broken = dir.join(format!(
                    "quarantine_{stem}.broken.{}.{}.{n}",
                    now_secs(),
                    std::process::id()
                ));
                let _ = fs::rename(e.path(), broken);
            }
            continue;
        };
        let mut bad_items = Vec::new();
        for item in items {
            match serde_json::from_value::<Settlement>(item.clone()) {
                Ok(s) => settlements.push(s),
                Err(_) => bad_items.push(item),
            }
        }
        if !bad_items.is_empty() {
            let Ok(json) = serde_json::to_vec(&bad_items) else {
                continue;
            };
            let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let broken = dir.join(format!(
                "quarantine_{stem}.broken.{}.{}.{n}",
                now_secs(),
                std::process::id()
            ));
            // 격리 사본이 디스크에 저장되지 않았으면 원본 묶음을 지우지 않는다.
            if matches!(
                crate::store::write_atomic_durable(&broken, &json),
                Err(crate::store::DurableError::NotWritten(_))
            ) {
                continue;
            }
        }
        consumed.push(e.path());
    }
    (settlements, consumed)
}

/// MCP가 남긴 x402 정산 결과를 읽어 내역에 반영한다 (GUI 1초 폴링). 반영 건수를 돌려준다.
#[tauri::command]
pub(crate) fn apply_x402_settlements() -> u32 {
    if !crate::store::app_lock_held() {
        return 0;
    }
    // 체인을 한 번만 고정한다 — 정산 파일 선택과 계정별 내역 경로가 같은 체인을 보게.
    let chain_id = crate::chain::active_chain().chain_id;
    let path = match settlements_path_for(chain_id) {
        Ok(p) => p,
        Err(_) => return 0,
    };
    let _g = history_guard();
    let (settlements, consumed) = claim_settlements(&path);
    if consumed.is_empty() {
        return 0; // 처리할 정산 없음 (대부분의 폴링)
    }
    // 힌트 계정 → 활성 계정 → 나머지 계정 순. 지갑 파일을 못 읽어 계정 목록이 불완전하면 묶음을 지우지 않는다.
    let mut write_failed = false;
    let mut indices: Vec<u32> = Vec::new();
    let mut owners: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
    for s in &settlements {
        if let Some(a) = s.account {
            if !indices.contains(&a) { indices.push(a); }
        }
    }
    let active = crate::wallet::active_account_index();
    if !indices.contains(&active) { indices.push(active); }
    if let Ok(a) = crate::wallet::active_account() { owners.insert(a.index, a.address); }
    match crate::wallet::read_encrypted() {
        Ok(w) => {
            for a in w.accounts() {
                owners.insert(a.index, a.address.clone());
                if !indices.contains(&a.index) { indices.push(a.index); }
            }
        }
        Err(_) => write_failed = true,
    }
    let all_indices = indices.clone();
    let mut pending: Vec<&Settlement> = settlements.iter().collect();
    let mut applied = 0u32;
    for index in indices {
        if pending.is_empty() { break; }
        let Ok(hp) = history_path_for_chain(chain_id, index) else { write_failed = true; continue; };
        let mut list = read_history_at(&hp);
        if list.is_empty() {
            if history_unreadable(&hp) { write_failed = true; }
            continue;
        }
        let owner = owners.get(&index).map(|s| s.as_str()).unwrap_or("");
        let before = pending.len();
        pending.retain(|s| match apply_settlement_ctx(&mut list, s, chain_id, owner) {
            Ok(matched) => !matched,
            Err(()) => { write_failed = true; true }
        });
        let hit = (before - pending.len()) as u32;
        if hit > 0 {
            applied += hit;
            if write_durable_json(&hp, &list).is_err() { write_failed = true; }
        }
    }
    if !pending.is_empty() {
        for &index in &all_indices {
            if pending.is_empty() { break; }
            let Ok(hp) = history_path_for_chain(chain_id, index) else { write_failed = true; continue; };
            let owner = owners.get(&index).map(|s| s.as_str()).unwrap_or("");
            match settle_in_archive_ctx(&crate::policy::history_archive_path(&hp), &mut pending, chain_id, owner) {
                Ok((hit, retry)) => { applied += hit; write_failed |= retry; }
                Err(_) => write_failed = true,
            }
        }
    }
    if write_failed {
        return applied;
    }
    // 지우기 전에 내역 폴더를 디스크까지 내린다 — 앞선 폴링이 디렉터리만 못 내린 반영(NotDurable)은
    // 이번엔 「이미 반영됨」 으로 보여 다시 쓰지 않으므로, 여기서 내리지 못하면 묶음을 남긴다.
    for index in all_indices {
        let Ok(hp) = history_path_for_chain(chain_id, index) else { continue };
        let Some(dir) = hp.parent() else { continue };
        if budu_shared::sync_dir(dir).is_err() {
            return applied;
        }
    }
    // 읽은 묶음은 지운다 — 매칭 실패분은 버린다(예전과 같다).
    for p in consumed {
        let _ = fs::remove_file(p);
    }
    applied
}

#[cfg(test)]
pub(super) fn settle_in_archive(path: &PathBuf, pending: &mut Vec<&Settlement>) -> Result<u32, String> {
    settle_in_archive_ctx(path, pending, crate::chain::active_chain().chain_id, "").map(|(h, _)| h)
}

pub(super) fn settle_in_archive_ctx(
    path: &PathBuf,
    pending: &mut Vec<&Settlement>,
    chain_id: u64,
    owner: &str,
) -> Result<(u32, bool), String> {
    let mut rows = read_archive_rows(path)?;
    let mut hit = 0u32;
    let mut retry = false;
    pending.retain(|s| {
        for (raw, entry) in rows.iter_mut() {
            let Some(e) = entry else { continue };
            match apply_settlement_ctx(std::slice::from_mut(e), s, chain_id, owner) {
                Ok(true) => {
                    if let Ok(new_line) = serde_json::to_vec(e) { *raw = new_line; }
                    hit += 1;
                    return false;
                }
                Ok(false) => {}
                Err(()) => { retry = true; return true; }
            }
        }
        true
    });
    if hit > 0 {
        let mut body = Vec::new();
        for (raw, _) in &rows {
            body.extend_from_slice(raw);
            body.push(b'\n');
        }
        crate::store::write_atomic_durable(path, &body).map_err(|e| match e {
            crate::store::DurableError::NotWritten(m) | crate::store::DurableError::NotDurable(m) => m,
        })?;
    }
    Ok((hit, retry))
}
