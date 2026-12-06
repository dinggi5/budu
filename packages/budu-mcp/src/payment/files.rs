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
}

/// 원자 쓰기의 임시 파일 경로 — **작성자마다 다르다**.
///
/// 임시 파일 이름이 대상마다 하나면, 같은 파일을 두 작성자가 동시에 쓸 때 그 한 임시 파일을 번갈아
/// truncate·쓰기 하다 **섞인 내용을 rename** 한다.
/// 프로세스 id + 프로세스 안 순번이면 두 프로세스(GUI·MCP) 사이에서도 겹치지 않는다. 결과는 「마지막
/// 작성자가 이긴다」 — 내용이 섞이는 일은 없다.
fn unique_tmp(path: &Path) -> PathBuf {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()))
}

/// 임시 파일에 쓴 뒤 rename 으로 원자 교체 — GUI(별도 프로세스)가 폴링으로 읽는 파일들이라,
/// 쓰는 도중의 절반 써진 내용을 GUI가 읽는 일이 없게 한다.
/// 권한은 src-tauri 의 store::write_atomic 과 동일하게 디렉터리 0700 / 파일 0600 으로 맞춘다
/// (모든 ~/.budu 파일 권한 일관 적용 불변식 — MCP 가 먼저 파일을 만들어도 넓게 노출되지 않게).
pub(super) fn write_atomic(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)
            .map_err(|e| tf!("디렉터리 생성 실패: {e}", "Couldn't create the folder: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = unique_tmp(path);
    // 실패하면 임시 파일을 치운다 — 이름이 매번 달라(unique_tmp) 남기면 ~/.budu 에 쌓인다.
    let done = write_file_private(&tmp, bytes)
        .and_then(|()| fs::rename(&tmp, path).map_err(|e| tf!("파일 교체 실패: {e}", "Couldn't replace the file: {e}")));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// 파일을 0600 으로 생성해 내용을 쓴다 (생성 후 chmod 사이의 노출 창 제거).
#[cfg(unix)]
fn write_file_private(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| tf!("파일 저장 실패: {e}", "Couldn't save the file: {e}"))?;
    let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
    f.write_all(bytes)
        .map_err(|e| tf!("파일 저장 실패: {e}", "Couldn't save the file: {e}"))
}

#[cfg(not(unix))]
fn write_file_private(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| tf!("파일 저장 실패: {e}", "Couldn't save the file: {e}"))
}

/// 정산 결과를 ~/.budu/x402_settlements.json 에 추가한다(append). 실패해도 결제 흐름은 안 막는다.
/// nonce = 서명 인가의 nonce(GUI 내역 detail 과 매칭). 비밀 아님(공개 결제 증빙).
pub fn record_settlement(
    chain_id: u64,
    nonce: &str,
    tx: &str,
    success: bool,
    undelivered: bool,
    delivered: bool,
    receipt: Option<crate::agent_shared::SignedNote>,
) -> Result<(), String> {
    let path = settlements_path(chain_id)?;
    // 🔴 **읽기-덧붙이기-쓰기를 프로세스 사이에서 한 줄로**. AI 클라이언트마다 MCP
    // 프로세스가 따로 떠서 두 결제가 거의 같이 정산되면, 둘 다 같은 목록을 읽고 나중에 쓴 쪽이 먼저 쓴 정산을
    // 지운다 — 그 내역은 영영 「정산 대기」다. 잠금 파일에 OS 배타 잠금(flock)을 건다; 프로세스가 죽으면 풀린다.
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
    // 있는데 못 읽는 파일은 빈 목록으로 덮지 않는다 — GUI 가 아직 안 가져간 정산(nonce·tx)이 사라진다.
    // 옆으로 치워 바이트를 남기고 새로 시작한다(서명의 결말은 GUI 체인 확인이 따로 찾는다). 치우지도 못하면 기록을 포기한다.
    let mut list: Vec<Settlement> = match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(v) => v,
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
    });
    let json = serde_json::to_string(&list).map_err(|e| {
        tf!(
            "정산 기록 직렬화 실패: {e}",
            "Couldn't serialize the settlement record: {e}"
        )
    })?;
    write_atomic(&path, json.as_bytes())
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
