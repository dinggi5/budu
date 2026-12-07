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

/// 이 체인에서 사람이 보낸 적 있는 받는 주소(모든 계정) — 유사 주소 경고의 «아는 주소» 모음(`lookalike.rs`).
/// 안 나간 것(실패·만료)은 뺀다. 못 읽는 파일은 건너뛴다 — 경고는 읽힌 것만으로 낸다.
pub(crate) fn sent_tos() -> Vec<String> {
    let indexes: Vec<u32> = match crate::wallet::read_encrypted() {
        Ok(w) => w.accounts().into_iter().map(|a| a.index).collect(),
        Err(_) => vec![active_account_index()],
    };
    let mut out: Vec<String> = Vec::new();
    for i in indexes {
        let Ok(dir) = budu_dir() else { continue };
        let rows = read_at(&dir.join(account_file_name(&chain_file("sol_sends"), i))).unwrap_or_default();
        for r in rows.into_iter().filter(|r| !matches!(r.status.as_str(), "failed" | "expired")) {
            let to = r.to.trim().to_string();
            if !to.is_empty() && !out.contains(&to) {
                out.push(to);
            }
        }
    }
    out
}

pub(super) fn needs_reconcile(r: &SolSend) -> bool {
    r.status == "sending" || r.status == "unknown" || (r.status == "confirmed" && !r.finalized)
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
