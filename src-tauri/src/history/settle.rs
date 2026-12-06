// 정산·체인 확인 결과를 내역에 반영한다(confirm.rs 가 부른다). `history` 의 하위 모듈.

use super::*;

// ── 체인 확인 결과 반영 (confirm.rs) ────────────────────────────────────────────────────

/// 보관 파일의 한 줄 — (원래 바이트, 풀린 기록). 못 읽는 줄은 기록이 None.
pub(super) type ArchiveRow = (Vec<u8>, Option<HistoryEntry>);

/// 보관 파일의 줄들 — (원래 바이트, 풀린 기록). **바이트로** 읽는다: 덧붙이다 끊겨 한글이 잘린 줄이
/// 하나라도 있으면 `read_to_string` 이 통째로 실패해, 그 뒤의 멀쩡한 기록에 결말을 영영 못 적었다. 못 읽는 줄은 바이트 그대로
/// 두고 다시 쓴다. 없는 파일은 빈 목록.
pub(super) fn read_archive_rows(path: &std::path::Path) -> Result<Vec<ArchiveRow>, String> {
    let raw = match fs::read(path) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    Ok(raw
        .split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
        .map(|l| {
            let e = std::str::from_utf8(l)
                .ok()
                .and_then(|t| serde_json::from_str(t).ok());
            (l.to_vec(), e)
        })
        .collect())
}

