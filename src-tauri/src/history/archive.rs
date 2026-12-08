// 거래 내역 보관 파일(NDJSON) 읽기·덧붙이기·원자 교체·체인 확인 대상 캐시.

use super::*;

/// 보관 파일의 한 줄 — (원래 바이트, 풀린 기록). 못 읽는 줄은 기록이 None.
pub(super) type ArchiveRow = (Vec<u8>, Option<HistoryEntry>);

/// 보관 파일에서 체인 확인이 묻는 기록의 나이 상한(기록 시각부터). 판정이 영영 안 나는 기록(기록을 잘라 낸 RPC·주소를 모르는
/// 옛 기록)이 보관 파일에 쌓여 10초마다 RPC 를 부르지 않게 — 결말은 대개 몇 분 안에 나고, 일주일이면 넉넉하다.
/// 돌려줄 표시(`refund_due`)는 나이와 무관하게 끝까지 본다(이미 결말이 난 것이라 RPC 가 들지 않는다).
pub(super) const ARCHIVE_CHECK_SECS: u64 = 7 * 24 * 3600;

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

/// 보관 파일에 쓸 줄들 — 넘겨받은 기록(최신순)을 **오래된 것부터** 한 줄씩. 순수 함수(테스트용).
/// `tail` = 보관 파일 끝의 기록들(오래된 순). 쓸 기록의 **앞부분이 보관 파일의 끝부분과 겹치면** 그만큼 뺀다 —
/// 덧붙인 뒤 본 파일을 쓰기 전에 죽으면 그 기록들이 본 파일에도 남아, 다음 번에 또 밀려나며 두 번 적힌다.
/// 🔴 한때 마지막 한 줄만 비교했다 — 보관에 실패해 본 파일이 cap 을 넘긴 뒤 여러 건을 한꺼번에
/// 옮기다 죽으면, 첫 기록이 마지막 줄과 달라 겹친 구간 전체가 다시 적혔다.
/// 이제 기록마다 고유 `id` 가 있어 「모든 필드가 같은 두 기록」이 없다 — 같은 초·같은 금액·같은 사유가 연달아도
/// 서로 다른 기록으로 본다. id 가 없는 옛 기록끼리는 여전히 하나로 볼 수 있다.
pub(super) fn archive_lines(evicted: &[HistoryEntry], tail: &[HistoryEntry]) -> String {
    let oldest_first: Vec<&HistoryEntry> = evicted.iter().rev().collect();
    let overlap = (1..=oldest_first.len().min(tail.len()))
        .rev()
        .find(|&m| {
            tail[tail.len() - m..]
                .iter()
                .zip(&oldest_first[..m])
                .all(|(a, b)| a == *b)
        })
        .unwrap_or(0);
    let mut out = String::new();
    for e in &oldest_first[overlap..] {
        if let Ok(line) = serde_json::to_string(e) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

/// 보관 파일 끝의 기록들(오래된 순) — 끝의 256KB 만 읽는다(보관 파일은 몇 MB 까지 커질 수 있다).
/// 자른 자리가 한글 글자 중간일 수 있어 손실 허용 변환으로 읽는다(`read_to_string` 은 거기서 통째로 실패했다).
/// 잘린 첫 줄은 JSON 이 아니라 걸러진다.
pub(super) fn archive_tail(path: &std::path::Path) -> Vec<HistoryEntry> {
    read_archive_tail(path, &mut |_| false)
        .map(|(v, _)| v)
        .unwrap_or_default()
}

/// `archive_tail` + 「없음」과 「있는데 못 읽음」을 가르고, 읽은 끝부분이 **파일 전체였는지**도 돌려준다
/// — 안전장치(자율 결제 중복 검사)는 못 읽었거나 앞부분을 안 본 것을 「없었다」로 치면 안 된다.
/// 없으면 Ok((빈 목록, true)), 있는데 못 읽으면 Err. **깨진 줄이 하나라도 있어도 Err** —
/// 방금 나간 결제의 줄이 깨져 있으면 건너뛴 목록은 「그 결제 없음」이 된다. 단 256KB 로 자른 자리의 첫 줄은
/// 원래 반쪽이라 봐준다(파일 전체를 읽었으면 첫 줄도 온전해야 한다).
pub(super) fn archive_tail_checked(path: &std::path::Path) -> Result<(Vec<HistoryEntry>, bool), ()> {
    read_archive_tail(path, &mut |_| true)
}

/// `fail(깨진 줄)` 이 참이면 Err, 거짓이면 그 줄을 건너뛴다. 256KB 로 자른 자리의 반쪽 첫 줄은 묻지 않고 건너뛴다.
pub(super) fn read_archive_tail(
    path: &std::path::Path,
    fail: &mut dyn FnMut(&str) -> bool,
) -> Result<(Vec<HistoryEntry>, bool), ()> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((Vec::new(), true)),
        Err(_) => return Err(()),
    };
    let len = f.metadata().map_err(|_| ())?.len();
    let start = len.saturating_sub(256 * 1024);
    f.seek(SeekFrom::Start(start)).map_err(|_| ())?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).map_err(|_| ())?;
    let text = String::from_utf8_lossy(&bytes);
    let mut list = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str(line) {
            Ok(e) => list.push(e),
            Err(_) if i == 0 && start > 0 => {}
            Err(_) if fail(line) => return Err(()),
            Err(_) => {}
        }
    }
    Ok((list, start == 0))
}

