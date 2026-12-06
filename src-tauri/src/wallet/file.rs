// wallet.enc 파일 — 한 줄로 세운 읽기·쓰기, 옛 KDF 올리기.

use super::*;

/// 🔴 **wallet.enc 의 읽기-수정-쓰기를 한 줄로 세운다**. 계정 추가·전환·이름·백업 표시·
/// KDF 업그레이드가 각자 파일을 통째로 읽고 고쳐 통째로 쓴다 — 특히 업그레이드는 송금 스레드에서 1초 안팎의 KDF 를
/// 돈 뒤에 쓰므로, 그 사이 화면에서 한 계정 추가·전환을 옛 사본으로 덮어 계정이 앱에서 사라졌다.
/// wallet.enc 를 쓰는 건 이 프로세스(GUI)뿐이라 프로세스 안 잠금이면 된다(MCP 는 읽기만).
/// 잠금 안에서 `unlock_signer` 를 부르지 말 것 — 업그레이드가 같은 잠금을 잡는다(재진입 없음).
static WALLET_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(super) fn wallet_guard() -> std::sync::MutexGuard<'static, ()> {
    WALLET_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// 암호화된 지갑을 디스크에 저장 (소유자만 읽기/쓰기, 원자 교체 —
/// mark_backed_up 등 재작성 중 크래시로 지갑 파일이 깨지면 키 유실이라 치명적).
/// wallet.enc 는 키 그 자체라 **디스크까지 내린다** — rename 만 하면 전원이 나갔을 때 새 지갑·
/// 새 계정·KDF 업그레이드가 빈 파일로 돌아갈 수 있다. 디렉터리 동기화만 실패한 경우(`NotDurable`)는 새 내용이 이미
/// 제자리라 성공으로 친다 — 실패로 돌리면 「이미 지갑이 있다」와 엉킨다. 그 구분이 필요한 곳(평문 원본 삭제)은 `_strict`.
///
/// 디렉터리 동기화만 실패했으면 한 번 더 해 본다 — 그래도 안 되면 성공으로 두고 남긴다. 파일 자체는 동기화했고
/// APFS 에서 디렉터리 fsync 실패는 사실상 안 생긴다. 실패로 돌리면 새 지갑이 「만들었는데 실패」가 돼 다시 만들 수도 없다.
pub(super) fn write_encrypted(w: &EncryptedWallet) -> Result<(), String> {
    match write_encrypted_strict(w) {
        Ok(()) => Ok(()),
        Err(crate::store::DurableError::NotDurable(e)) => {
            let again = enc_path()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .map(|d| fs::File::open(d).and_then(|f| f.sync_all()).is_ok())
                .unwrap_or(false);
            if !again {
                eprintln!("[wallet] wallet.enc 디렉터리 동기화 실패(파일은 제자리): {e}");
            }
            Ok(())
        }
        Err(crate::store::DurableError::NotWritten(e)) => Err(e),
    }
}

fn write_encrypted_strict(w: &EncryptedWallet) -> Result<(), crate::store::DurableError> {
    write_wallet_file(w, true)
}

/// **새** 지갑을 내건다 — 이미 wallet.enc 가 있으면 실패한다. 만들기·가져오기만 쓴다:
/// 「없나 보고 쓰기」 사이에 다른 앱이 먼저 만들었으면 그 시드를 덮지 않는다. 실패 구분은 `write_encrypted_strict` 와 같다.
fn create_encrypted_strict(w: &EncryptedWallet) -> Result<(), crate::store::DurableError> {
    write_wallet_file(w, false)
}

/// 새 지갑을 내건다 — 디렉터리 동기화만 실패한 경우는 `write_encrypted` 처럼 한 번 더 시도한 뒤 성공으로 친다(파일은 제자리).
pub(super) fn create_encrypted(w: &EncryptedWallet) -> Result<(), String> {
    match create_encrypted_strict(w) {
        Ok(()) => Ok(()),
        Err(crate::store::DurableError::NotDurable(e)) => {
            let again = enc_path()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .map(|d| fs::File::open(d).and_then(|f| f.sync_all()).is_ok())
                .unwrap_or(false);
            if !again {
                eprintln!("[wallet] 새 wallet.enc 디렉터리 동기화 실패(파일은 제자리): {e}");
            }
            Ok(())
        }
        Err(crate::store::DurableError::NotWritten(e)) => Err(e),
    }
}

