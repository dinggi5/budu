// 출처 추적 기록 디스크 저장 — MCP 프로세스가 재연결·재시작돼도 최근 15분 출처 기록을 유지한다.
//
// 에이전트 공개키별 파일(`~/.budu/taint/<hash>.json`, 0600 원자적 쓰기)에 최근 16건만 보관하며,
// 응답 본문은 저장하지 않고 origin·솔라나 주소·시각·플래그만 남긴다.
// 다중 MCP 프로세스가 같은 파일을 동시에 읽고·병합·쓰지 않도록 `<hash>.lock` 파일 잠금으로 직렬화한다.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use reqwest::Url;
use sha2::Digest as _;

use super::{ResponseTaint, TaintTracker, MAX_ENTRIES, TAINT_TTL_SECS};

/// 디스크 저장소 잠금·읽기·파싱·쓰기 실패 시 기록하는 닫힌 쪽(`partial:store`) 가상 출처.
/// 유효 HTTP(S) origin(`http://...`, `https://...`)과 겹치지 않는다.
pub(super) const STORE_DEGRADED_ORIGIN: &str = "store";

pub(super) fn store_degraded_entry(now: u64) -> ResponseTaint {
    ResponseTaint {
        source_origin: STORE_DEGRADED_ORIGIN.to_string(),
        at_secs: now,
        cross_origins: Vec::new(),
        addresses: Vec::new(),
        from_redirect: false,
        partial: true,
    }
}

/// 만료·시계 역행 항목을 걸러내고, 최신 `STORE_DEGRADED_ORIGIN` 항목을 유지한 채 `MAX_ENTRIES` 이하로 정리한다.
pub(super) fn compact_entries(entries: &mut Vec<ResponseTaint>, now: u64) {
    entries.retain(|e| {
        e.at_secs <= now.saturating_add(60) && now.saturating_sub(e.at_secs) <= TAINT_TTL_SECS
    });
    let mut newest_degraded: Option<ResponseTaint> = None;
    let mut normal = Vec::with_capacity(entries.len());
    for item in entries.drain(..) {
        if item.source_origin == STORE_DEGRADED_ORIGIN && item.partial {
            if newest_degraded
                .as_ref()
                .is_none_or(|prev| item.at_secs >= prev.at_secs)
            {
                newest_degraded = Some(item);
            }
        } else {
            normal.push(item);
        }
    }
    normal.sort_by_key(|e| e.at_secs);
    let cap = if newest_degraded.is_some() {
        MAX_ENTRIES.saturating_sub(1)
    } else {
        MAX_ENTRIES
    };
    if normal.len() > cap {
        let drop = normal.len() - cap;
        normal.drain(..drop);
    }
    if let Some(d) = newest_degraded {
        normal.push(d);
        normal.sort_by_key(|e| e.at_secs);
    }
    *entries = normal;
}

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

/// 잠금 파일 안에 기록하는 저장소 초기화·장애 상태(반드시 OS 파일 잠금을 쥔 상태에서만 읽고 쓴다).
#[derive(Debug, PartialEq, Eq)]
enum LockState {
    /// 아직 한 번도 초기화되지 않은 새 저장소.
    Fresh,
    /// 정상 초기화된 저장소(`.json` 이 사라지면 손실로 본다).
    Initialized,
    /// 직전 저장이 실패한 상태(실패 시각).
    Degraded(u64),
}

/// `<tag>.lock` 배타적 파일 잠금을 획득한다. 프로세스 종료 시 OS 가 자동 해제한다.
pub(super) fn lock_in(path: &Path) -> Result<File, ()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| ())?;
    }
    let lock_path = path.with_extension("lock");
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let file = opts.open(&lock_path).map_err(|_| ())?;
    file.lock().map_err(|_| ())?;
    Ok(file)
}

