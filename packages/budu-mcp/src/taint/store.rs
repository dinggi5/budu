// 출처 추적 기록 디스크 저장 — MCP 프로세스가 재연결·재시작돼도 최근 15분 출처 기록을 유지한다.
//
// 에이전트 공개키별 파일(`~/.budu/taint/<hash>.json`, 0600 원자적 쓰기)에 최근 16건만 보관하며,
// 응답 본문은 저장하지 않고 origin·솔라나 주소·시각·플래그만 남긴다.

use std::path::{Path, PathBuf};

use sha2::Digest as _;

use super::{ResponseTaint, MAX_ENTRIES, TAINT_TTL_SECS};

/// 현재 에이전트 키(또는 키 없는 연결)에 해당하는 출처 추적 파일 경로.
pub(super) fn store_path() -> Option<PathBuf> {
    let dir = crate::wallet::budu_dir().ok()?.join("taint");
    let tag = match crate::agent::current() {
        Some((_, sk)) => {
            let digest = sha2::Sha256::digest(sk.verifying_key().to_bytes());
            crate::agent_shared::hex(&digest[..8])
        }
        None => "keyless".to_string(),
    };
    Some(dir.join(format!("{tag}.json")))
}

/// 만료·시계 역행 항목을 걸러내고 최근 `MAX_ENTRIES` 건만 읽는다.
pub(super) fn load_in(path: &Path, now: u64) -> Vec<ResponseTaint> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(mut list) = serde_json::from_slice::<Vec<ResponseTaint>>(&bytes) else {
        return Vec::new();
    };
    list.retain(|e| e.at_secs <= now.saturating_add(60) && now.saturating_sub(e.at_secs) <= TAINT_TTL_SECS);
    if list.len() > MAX_ENTRIES {
        let drop = list.len() - MAX_ENTRIES;
        list.drain(..drop);
    }
    list
}

/// 최근 출처 기록을 0600 원자적 파일로 저장한다. 실패해도 결제 흐름을 깨지 않는다.
pub(super) fn save_in(path: &Path, entries: &[ResponseTaint]) {
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    if let Ok(bytes) = serde_json::to_vec(entries) {
        let _ = crate::payment::write_atomic_pub(path, &bytes);
    }
}
