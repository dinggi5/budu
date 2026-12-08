// 보낸 기록 파일 — 읽기 · 맨 앞에 넣기 · 결말 고치기.

use super::*;

// ── 기록 ─────────────────────────────────────────────────────────────────────────────────

static FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(super) fn path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(account_file_name(&chain_file("sol_sends"), active_account_index())))
}

/// 특정 체인·계정의 직접 송금 기록에서 실제 보낸(또는 보냈을 수 있는) 받는 주소 목록을 읽는다.
/// 파일이 없으면 빈 목록, 있는데 못 읽으면 `Err(())`(안전장치용 fail-closed 구분).
pub(crate) fn sent_addresses_for(chain_id: u64, account_index: u32) -> Result<Vec<String>, ()> {
    let base = crate::policy::chain_file_name(chain_id, "sol_sends");
    let p = budu_dir()
        .map_err(|_| ())?
        .join(account_file_name(&base, account_index));
    let list = read_at(&p).map_err(|_| ())?;
    Ok(list
        .into_iter()
        .filter(|r| matches!(r.status.as_str(), "confirmed" | "sending" | "unknown"))
        .map(|r| r.to)
        .collect())
}

pub(super) fn read_at(p: &PathBuf) -> Result<Vec<SolSend>, String> {
    match fs::read_to_string(p) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) fn needs_reconcile(r: &SolSend) -> bool {
    r.status == "sending" || r.status == "unknown" || (r.status == "confirmed" && !r.finalized)
}

/// 모든 체인·계정의 직접 송금 장부(`sol_sends*.json`)를 훑어 미확정 기록이 있는지 확인한다(앱 종료 경고용).
/// 장부를 읽거나 파싱하지 못하면 `Err` 를 반환해 fail-closed 경고를 띄우게 한다.
#[tauri::command]
pub(crate) fn has_unresolved_sends() -> Result<bool, String> {
    let dir = budu_dir()?;
    let entries = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };
    for ent in entries {
        let ent = ent.map_err(|e| e.to_string())?;
        let name = ent.file_name();
        let Some(name) = name.to_str() else { continue };
        if !(name == "sol_sends.json" || (name.starts_with("sol_sends-") && name.ends_with(".json"))) {
            continue;
        }
        let rows = read_at(&ent.path())?;
        if rows.iter().any(needs_reconcile) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 맨 앞에 넣는다. 파일이 깨졌으면 덮지 않고 실패 — 그러면 서명도 내보내지 않는다(기록 없는 송금을 만들지 않는다).
/// 보내기 **전** 기록이라 디스크까지 내린다 — 내고 나서 전원이 나가면 체인엔 송금이 남는데 기록만 사라진다.
/// 디렉터리를 못 내렸으면(NotDurable) 보내지 않는다 — 그 기록은 이미 제자리라 `Err(true)` 로 알리고, 호출자가 「failed」 로 닫는다.
/// 미확정(`sending`·`unknown`·미finalized `confirmed`) 기록은 `KEEP` 을 넘겨도 버리지 않는다.
pub(super) fn prepend(row: SolSend) -> Result<(), bool> {
    let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = path().map_err(|_| false)?;
    let mut list = read_at(&p).map_err(|_| false)?;
    if list.iter().any(|r| r.signature == row.signature) {
        return Err(false); // 동일 서명 중복 기록 차단
    }
    list.insert(0, row);
    if list.len() > KEEP {
        let mut kept = Vec::with_capacity(list.len());
        let mut resolved = 0usize;
        for item in list {
            if needs_reconcile(&item) {
                kept.push(item);
            } else if resolved < KEEP {
                resolved += 1;
                kept.push(item);
            }
        }
        list = kept;
    }
    let json = serde_json::to_string_pretty(&list).map_err(|_| false)?;
    crate::store::write_atomic_durable(&p, json.as_bytes()).map_err(|e| matches!(e, crate::store::DurableError::NotDurable(_)))
}

fn is_terminal(r: &SolSend) -> bool {
    r.finalized || matches!(r.status.as_str(), "failed" | "expired")
}

/// 송금 상태를 단조 전이 규칙으로 갱신한다 — 이미 종결된 기록을 늦은 폴링이 덮지 않고, 저장 성공 여부를 돌려준다.
pub(super) fn update(signature: &str, status: &str, detail: &str, finalized: bool) -> Result<bool, String> {
    let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = path()?;
    let mut list = read_at(&p)?;
    let Some(r) = list.iter_mut().find(|r| r.signature == signature) else {
        return Ok(false);
    };
    if is_terminal(r) {
        return Ok(false);
    }
    if r.status == status && r.detail == detail && r.finalized == finalized {
        return Ok(false);
    }
    r.status = status.into();
    r.detail = detail.into();
    r.finalized = finalized;
    let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    match crate::store::write_atomic_durable(&p, json.as_bytes()) {
        Ok(()) => Ok(true),
        Err(crate::store::DurableError::NotDurable(_)) => Ok(true),
        Err(crate::store::DurableError::NotWritten(e)) => Err(e),
    }
}