/// 잠금을 쥔 상태에서 잠금 파일의 상태(`""` / `"ok"` / `"err:<ts>"`)를 읽는다.
fn read_lock_state(file: &mut File, now: u64) -> LockState {
    if file.seek(SeekFrom::Start(0)).is_err() {
        return LockState::Degraded(now);
    }
    let mut buf = Vec::new();
    if std::io::Read::by_ref(file).take(64).read_to_end(&mut buf).is_err() {
        return LockState::Degraded(now);
    }
    let text = String::from_utf8_lossy(&buf);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return LockState::Fresh;
    }
    if trimmed == "ok" {
        return LockState::Initialized;
    }
    if let Some(rest) = trimmed.strip_prefix("err:") {
        return match rest.parse::<u64>() {
            Ok(ts) if ts <= now.saturating_add(60) && now.saturating_sub(ts) <= TAINT_TTL_SECS => {
                LockState::Degraded(ts)
            }
            Ok(_) => LockState::Initialized,
            Err(_) => LockState::Degraded(now),
        };
    }
    LockState::Degraded(now)
}

fn write_lock_state(file: &mut File, text: &str) -> bool {
    file.seek(SeekFrom::Start(0)).is_ok()
        && file.set_len(0).is_ok()
        && file.write_all(text.as_bytes()).is_ok()
        && file.flush().is_ok()
}

/// 원자적 저장이나 잠금이 실패했을 때 낡은 정상 JSON 을 형제 프로세스가 믿지 못하도록 비우거나 제거한다.
/// 반환: 0바이트 잘라내기로 공유 손상 표식을 남겼거나(또는 이미 없는 파일을 확인했는지).
fn poison_stale_file(path: &Path) -> bool {
    if OpenOptions::new().write(true).truncate(true).open(path).is_ok() {
        return true;
    }
    std::fs::remove_file(path).is_ok()
}

/// 저장소 JSON 을 읽는다. 반환 = `(항목, 파일이 처음이라 없었는가)`.
/// 이미 초기화된 저장소(`expect_exists == true`)에서 파일이 사라졌거나 읽기·파싱에 실패하면 `Err(())`.
pub(super) fn load_in(
    path: &Path,
    now: u64,
    expect_exists: bool,
) -> Result<(Vec<ResponseTaint>, bool), ()> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return if expect_exists {
                Err(())
            } else {
                Ok((Vec::new(), true))
            };
        }
        Err(_) => return Err(()),
    };
    let mut list = serde_json::from_slice::<Vec<ResponseTaint>>(&bytes).map_err(|_| ())?;
    compact_entries(&mut list, now);
    Ok((list, false))
}

/// 최근 출처 기록을 0600 원자적 파일로 저장한다. 실패하면 `false` 를 돌려 닫힌 쪽으로 전환하게 한다.
pub(super) fn save_in(path: &Path, entries: &[ResponseTaint]) -> bool {
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    let Ok(bytes) = serde_json::to_vec(entries) else {
        return false;
    };
    crate::payment::write_atomic_pub(path, &bytes).is_ok()
}

/// 파일 잠금 안에서 디스크 기록과 병합·추가·저장한다.
/// 잠금 획득 **뒤** `now_fn` 으로 시각을 읽어 새 항목에 찍고 정리한다(지연 쓰기로 인한 오삭제 방지).
/// 반환 = 디스크 저장 또는 형제 프로세스까지 공유되는 장애 표식 기록에 성공했는가.
pub(super) fn push_and_persist_in(
    tracker: &Mutex<TaintTracker>,
    path: Option<&Path>,
    entries_to_add: Vec<ResponseTaint>,
    now_fn: impl FnOnce() -> u64,
) -> bool {
    if entries_to_add.is_empty() {
        return true;
    }
    let Some(path) = path else {
        let now = now_fn();
        let mut g = tracker.lock().unwrap_or_else(|e| e.into_inner());
        g.push(store_degraded_entry(now), now);
        for mut e in entries_to_add {
            e.at_secs = now;
            g.push(e, now);
        }
        return false;
    };
    let mut file_lock = match lock_in(path) {
        Ok(f) => f,
        Err(()) => {
            let now = now_fn();
            let _ = poison_stale_file(path);
            let mut g = tracker.lock().unwrap_or_else(|e| e.into_inner());
            g.push(store_degraded_entry(now), now);
            for mut e in entries_to_add {
                e.at_secs = now;
                g.push(e, now);
            }
            return false;
        }
    };
    let now = now_fn();
    let lock_state = read_lock_state(&mut file_lock, now);
    let expect_exists = lock_state != LockState::Fresh;
    let lock_degraded = match lock_state {
        LockState::Degraded(ts) => Some(ts),
        _ => None,
    };
    let mut load_err = false;
    let disk = match load_in(path, now, expect_exists) {
        Ok((list, _)) => list,
        Err(()) => {
            load_err = true;
            Vec::new()
        }
    };
    let degraded = load_err || lock_degraded.is_some();
    let degraded_ts = if load_err {
        now
    } else {
        lock_degraded.unwrap_or(now)
    };
    let snapshot = {
        let mut g = tracker.lock().unwrap_or_else(|e| e.into_inner());
        g.merge_persisted(disk, now);
        if degraded {
            g.push(store_degraded_entry(degraded_ts), now);
        }
        for mut e in entries_to_add {
            e.at_secs = now;
            g.push(e, now);
        }
        g.snapshot()
    };
    let published = if save_in(path, &snapshot) {
        write_lock_state(&mut file_lock, "ok")
    } else {
        let poisoned = poison_stale_file(path);
        let marked = write_lock_state(&mut file_lock, &format!("err:{now}"));
        let mut g = tracker.lock().unwrap_or_else(|e| e.into_inner());
        g.push(store_degraded_entry(now), now);
        poisoned || marked
    };
    drop(file_lock);
    published
}