/// 밀려난 기록을 보관 파일 끝에 덧붙인다. 한 번의 쓰기로(줄 사이에서 끊기지 않게).
/// 앞선 쓰기가 줄 중간에 죽어 파일이 개행으로 안 끝나면 개행부터 — 새 줄이 반쪽 줄에 붙어 같이 버려지지 않게.
pub(super) fn append_archive(path: &std::path::Path, evicted: &[HistoryEntry]) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let mut body = archive_lines(evicted, &archive_tail(path));
    if body.is_empty() {
        return Ok(());
    }
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .read(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    if len > 0 {
        let mut last = [0u8; 1];
        f.seek(SeekFrom::Start(len - 1))
            .map_err(|e| e.to_string())?;
        f.read_exact(&mut last).map_err(|e| e.to_string())?;
        if last[0] != b'\n' {
            body.insert(0, '\n');
        }
    }
    f.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())
}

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

/// `write_json` 의 디스크까지 내리는 판 — 정산 묶음을 지우기 전에 쓴다. 디렉터리를 못 내린 것도 실패로 친다(묶음을 남긴다).
pub(super) fn write_durable_json(path: &std::path::PathBuf, list: &[HistoryEntry]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    crate::store::write_atomic_durable(path, json.as_bytes()).map_err(|e| match e {
        crate::store::DurableError::NotWritten(m) | crate::store::DurableError::NotDurable(m) => m,
    })
}

/// 지정한 `(chain_id, account_index)` 의 본 내역 파일과 보관 파일 전체를 잘림·무시 없이 읽는다(정산서·ERP 내보내기 전용).
/// 파일·줄 손상이나 읽기 오류가 있으면 합계를 확정할 수 없으므로 `Err` 를 돌려준다.
pub(crate) fn read_all_sent_history_checked(
    chain_id: u64,
    account_index: u32,
    owner: &str,
) -> Result<Vec<HistoryEntry>, String> {
    let _g = history_guard();
    let hot = history_path_for_chain(chain_id, account_index)?;
    let mut list: Vec<HistoryEntry> = match fs::read_to_string(&hot) {
        Ok(s) => serde_json::from_str(&s)
            .map_err(|e| format!("거래 내역 파일(history)이 손상되어 내보낼 수 없습니다: {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("거래 내역 파일(history)을 읽지 못했습니다: {e}")),
    };

    let arch_path = crate::policy::history_archive_path(&hot);
    let arch_raw = match fs::read(&arch_path) {
        Ok(raw) => Some(raw),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("거래 보관 파일(archive)을 읽지 못했습니다: {e}")),
    };
    if let Some(raw) = arch_raw {
        let text = std::str::from_utf8(&raw)
            .map_err(|e| format!("거래 보관 파일(archive) 인코딩이 손상되어 내보낼 수 없습니다: {e}"))?;
        let mut archived = Vec::new();
        for (idx, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let entry: HistoryEntry = serde_json::from_str(line).map_err(|e| {
                format!("거래 보관 파일(archive) {}번째 줄이 손상되어 내보낼 수 없습니다: {e}", idx + 1)
            })?;
            archived.push(entry);
        }
        // 본 파일은 최신순, 보관 파일은 오래된 순 — 뒤집어 최신순으로 이어 붙이되 중복 id 및 구형(id 없는) 서명·행 중복을 제외한다.
        let mut seen_ids: std::collections::HashSet<String> = list
            .iter()
            .filter(|e| !e.id.is_empty())
            .map(|e| e.id.clone())
            .collect();
        let legacy_sig = |e: &HistoryEntry| -> (String, u64, String, String, String, String) {
            (e.detail.clone(), e.ts, e.to.clone(), e.amount.clone(), e.status.clone(), e.settle_tx.clone())
        };
        let mut seen_legacy: std::collections::HashSet<(String, u64, String, String, String, String)> = list
            .iter()
            .filter(|e| e.id.is_empty())
            .map(legacy_sig)
            .collect();
        for entry in archived.into_iter().rev() {
            if !entry.id.is_empty() {
                if !seen_ids.insert(entry.id.clone()) {
                    continue;
                }
            } else if !seen_legacy.insert(legacy_sig(&entry)) {
                continue;
            }
            list.push(entry);
        }
    }

    list.retain(|e| crate::policy::history_owned_by(e, owner));
    Ok(redact_details(list))
}
