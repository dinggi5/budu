use super::*;

/// 🔴 잠금을 쥔 동안 두 번째는 Busy, 첫째가 놓으면(프로세스 끝) 잡힌다.
#[test]
fn second_app_lock_is_busy_until_the_first_lets_go() {
    let dir = std::env::temp_dir().join(format!("budu-applock-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.lock");
    let (a, held) = lock_at(&path, std::time::Duration::ZERO);
    assert_eq!(a, AppLock::Held);
    let (b, _) = lock_at(&path, std::time::Duration::from_millis(300));
    assert_eq!(b, AppLock::Busy);
    drop(held);
    let (c, _) = lock_at(&path, std::time::Duration::ZERO);
    assert_eq!(c, AppLock::Held);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 🔴 **동시에 같은 파일을 원자 쓰기해도 결과는 둘 중 하나의 온전한 내용이어야 한다**.
/// 섞인 내용이 rename 되면 wallet.enc 는 키 유실이다.
#[test]
fn concurrent_atomic_writes_never_mix() {
    let dir = std::env::temp_dir().join(format!("budu-test-race-{}", std::process::id()));
    let path = dir.join("wallet.enc");
    let a = vec![b'a'; 256 * 1024];
    let b = vec![b'b'; 64 * 1024];
    for _ in 0..40 {
        let (p1, p2) = (path.clone(), path.clone());
        let (a1, b1) = (a.clone(), b.clone());
        let t1 = std::thread::spawn(move || {
            for _ in 0..5 {
                let _ = write_atomic(&p1, &a1);
            }
        });
        let t2 = std::thread::spawn(move || {
            for _ in 0..5 {
                let _ = write_atomic(&p2, &b1);
            }
        });
        t1.join().unwrap();
        t2.join().unwrap();
        let got = fs::read(&path).unwrap();
        assert!(got == a || got == b, "섞인 내용: len={}", got.len());
    }
    let _ = fs::remove_dir_all(&dir);
}

// 새 지갑 쓰기: 있던 파일을 덮지 않는다.
#[test]
fn create_durable_never_replaces() {
    let dir = std::env::temp_dir().join(format!("budu-create-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let path = dir.join("wallet.enc");
    create_durable(&path, b"first").unwrap();
    assert!(matches!(create_durable(&path, b"second"), Err(DurableError::NotWritten(_))));
    assert_eq!(fs::read(&path).unwrap(), b"first");
    // 임시 파일이 남지 않는다(링크 뒤에도, 실패 뒤에도).
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    let _ = fs::remove_dir_all(&dir);
}

// 원자 쓰기: 내용이 교체되고 임시 파일이 안 남는다 (크래시 시 절반 써진 파일 방지의 기반).
#[test]
fn write_atomic_roundtrip() {
    let dir = std::env::temp_dir().join(format!("budu-test-{}", std::process::id()));
    let path = dir.join("atomic.json");
    write_atomic(&path, b"one").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "one");
    write_atomic(&path, b"two").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "two");
    // rename 후 임시 파일 없음(이름이 작성자마다 달라 디렉터리를 훑는다).
    let leftovers = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .count();
    assert_eq!(leftovers, 0);

    // 파일은 0600, 디렉터리는 0700 (타 계정 차단).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let fmode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let dmode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(fmode, 0o600, "파일 권한 0600");
        assert_eq!(dmode, 0o700, "디렉터리 권한 0700");
    }
    let _ = fs::remove_dir_all(dir);
}