/// 파일 잠금 안에서 디스크 기록을 합쳐 연쇄 결제 여부를 검사한다.
/// 초기 실행 시 빈 저장소를 생성하고, 파일 손상·소실 시 `partial:store` 항목으로 자가 복구한다.
#[allow(clippy::too_many_arguments)]
pub(super) fn check_payment_in(
    tracker: &Mutex<TaintTracker>,
    path: Option<&Path>,
    requested_url: &Url,
    final_url: &Url,
    hops: &[Url],
    pay_to: &str,
    now_fn: impl FnOnce() -> u64,
) -> Option<String> {
    let Some(path) = path else {
        let now = now_fn();
        let mut g = tracker.lock().unwrap_or_else(|e| e.into_inner());
        g.push(store_degraded_entry(now), now);
        return g
            .check(requested_url, final_url, hops, pay_to, now)
            .map(|s| crate::policy::clip_tainted_from(&s))
            .filter(|s| !s.is_empty());
    };
    let mut file_lock = match lock_in(path) {
        Ok(f) => f,
        Err(()) => {
            let now = now_fn();
            let mut g = tracker.lock().unwrap_or_else(|e| e.into_inner());
            g.push(store_degraded_entry(now), now);
            return g
                .check(requested_url, final_url, hops, pay_to, now)
                .map(|s| crate::policy::clip_tainted_from(&s))
                .filter(|s| !s.is_empty());
        }
    };
    let now = now_fn();
    let lock_state = read_lock_state(&mut file_lock, now);
    let expect_exists = lock_state != LockState::Fresh;
    let lock_degraded = match lock_state {
        LockState::Degraded(ts) => Some(ts),
        _ => None,
    };
    let mut load_err = false;
    let mut need_init = false;
    let disk = match load_in(path, now, expect_exists) {
        Ok((list, missing)) => {
            need_init = missing || lock_state == LockState::Fresh;
            list
        }
        Err(()) => {
            load_err = true;
            Vec::new()
        }
    };
    let degraded = load_err || lock_degraded.is_some();
    let degraded_ts = if load_err {
        now
    } else {
        lock_degraded.unwrap_or(now)
    };
    let (mut result, write_snapshot) = {
        let mut g = tracker.lock().unwrap_or_else(|e| e.into_inner());
        g.merge_persisted(disk, now);
        if degraded {
            g.push(store_degraded_entry(degraded_ts), now);
        }
        let res = g
            .check(requested_url, final_url, hops, pay_to, now)
            .map(|s| crate::policy::clip_tainted_from(&s))
            .filter(|s| !s.is_empty());
        let snap = (degraded || need_init).then(|| g.snapshot());
        (res, snap)
    };
    if let Some(snap) = write_snapshot {
        if save_in(path, &snap) && write_lock_state(&mut file_lock, "ok") {
            // 정상 저장 및 초기화 완료.
        } else {
            let _ = poison_stale_file(path);
            let _ = write_lock_state(&mut file_lock, &format!("err:{now}"));
            let mut g = tracker.lock().unwrap_or_else(|e| e.into_inner());
            g.push(store_degraded_entry(now), now);
            if result.is_none() {
                result = Some(format!("partial:{STORE_DEGRADED_ORIGIN}"));
            }
        }
    }
    drop(file_lock);
    result
}
