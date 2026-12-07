// `store` 의 OS 별 파일 권한·잠금 식별 헬퍼.

use crate::i18n::tf;
use std::fs;
use std::path::Path;

/// `app.lock` 파일을 연다.
/// Windows 는 `FILE_SHARE_DELETE` 를 빼서(읽기·쓰기 공유만 허용) 프로세스가 쥔 동안
/// 다른 프로세스가 잠금 파일을 삭제하거나 교체하지 못하게 커널 수준에서 막는다.
pub(super) fn open_app_lock(path: &Path) -> std::io::Result<fs::File> {
    let mut opts = fs::OpenOptions::new();
    opts.create(true).truncate(false).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_WRITE: u32 = 0x2;
        opts.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
    }
    opts.open(path)
}

/// 쥐고 있는 `app.lock` 파일 디스크립터가 현재 디스크 경로와 같은 파일인지 확인한다.
/// Unix 는 `(dev, ino)` 를 대조해 파일 교체·삭제를 감지한다.
#[cfg(unix)]
pub(super) fn app_lock_identity_ok(file: &fs::File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(held) = file.metadata() else {
        return false;
    };
    let Ok(disk) = fs::symlink_metadata(path) else {
        return false;
    };
    disk.file_type().is_file() && held.dev() == disk.dev() && held.ino() == disk.ino()
}

#[cfg(not(unix))]
pub(super) fn app_lock_identity_ok(_file: &fs::File, _path: &Path) -> bool {
    true
}

/// 디렉터리 권한을 소유자 전용(0700)으로 좁힌다(Unix 전용 — Windows 는 사용자 프로필 ACL 을 따른다).
pub(super) fn restrict_dir(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// 임시 파일을 `create_new(O_EXCL)` + 0600(Unix) 으로 생성해 내용을 쓰고(필요 시 같은 디스크립터에서 fsync) 닫는다.
/// 쓰기나 동기화에 실패하면 방금 만든 임시 파일을 지우고 Err 를 돌려준다(이미 있던 파일은 절대 건드리지 않는다).
pub(super) fn write_file_private(path: &Path, bytes: &[u8], sync: bool) -> Result<(), String> {
    use std::io::Write;
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts
        .open(path)
        .map_err(|e| tf!("파일 저장 실패: {e}", "Couldn't save the file: {e}"))?;
    let res = f
        .write_all(bytes)
        .and_then(|()| if sync { f.sync_all() } else { Ok(()) });
    if let Err(e) = res {
        drop(f);
        let _ = fs::remove_file(path);
        return Err(tf!("파일 저장 실패: {e}", "Couldn't save the file: {e}"));
    }
    Ok(())
}
