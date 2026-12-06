// 긴급 잠금 — 켜지면 모든 송금·서명이 차단된다 (AI 폭주·키 노출 대비 비상 스위치).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use std::sync::atomic::{AtomicU64, Ordering};

use crate::session::SessionKey;
use crate::store::budu_dir;

/// 긴급 잠금 전환과 결제 서명·송금 최종 단계를 한 줄로 세운다 —
/// 잠금이 켜지는 순간 이미 진행 중이던 서명이 잠금 확인을 지나쳐 밖으로 새지 않게.
static LOCK_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// 긴급 잠금이 켜질 때마다 올라가는 세대 번호 — 진행 중이던 송금·서명이 잠금 전환을 넘어 방출되는 것을 막는다.
static LOCK_GEN: AtomicU64 = AtomicU64::new(0);

pub(crate) fn lock_gate() -> std::sync::MutexGuard<'static, ()> {
    LOCK_GATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn lock_generation() -> u64 {
    LOCK_GEN.load(Ordering::SeqCst)
}

#[derive(Serialize, Deserialize, Default)]
struct LockState {
    locked: bool,
}

fn lock_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("lock.json"))
}

fn repair_marker_path(path: &std::path::Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| "lock.json".into());
    path.with_file_name(format!(".{name}.repairing"))
}

/// 긴급 잠금 상태를 읽는다. 파일이 없으면 "해제"(한 번도 안 켰다).
/// 🔴 **있는데 못 읽거나 깨졌거나 심링크·디렉터리·복구 표식이 있으면 "잠금"** —
/// 비상 스위치가 파일 손상·복구 중 크래시로 조용히 풀리지 않게 닫힌 쪽으로 판정한다.
pub(crate) fn read_lock() -> bool {
    lock_path().map(|p| lock_at(&p)).unwrap_or(true)
}

fn lock_at(path: &std::path::Path) -> bool {
    if fs::symlink_metadata(repair_marker_path(path)).is_ok() {
        return true;
    }
    match fs::symlink_metadata(path) {
        Ok(m) => {
            if !m.file_type().is_file() {
                return true; // 심링크(깨진 링크 포함)·디렉터리 등은 잠금으로 본다.
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return false,
        Err(_) => return true,
    }
    match fs::read_to_string(path) {
        Ok(s) => serde_json::from_str::<LockState>(&s)
            .map(|l| l.locked)
            .unwrap_or(true),
        Err(_) => true,
    }
}

/// 긴급 잠금 상태를 알려준다 (비번 불필요).
#[tauri::command]
pub(crate) fn is_locked() -> bool {
    read_lock()
}

/// 긴급 잠금을 켜고 끈다. 켜져 있으면 모든 결제 서명(`x402::do_sign_x402`)이 즉시 거부한다.
/// 켤 때는 자율 결제용 세션 키도 즉시 메모리에서 소멸시킨다(비상 스위치 = 자율 결제도 멈춤).
/// 저장에 성공하면 메뉴바 아이콘도 잠금/해제 모양으로 바꾼다.
#[tauri::command]
pub(crate) fn set_locked(
    app: tauri::AppHandle,
    locked: bool,
    session: tauri::State<'_, SessionKey>,
) -> Result<(), String> {
    let _gate = lock_gate();
    if locked {
        LOCK_GEN.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut g) = session.0.lock() {
            *g = None;
        }
        crate::job::clear(); // 작업 예산의 키도
    }
    write_lock_at(&lock_path()?, locked)?;
    drop(_gate);
    crate::tray::refresh_icon(&app);
    Ok(())
}

/// 잠금 상태를 디스크까지 내린다. 그 자리에 **디렉터리 등 일반 파일이 아닌 것**이 있으면
/// 먼저 복구 표식(`.lock.json.repairing` — 있으면 `lock_at` 이 잠금으로 본다)을 세운 뒤 치우고,
/// 새 잠금 파일이 디스크에 안착한 뒤에만 표식을 지워 복구 중 크래시에도 잠금이 풀리지 않게 한다.
fn write_lock_at(path: &std::path::Path, locked: bool) -> Result<(), String> {
    let marker = repair_marker_path(path);
    let mut created_marker = false;
    if let Ok(m) = fs::symlink_metadata(path) {
        if m.file_type().is_dir() {
            let _ = crate::store::write_atomic_durable(&marker, b"1");
            created_marker = true;
            let aside = path.with_extension(format!("broken.{}", crate::store::now_secs()));
            fs::rename(path, aside).map_err(|e| e.to_string())?;
        }
    }
    let json = serde_json::to_string_pretty(&LockState { locked }).map_err(|e| e.to_string())?;
    let path_buf = path.to_path_buf();
    match crate::store::write_atomic_durable(&path_buf, json.as_bytes()) {
        Ok(()) | Err(crate::store::DurableError::NotDurable(_)) => {
            if created_marker || fs::symlink_metadata(&marker).is_ok() {
                let _ = fs::remove_file(&marker);
            }
            Ok(())
        }
        Err(crate::store::DurableError::NotWritten(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 긴급 잠금 기본값은 "해제".
    #[test]
    fn lock_state_default_is_unlocked() {
        assert!(!LockState::default().locked);
    }

    // 없으면 해제, 깨졌으면 잠금(비상 스위치는 닫힌 쪽으로 실패한다).
    #[test]
    fn missing_is_unlocked_broken_is_locked() {
        let dir = std::env::temp_dir().join(format!("budu-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("lock.json");
        assert!(!lock_at(&p));
        fs::write(&p, r#"{"locked":false}"#).unwrap();
        assert!(!lock_at(&p));
        fs::write(&p, r#"{"locked":true}"#).unwrap();
        assert!(lock_at(&p));
        fs::write(&p, r#"{"lock"#).unwrap();
        assert!(lock_at(&p));
        let _ = fs::remove_dir_all(&dir);
    }

    // 🔴 그 자리에 디렉터리가 있으면 읽기는 「잠금」, 해제(쓰기)는 그걸 치우고 된다.
    #[test]
    fn directory_in_place_can_be_unlocked() {
        let dir = std::env::temp_dir().join(format!("budu-lockdir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let p = dir.join("lock.json");
        fs::create_dir_all(p.join("inside")).unwrap();
        assert!(lock_at(&p));
        write_lock_at(&p, false).unwrap();
        assert!(!lock_at(&p));
        write_lock_at(&p, true).unwrap();
        assert!(lock_at(&p));
        let _ = fs::remove_dir_all(&dir);
    }
}