fn write_wallet_file(w: &EncryptedWallet, replace: bool) -> Result<(), crate::store::DurableError> {
    let json = serde_json::to_string_pretty(w).map_err(|e| {
        crate::store::DurableError::NotWritten(tf!(
            "직렬화 실패: {e}",
            "Couldn't serialize the wallet: {e}"
        ))
    })?;
    if json.len() as u64 > WALLET_MAX_BYTES {
        return Err(crate::store::DurableError::NotWritten(
            ts!("지갑 파일이 최대 크기를 넘습니다", "The wallet file exceeds the maximum size").into(),
        ));
    }
    let path = enc_path().map_err(crate::store::DurableError::NotWritten)?;
    if replace {
        crate::store::write_atomic_durable(&path, json.as_bytes())
    } else {
        crate::store::create_durable(&path, json.as_bytes())
    }
}

const WALLET_MAX_BYTES: u64 = 256 * 1024;

pub(crate) fn read_encrypted() -> Result<EncryptedWallet, String> {
    let data = crate::store::read_to_string_limited(&enc_path()?, WALLET_MAX_BYTES).map_err(|e| {
        tf!(
            "지갑 파일 읽기 실패: {e}",
            "Couldn't read the wallet file: {e}"
        )
    })?;
    serde_json::from_str(&data).map_err(|e| {
        tf!(
            "지갑 파일 파싱 실패: {e}",
            "Couldn't parse the wallet file: {e}"
        )
    })
}

/// v2(옛 KDF) 지갑을 강화 파라미터(v3)로, 또는 보호 표시가 필요한 지갑을 v4 로 재암호화한 사본을 만든다.
/// `marked` = 복호화 시 실제 v4 AAD 로 인증되었는지(평문 `version` 칸을 4 로 위조한 v3 파일은 `marked == false` 라 여기서 진짜 v4 로 올린다).
/// `protect` = 설정 보호 표시를 지녀야 한다(이미 표시가 있었다·방금 보호를 세웠다).
/// 순수 함수 — 디스크에 안 쓴다(쓰기는 maybe_upgrade_kdf). backed_up·계정 목록은 보존.
pub(super) fn upgraded_wallet(
    w: &EncryptedWallet,
    phrase: &str,
    password: &str,
    marked: bool,
    protect: bool,
) -> Option<EncryptedWallet> {
    let weak_kdf = w.kdf_m < KDF_M_V3 || w.kdf_t < KDF_T_V3 || w.kdf_p < KDF_P_V3;
    let mut nw = if protect {
        if marked && w.version >= 4 && !weak_kdf {
            return None;
        }
        encrypt_protected(phrase, &w.address, password).ok()?
    } else {
        if w.version >= 3 && !weak_kdf {
            return None;
        }
        encrypt_wallet(phrase, &w.address, password).ok()?
    };
    nw.backed_up = w.backed_up;
    nw.accounts = w.accounts.clone();
    nw.active = w.active;
    Some(nw)
}

/// 비번 잠금 해제 성공 시 옛 KDF(v2) 파일을 v3로, 보호 표시가 필요한 파일을 v4로 재암호화한다 (lazy 업그레이드).
/// 실패해도 조용히 넘어간다 — 업그레이드는 부가 기능, 잠금 해제를 막으면 안 된다.
/// (write_encrypted = 원자 교체라 도중 크래시에도 기존 파일이 깨지지 않는다.)
///
/// 재암호화(KDF)는 잠금 밖에서 하고, 쓰기 직전에 잠금 안에서 **최신 파일을 다시 읽는다**:
/// 그새 바뀐 계정 목록·활성·백업 표시를 싣고, 암호문이 달라졌으면(다른 시드를 가져왔다·이미 업그레이드됐다) 쓰지 않는다.
pub(crate) fn maybe_upgrade_kdf(
    w: &EncryptedWallet,
    phrase: &str,
    password: &str,
    marked: bool,
    protect: bool,
) {
    let Some(nw) = upgraded_wallet(w, phrase, password, marked, protect) else {
        return;
    };
    let _g = wallet_guard();
    let Ok(latest) = read_encrypted() else {
        return;
    };
    if let Some(nw) = carry_metadata(nw, w, &latest) {
        let _ = write_encrypted(&nw);
    }
}

/// 업그레이드 사본에 최신 파일의 메타데이터를 싣는다 — 최신 파일이 업그레이드를 시작한 그 지갑(같은 암호문, 아직 v2)일
/// 때만. 순수 함수(테스트용).
pub(super) fn carry_metadata(
    mut nw: EncryptedWallet,
    started: &EncryptedWallet,
    latest: &EncryptedWallet,
) -> Option<EncryptedWallet> {
    if latest.version != started.version || latest.ciphertext != started.ciphertext {
        return None;
    }
    nw.backed_up = latest.backed_up;
    nw.accounts = latest.accounts.clone();
    nw.active = latest.active;
    // 주소도 최신 파일 것을 — 업그레이드 사본은 옛 `w.address` 로 만들었다. 정본은 언제나 디스크의 최신 파일이다.
    nw.address = latest.address.clone();
    Some(nw)
}
