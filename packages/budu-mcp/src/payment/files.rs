// ~/.budu 의 요청·결과·하트비트 경로와 안전한 파일 쓰기(원자적 · 나만 읽기), 정산 기록.

use super::*;

pub(super) fn request_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("payment_request.json"))
}

pub(super) fn heartbeat_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("app_alive.json"))
}

pub(super) fn mcp_alive_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("mcp_alive.json"))
}

/// 정산 기록은 **결제한 체인**의 파일에 — 응답을 기다리는 사이 사용자가 체인을 바꿔도 지금 체인으로 가지 않게.
fn settlements_path(chain_id: u64) -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(crate::policy::chain_file_name(chain_id, "x402_settlements")))
}

/// x402 정산 결과 1건 — GUI가 읽어 내역의 "signed"(nonce 매칭)을 "settled"+tx 로 갱신한다.
#[derive(Serialize, Deserialize)]
struct Settlement {
    nonce: String,
    tx: String,
    success: bool,
    /// 돈은 나갔거나 나갔을 수 있는데 응답 내용을 끝까지 못 받았다. `tx` 가 비고 `success` 가 거짓이면서 이 값이
    /// 참이면 **표시만** 하는 기록이다 — GUI 는 상태를 바꾸지 않고 「내용 못 받음」 만 붙인다(결말은 체인 확인이 정한다).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    undelivered: bool,
    /// 정산된 응답의 내용을 끝까지 받아 저장까지 했다 — 앱의 작업 예산이 «같은 결제 10분» 예외를 이 긍정 신호로만 연다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    delivered: bool,
    /// 조달 영수증(에이전트 키 서명) — 내용을 끝까지 받았을 때만. GUI 가 내역 줄에 옮긴다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    receipt: Option<crate::agent_shared::SignedNote>,
    /// 결제 시점 계정 인덱스 힌트 — GUI 가 해당 계정 내역부터 우선 탐색한다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account: Option<u32>,
}

/// 원자 쓰기의 임시 파일 경로 — 프로세스 id + 순번 + OS 무작위 시드 해시로 예측·충돌을 막는다.
pub(super) fn unique_tmp(path: &Path) -> PathBuf {
    use std::hash::BuildHasher as _;
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let r = std::collections::hash_map::RandomState::new().hash_one((std::process::id(), n, now_secs()));
    let name = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.{}.{n}.{r:016x}.tmp", std::process::id()))
}

pub(super) fn write_atomic(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
    write_atomic_inner(path, bytes, false)
}

fn write_atomic_durable(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
    write_atomic_inner(path, bytes, true)
}

fn write_atomic_inner(path: &PathBuf, bytes: &[u8], durable: bool) -> Result<(), String> {
    let dir = path.parent();
    if let Some(dir) = dir {
        fs::create_dir_all(dir)
            .map_err(|e| tf!("디렉터리 생성 실패: {e}", "Couldn't create the folder: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = unique_tmp(path);
    let done = write_file_private(&tmp, bytes, durable).and_then(|()| {
        let moved = if durable {
            budu_shared::replace_file_durable(&tmp, path)
        } else {
            fs::rename(&tmp, path)
        };
        moved.map_err(|e| tf!("파일 교체 실패: {e}", "Couldn't replace the file: {e}"))
    });
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
        return done;
    }
    if durable {
        if let Some(dir) = dir {
            budu_shared::sync_dir(dir)
                .map_err(|e| tf!("디렉터리 동기화 실패: {e}", "Couldn't sync the folder: {e}"))?;
        }
    }
    Ok(())
}

/// 새 임시 파일을 `create_new(O_EXCL)` + 0600 으로 생성해 내용을 쓰고(필요 시 fsync) 닫는다.
#[cfg(unix)]
fn write_file_private(path: &PathBuf, bytes: &[u8], durable: bool) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| tf!("파일 저장 실패: {e}", "Couldn't save the file: {e}"))?;
    f.write_all(bytes)
        .map_err(|e| tf!("파일 저장 실패: {e}", "Couldn't save the file: {e}"))?;
    if durable {
        f.sync_all()
            .map_err(|e| tf!("파일 동기화 실패: {e}", "Couldn't sync the file: {e}"))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn write_file_private(path: &PathBuf, bytes: &[u8], durable: bool) -> Result<(), String> {
    use std::io::Write;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| tf!("파일 저장 실패: {e}", "Couldn't save the file: {e}"))?;
    f.write_all(bytes)
        .map_err(|e| tf!("파일 저장 실패: {e}", "Couldn't save the file: {e}"))?;
    if durable {
        f.sync_all()
            .map_err(|e| tf!("파일 동기화 실패: {e}", "Couldn't sync the file: {e}"))?;
    }
    Ok(())
}

/// 정산 결과를 ~/.budu/x402_settlements.json 에 디스크 동기화까지 끝내 추가한다.
/// nonce = 서명 인가의 nonce(GUI 내역 detail 과 매칭). 비밀 아님(공개 결제 증빙).
#[allow(clippy::too_many_arguments)]
pub fn record_settlement(
    chain_id: u64,
    nonce: &str,
    tx: &str,
    success: bool,
    undelivered: bool,
    delivered: bool,
    receipt: Option<crate::agent_shared::SignedNote>,
    account: Option<u32>,
) -> Result<(), String> {
    let path = settlements_path(chain_id)?;
    let lock_path = path.with_extension("lock");
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| {
            tf!(
                "정산 기록 잠금 실패: {e}",
                "Couldn't lock the settlement record: {e}"
            )
        })?;
    lock.lock().map_err(|e| {
        tf!(
            "정산 기록 잠금 실패: {e}",
            "Couldn't lock the settlement record: {e}"
        )
    })?;
    // 배열 안 일부 원소가 깨졌더라도 나머지 정상 정산은 살리고, 깨진 묶음은 옆으로 보존한다.
    let mut list: Vec<Settlement> = match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Vec<serde_json::Value>>(&text) {
            Ok(raw_items) => {
                let mut good = Vec::with_capacity(raw_items.len());
                let mut had_bad = false;
                for item in raw_items {
                    match serde_json::from_value::<Settlement>(item) {
                        Ok(s) => good.push(s),
                        Err(_) => had_bad = true,
                    }
                }
                if had_bad {
                    let _ = set_aside(&path);
                }
                good
            }
            Err(_) => {
                set_aside(&path)?;
                Vec::new()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(_) => {
            set_aside(&path)?;
            Vec::new()
        }
    };
    list.push(Settlement {
        nonce: nonce.to_string(),
        tx: tx.to_string(),
        success,
        undelivered,
        delivered,
        receipt,
        account,
    });
    let json = serde_json::to_string(&list).map_err(|e| {
        tf!(
            "정산 기록 직렬화 실패: {e}",
            "Couldn't serialize the settlement record: {e}"
        )
    })?;
    write_atomic_durable(&path, json.as_bytes())
}

/// 못 읽는 정산 파일을 `<이름>.broken.<초>.<pid>` 로 치운다 — GUI 는 이 이름을 안 가져간다.
fn set_aside(path: &Path) -> Result<(), String> {
    let name = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let aside = path.with_file_name(format!("{name}.broken.{}.{}", now_secs(), std::process::id()));
    fs::rename(path, aside).map_err(|e| {
        tf!(
            "정산 기록을 읽지 못했고 옆으로 치우지도 못했어요: {e}",
            "Couldn't read the settlement record or set it aside: {e}"
        )
    })
}

/// `write_atomic` 을 다른 모듈(에이전트 하트비트)이 쓰게.
pub fn write_atomic_pub(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_atomic(&path.to_path_buf(), bytes)
}
