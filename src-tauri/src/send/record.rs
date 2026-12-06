// 보낸 기록 파일 — 읽기 · 맨 앞에 넣기 · 결말 고치기.

use super::*;

// ── 기록 ─────────────────────────────────────────────────────────────────────────────────

static FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(super) fn path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(account_file_name(&chain_file("sol_sends"), active_account_index())))
}

pub(super) fn read_at(p: &PathBuf) -> Result<Vec<SolSend>, String> {
    match fs::read_to_string(p) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// 맨 앞에 넣는다. 파일이 깨졌으면 덮지 않고 실패 — 그러면 서명도 내보내지 않는다(기록 없는 송금을 만들지 않는다).
/// 보내기 **전** 기록이라 디스크까지 내린다 — 내고 나서 전원이 나가면 체인엔 송금이 남는데 기록만 사라진다.
/// 디렉터리를 못 내렸으면(NotDurable) 보내지 않는다 — 그 기록은 이미 제자리라 `Err(true)` 로 알리고, 호출자가 「failed」 로 닫는다.
pub(super) fn prepend(row: SolSend) -> Result<(), bool> {
    let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = path().map_err(|_| false)?;
    let mut list = read_at(&p).map_err(|_| false)?;
    list.insert(0, row);
    list.truncate(KEEP);
    let json = serde_json::to_string_pretty(&list).map_err(|_| false)?;
    crate::store::write_atomic_durable(&p, json.as_bytes()).map_err(|e| matches!(e, crate::store::DurableError::NotDurable(_)))
}

pub(super) fn update(signature: &str, status: &str, detail: &str) {
    let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(p) = path() else { return };
    let Ok(mut list) = read_at(&p) else { return };
    if let Some(r) = list.iter_mut().find(|r| r.signature == signature) {
        r.status = status.into();
        r.detail = detail.into();
        let _ = write_json(p, &list);
    }
}