/// 우리 서명이 detail 에 든 x402 서명 기록의 상태들 — 정산 대기·정산·정산 실패·만료·체인 실패.
pub(crate) fn is_signature_row(status: &str) -> bool {
    matches!(status, "signed" | "settled" | "settle_failed" | "expired" | "reverted")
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

/// 영수증을 기록에 붙인다 — 서명이 맞고, 그 영수증이 **이 결제(우리 서명)** 의 것이고, 요청한 에이전트와 이름이 같을 때만.
/// 정산 파일은 같은 사용자의 아무 프로세스나 쓸 수 있으니, 남의 결제에 엉뚱한 영수증을 붙이지 않게 대조한다.
/// 바뀌었으면 true.
pub(super) fn take_receipt(e: &mut HistoryEntry, s: &Settlement) -> bool {
    if s.receipt.is_none() || e.receipt.is_some() || e.agent.is_empty() {
        return false;
    }
    let reg = crate::agents::registry();
    take_receipt_with(e, s, reg.key_of(&e.agent))
}

/// `take_receipt` 의 순수 부분 — 등록부에 적힌 이 에이전트의 키를 받는다.
pub(super) fn take_receipt_with(e: &mut HistoryEntry, s: &Settlement, registered_key: Option<&str>) -> bool {
    let Some(note) = &s.receipt else { return false };
    if e.receipt.is_some() || e.agent.is_empty() {
        return false;
    }
    let Some(r) = crate::agent_shared::parse_receipt(note) else { return false };
    let key_ok = registered_key == Some(note.signer.as_str());
    // 받는 곳·금액도 이 줄과 같아야 한다 — 다르면 사이드카가 다른 결제의 영수증을 실은 것이다.
    let same_pay = r.pay_to == e.to.trim() && crate::job::usdc_units(&e.amount).is_some_and(|u| r.amount == u.to_string());
    if r.payment_sig != e.detail || r.agent != e.agent || r.mandate != e.mandate || !key_ok || !same_pay {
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

/// 정산 1건을 내역 목록에 적용한다 (순수 함수 — 테스트용).
/// nonce 가 일치하고 아직 "signed" 인 첫 항목을 status="settled"/"settle_failed" + settle_tx 로 갱신.
/// 적용됐으면 true.
///
/// 체인 확인(`confirm.rs`)이 먼저 「settled」 로 바꿔 둔 기록(정산 tx 모름)에도 늦게 온 성공 정산의 tx 를 채운다.
pub(super) fn apply_settlement(list: &mut [HistoryEntry], s: &Settlement) -> bool {
    if s.mark_only() {
        // 우리 서명(detail)이 같은 서명 기록 아무거나 — 결말이 이미 적혔어도(만료 등) 표시는 남긴다(화면이 상태 보고 고른다).
        return match list.iter_mut().find(|e| e.detail == s.nonce && is_signature_row(&e.status)) {
            Some(e) => {
                let before = (e.undelivered, e.delivered);
                e.undelivered = true;
                e.delivered = false;
                (e.undelivered, e.delivered) != before
            }
            None => false,
        };
    }
    for e in list.iter_mut() {
        if s.success && e.status == "settled" && e.settle_tx.is_empty() && e.detail == s.nonce {
            take_receipt(e, s);
            e.settle_tx = s.tx.clone();
            e.undelivered |= s.undelivered;
            e.delivered = (e.delivered || s.verified_delivered(e)) && !e.undelivered;
            return true;
        }
        // 체인 확인이 정산 tx 까지 먼저 채워 둔 기록 — 상태·tx 는 체인이 정했으니 그대로 두고 MCP 가 아는 것
        // (내용을 받았나)만 얹는다 — 이 갈래가 없으면 「내용 못 받음」 이 버려져 기록이 «받음» 처럼 남는다.
        // 바뀐 게 없으면 false — 같은 정산을 두 번 적용해도 «반영됨» 으로 세지 않는다(중복 방지 테스트).
        if e.status == "settled" && !e.settle_tx.is_empty() && e.detail == s.nonce {
            let before = (e.undelivered, e.delivered);
            let got = s.success && take_receipt(e, s);
            e.undelivered |= s.undelivered;
            e.delivered = (e.delivered || s.verified_delivered(e)) && !e.undelivered;
            return got || (e.undelivered, e.delivered) != before;
        }
        if e.status == "signed" && e.detail == s.nonce {
            if s.success {
                take_receipt(e, s);
            }
            e.undelivered |= s.undelivered;
            e.delivered = s.verified_delivered(e) && !e.undelivered;
            e.status = if s.success {
                "settled"
            } else {
                "settle_failed"
            }
            .into();
            e.settle_tx = s.tx.clone();
            return true;
        }
    }
    false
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
    for s in &settlements {
        if let Some(a) = s.account {
            if !indices.contains(&a) {
                indices.push(a);
            }
        }
    }
    let active = crate::wallet::active_account_index();
    if !indices.contains(&active) {
        indices.push(active);
    }
    match crate::wallet::read_encrypted() {
        Ok(w) => {
            for a in w.accounts() {
                if !indices.contains(&a.index) {
                    indices.push(a.index);
                }
            }
        }
        Err(_) => {
            // 계정 목록을 다 못 읽었으면 매칭되지 않은 정산이 다른 계정의 것일 수 있다 → 묶음을 남긴다.
            write_failed = true;
        }
    }
    let all_indices = indices.clone();
    let mut pending: Vec<&Settlement> = settlements.iter().collect();
    let mut applied = 0u32;
    for index in indices {
        if pending.is_empty() {
            break;
        }
        let Ok(hp) = history_path_for_chain(chain_id, index) else {
            write_failed = true;
            continue;
        };
        let mut list = read_history_at(&hp);
        if list.is_empty() {
            if history_unreadable(&hp) {
                write_failed = true;
            }
            continue;
        }
        let before = pending.len();
        pending.retain(|s| !apply_settlement(&mut list, s));
        let hit = (before - pending.len()) as u32;
        if hit > 0 {
            applied += hit;
            // 디스크까지 내린 뒤에야 아래에서 묶음을 지운다 — 전원이 나가 삭제만 남으면 영수증을 되살릴 길이 없다.
            if write_durable_json(&hp, &list).is_err() {
                write_failed = true;
            }
        }
    }
    // 본 파일에서 못 찾은 정산은 **보관 파일**에서 찾는다 — 정산이 늦게 오는 사이 시도가 200건을
    // 넘게 쌓이면 그 「signed」 는 보관 파일로 밀려나 있다. 드문 경로라 보관 파일을 통째로 다시 써도 된다.
    if !pending.is_empty() {
        for &index in &all_indices {
            if pending.is_empty() {
                break;
            }
            let Ok(hp) = history_path_for_chain(chain_id, index) else {
                write_failed = true;
                continue;
            };
            match settle_in_archive(&crate::policy::history_archive_path(&hp), &mut pending) {
                Ok(hit) => applied += hit,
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
        if fs::File::open(dir).and_then(|d| d.sync_all()).is_err() {
            return applied;
        }
    }
    // 읽은 묶음은 지운다 — 매칭 실패분은 버린다(예전과 같다).
    for p in consumed {
        let _ = fs::remove_file(p);
    }
    applied
}

// ── 체인 확인 (confirm.rs) ───────────────────────────────────────────────────────────────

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

/// 보관 파일에서 체인 확인이 묻는 기록의 나이 상한(기록 시각부터). 판정이 영영 안 나는 기록(기록을 잘라 낸 RPC·주소를 모르는
/// 옛 기록)이 보관 파일에 쌓여 10초마다 RPC 를 부르지 않게 — 결말은 대개 몇 분 안에 나고, 일주일이면 넉넉하다.
/// 돌려줄 표시(`refund_due`)는 나이와 무관하게 끝까지 본다(이미 결말이 난 것이라 RPC 가 들지 않는다).
pub(super) const ARCHIVE_CHECK_SECS: u64 = 7 * 24 * 3600;

/// 보관 파일에서 체인 확인이 손댈 기록(확인할 것·돌려줄 것)을 고른다.
///
/// 정산이 늦거나 확인이 밀린 사이 시도가 `HISTORY_HOT_CAP` 건을 넘게 쌓이면 그 «signed» 는 보관 파일로 밀려난다 —
/// 거기서도 결말을 적고 한도를 돌려줘야 한다. 다만 확인은 10초마다 돌고 보관 파일은 몇만 줄일 수 있어서, 고른 목록을
/// (길이·수정 시각)과 함께 기억해 두고 그대로면 다시 읽지 않는다. 보관 파일은 덧붙이기와 원자 교체로만 바뀌니 내용이 바뀌면
/// 둘 중 하나가 반드시 바뀐다. 못 읽었거나 수정 시각을 모르면 기억하지 않는다(다음 차례에 다시 읽는다).
pub(super) fn archive_work(hot: &std::path::Path) -> Vec<HistoryEntry> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    type Stamp = (u64, std::time::SystemTime);
    type Seen = HashMap<PathBuf, (Stamp, Vec<HistoryEntry>)>;
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let path = crate::policy::history_archive_path(hot);
    let Ok(meta) = fs::metadata(&path) else {
        return Vec::new(); // 없는 파일 = 밀려난 기록 없음
    };
    let stamp = meta.modified().ok().map(|m| (meta.len(), m));
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let map = seen.get_or_insert_with(HashMap::new);
    if let (Some(st), Some((old, list))) = (stamp, map.get(&path)) {
        if *old == st {
            return list.clone();
        }
    }
    let Ok(rows) = read_archive_rows(&path) else {
        map.remove(&path);
        return Vec::new();
    };
    let found: Vec<HistoryEntry> = rows
        .into_iter()
        .filter_map(|(_, e)| e)
        .filter(|e| needs_chain_check(e) || e.refund_due)
        .collect();
    match stamp {
        Some(st) => {
            map.insert(path, (st, found.clone()));
        }
        None => {
            map.remove(&path);
        }
    }
    found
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
        let hot_sigs: std::collections::HashSet<String> = hot.iter().map(|e| e.detail.clone()).collect();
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

/// 보관 파일의 기록들을 고쳐 원자 교체한다 — `f` 가 고친 기록(고친 뒤 모양)을 돌려준다. 못 읽는 줄은 바이트 그대로 둔다.
/// 고친 게 없으면 쓰지 않는다. 못 썼으면 Err(호출자는 다음 확인 때 다시 한다).
pub(super) fn rewrite_archive(
    hot: &std::path::Path,
    mut f: impl FnMut(&mut HistoryEntry) -> bool,
) -> Result<Vec<HistoryEntry>, String> {
    let path = crate::policy::history_archive_path(hot);
    let mut rows = read_archive_rows(&path)?;
    let mut changed = Vec::new();
    for (raw, entry) in rows.iter_mut() {
        let Some(e) = entry else { continue };
        if f(e) {
            *raw = serde_json::to_vec(e).map_err(|x| x.to_string())?;
            changed.push(e.clone());
        }
    }
    if !changed.is_empty() {
        let mut body = Vec::new();
        for (raw, _) in &rows {
            body.extend_from_slice(raw);
            body.push(b'\n');
        }
        // 디스크까지 내린다 — 몇만 건이 든 파일을 통째로 바꾸는데, 전원이 나가 빈 파일이 남으면 기록 전체를 잃는다.
        // 디렉터리만 못 내린 건(NotDurable) 새 내용이 이미 제자리라 성공으로 친다.
        match crate::store::write_atomic_durable(&path, &body) {
            Ok(()) | Err(crate::store::DurableError::NotDurable(_)) => {}
            Err(crate::store::DurableError::NotWritten(e)) => return Err(e),
        }
    }
    Ok(changed)
}

/// 체인이 정한 결말 하나를 목록에 적는다 (순수 — 테스트용). 바뀐 기록(바뀐 뒤 모양)을 돌려준다.
/// 그 사이 다른 길(정산 반영 등)이 이미 확인했으면 손대지 않는다.
pub(super) fn apply_verdict(list: &mut [HistoryEntry], sig: &str, v: &crate::confirm::Verdict) -> Option<HistoryEntry> {
    use crate::confirm::Verdict;
    let e = list.iter_mut().find(|e| e.detail == sig && needs_chain_check(e))?;
    match v {
        Verdict::SettledConfirmed { tx } => {
            // confirmed 단계는 잠정 성공만 표시하고 finalized 까지 계속 추적한다.
            if e.status == "settled" && e.settle_tx == *tx {
                return None;
            }
            e.status = "settled".into();
            e.settle_tx = tx.clone();
            return Some(e.clone());
        }
        Verdict::Settled { tx } => {
            e.status = "settled".into();
            e.settle_tx = tx.clone();
        }
        Verdict::Reverted { tx } => {
            e.status = "reverted".into();
            e.settle_tx = tx.clone();
        }
        Verdict::Expired => {
            e.status = "expired".into();
            // 만료 확정 시 판매자가 임의로 적어 둔 tx 힌트를 비운다.
            e.settle_tx.clear();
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
        let hot_sigs: std::collections::HashSet<String> = hot.iter().map(|e| e.detail.clone()).collect();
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
    let Ok(p) = history_path_for(index) else { return };
    let mut rest: Vec<&String> = sigs.iter().collect();
    if !history_unreadable(&p) {
        let mut list = read_history_at(&p);
        let mut hit = false;
        for e in list.iter_mut().filter(|e| e.refund_due && sigs.contains(&e.detail)) {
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

/// 보관 파일에서 정산을 찾아 반영한다 — 맞은 게 있으면 파일을 통째로 원자 교체한다. 반환 = 반영 건수.
/// 없는 파일은 0. 못 읽는 줄은 그대로 둔다(버리면 다시 쓸 때 사라진다).
pub(super) fn settle_in_archive(path: &PathBuf, pending: &mut Vec<&Settlement>) -> Result<u32, String> {
    // 바이트로 읽는다 — 한글이 잘린 줄 하나가 파일 전체 읽기를 실패시켜 보관된 signed 에 정산이 영영 안 붙었다.
    let mut rows = read_archive_rows(path)?;
    let mut hit = 0u32;
    pending.retain(|s| {
        for (raw, entry) in rows.iter_mut() {
            let Some(e) = entry else { continue };
            if apply_settlement(std::slice::from_mut(e), s) {
                if let Ok(new_line) = serde_json::to_vec(e) {
                    *raw = new_line;
                }
                hit += 1;
                return false;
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
    Ok(hit)
}

/// `write_json` 의 디스크까지 내리는 판 — 정산 묶음을 지우기 전에 쓴다. 디렉터리를 못 내린 것도 실패로 친다(묶음을 남긴다).
fn write_durable_json(path: &std::path::PathBuf, list: &[HistoryEntry]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    crate::store::write_atomic_durable(path, json.as_bytes()).map_err(|e| match e {
        crate::store::DurableError::NotWritten(m) | crate::store::DurableError::NotDurable(m) => m,
    })
}
