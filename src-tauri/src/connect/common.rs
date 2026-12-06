// AI 연결 공통 — 셸 인용, 설치 위치·임시 위치 판별, 버전 폴더 정렬, 시간 제한 실행, 설정 파일 바꿔 쓰기.

use super::*;

/// 셸에 그대로 붙여넣을 수 있게 작은따옴표로 감싼다(안의 ' 는 '\'' 로 탈출).
/// 프론트가 경로에 하는 것과 같은 처리 — 여기서는 JSON 이라 따옴표가 반드시 들어간다.
pub(super) fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// 임시 실행 위치인가 — App Translocation(/private/var/folders/…)과 DMG 마운트.
/// 이 경로를 등록하면 마운트 해제·재실행 순간 죽는 등록이 남는다.
///
/// /Volumes 프리픽스만으로 자르면 외장 SSD·2차 볼륨에 설치한 정상 사용자까지
/// 거부한다 — DMG 는 읽기 전용으로 마운트되고 외장 디스크는
/// 쓰기 가능하니, /Volumes 는 볼륨이 읽기 전용일 때만 임시로 본다.
/// 판정 로직은 순수 심장부(closure 주입, 테스트 대상)로 분리.
pub(super) fn classify_temp_location(
    p: &std::path::Path,
    volume_is_read_only: impl Fn(&std::path::Path) -> bool,
) -> bool {
    // /var 는 /private/var 의 심링크라 current_exe 가 어느 쪽으로 줄지 몰라 둘 다 본다.
    let s = p.to_string_lossy();
    if s.starts_with("/private/var/folders/") || s.starts_with("/var/folders/") {
        return true;
    }
    s.starts_with("/Volumes/") && volume_is_read_only(p)
}

/// 이 경로가 놓인 파일시스템이 읽기 전용으로 마운트돼 있는가 (statfs MNT_RDONLY).
/// 경로가 없거나 statfs 가 실패하면 false — 판별 불가로 사용자를 막지 않는다.
pub(super) fn volume_is_read_only(p: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else {
        return false;
    };
    let mut fs: libc::statfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statfs(c.as_ptr(), &mut fs) };
    rc == 0 && (fs.f_flags & libc::MNT_RDONLY as u32) != 0
}

pub(super) fn path_is_temp_location(p: &std::path::Path) -> bool {
    classify_temp_location(p, volume_is_read_only)
}

/// 설치된 Budu.app 의 budu-mcp — mcpb 런처와 같은 후보 순서(/Applications → ~/Applications).
fn installed_mcp_path() -> Option<PathBuf> {
    let mut apps = vec![PathBuf::from("/Applications/Budu.app")];
    if let Some(h) = dirs::home_dir() {
        apps.push(h.join("Applications/Budu.app"));
    }
    apps.into_iter()
        .map(|a| a.join("Contents/MacOS/budu-mcp"))
        .find(|p| p.is_file())
}

/// 등록·안내에 쓸 budu-mcp 절대경로 + 임시 위치 여부.
///
/// 평소엔 실행 파일 옆의 사이드카다(릴리스 = Budu.app/Contents/MacOS/, dev =
/// target/debug/ — /Applications 하드코딩이 아니라서 ~/Applications 설치도 정확).
/// 임시 위치(Translocation·DMG)에서 실행 중이면 그 옆 경로는 곧 사라지므로
/// 설치본으로 해석하고, 설치본도 없으면 None 을 준다.
pub(super) fn registerable_mcp_path() -> (Option<PathBuf>, bool) {
    let Ok(exe) = std::env::current_exe() else {
        return (None, false);
    };
    if path_is_temp_location(&exe) {
        return (installed_mcp_path(), true);
    }
    let p = exe.parent().map(|d| d.join("budu-mcp"));
    (p.filter(|p| p.is_file()), false)
}

/// 앱 번들의 CFBundleShortVersionString. `/usr/bin/plutil` 로 읽는다 — Info.plist 가
/// 텍스트든 바이너리든 같은 답을 주고, 절대경로라 PATH 에 가짜를 둔 환경을 안 탄다
/// (mcpb 런처와 같은 원칙). 못 읽으면 None — 버전을 모른다고 사용자를 막지는 않는다.
pub(super) fn bundle_short_version(app: &std::path::Path) -> Option<String> {
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!v.is_empty()).then_some(v)
}

/// 임시 실행 → 설치본 등록 조합에서 버전이 갈리는가.
/// 순수 심장부: 설치본 버전을 읽는 함수를 주입받아 없는 경로로도 테스트한다.
///
/// mcp_path 는 `…/Budu.app/Contents/MacOS/budu-mcp` 라서 조상 셋을 올라가면 번들이다.
/// 임시 실행이 아니면 볼 것도 없다 — 그때 mcp_path 는 지금 이 앱 자신의 사이드카다.
pub(super) fn classify_installed_mismatch(
    temp_location: bool,
    mcp_path: Option<&std::path::Path>,
    running_version: &str,
    read_version: impl Fn(&std::path::Path) -> Option<String>,
) -> Option<String> {
    if !temp_location {
        return None;
    }
    let app = mcp_path?.parent()?.parent()?.parent()?;
    let installed = read_version(app)?;
    (installed != running_version).then_some(installed)
}


/// `dir` 바로 아래 폴더들을 버전 숫자 내림차순으로 — 글자 순이면 2.1.9 가 2.1.334 보다 앞선다.
/// 앞의 `v` 는 떼고 본다(nvm 의 `v22.1.0`). 숫자가 아닌 조각은 0.
pub(super) fn dirs_by_version_desc(dir: &std::path::Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut vers: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect();
    let key = |p: &PathBuf| -> Vec<u64> {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect())
            .unwrap_or_default()
    };
    vers.sort_by_key(|p| std::cmp::Reverse(key(p)));
    vers
}


/// .claude.json 의 budu 항목 env 에 `BUDU_AGENT=<id>` 가 있나.
pub(super) fn entry_has_agent(entry: &serde_json::Value, id: &str) -> bool {
    entry
        .get("env")
        .and_then(|e| e.get(crate::agent_shared::AGENT_ENV))
        .and_then(|v| v.as_str())
        == Some(id)
}


/// 자식 프로세스를 최대 `secs` 초 기다린다 — codex(node)가 걸려도 앱이 같이 멈추지 않게. 넘기면 죽이고 오류.
pub(super) fn output_within(mut cmd: Command, secs: u64) -> std::io::Result<std::process::Output> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    // 자식을 새 프로세스 그룹의 우두머리로 — 넘기면 그룹째(셸이 띄운 손자까지) 죽여 파이프를 놓게 한다.
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0).spawn()?;
    let pid = child.id();
    // 파이프 읽기·기다리기는 딴 스레드에서(출력이 커도, 손자가 파이프를 물고 있어도 여기서 막히지 않게).
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(std::time::Duration::from_secs(secs)) {
        Ok(out) => out,
        Err(_) => {
            // 넘겼다 — 자식을 죽인다(남은 스레드는 파이프가 닫히면 끝난다).
            // 먼저 TERM(설정 파일을 쓰던 CLI 가 마무리할 틈), 잠깐 뒤 KILL.
            let group = format!("-{pid}");
            let _ = Command::new("/bin/kill").args(["-TERM", "--", &group]).status();
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let _ = Command::new("/bin/kill").args(["-9", "--", &group]).status();
            Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out"))
        }
    }
}


/// 같은 폴더의 임시 파일에 쓰고 rename — 쓰다 죽어도 원래 설정이 반쯤 깨지지 않게. 폴더·파일 권한은 건드리지 않는다
/// (`store::write_atomic` 은 ~/.budu 용이라 폴더를 0700 으로 좁힌다 — 남의 설정 폴더엔 쓰면 안 된다).
pub(super) fn write_replace(path: &std::path::Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    // 심볼릭 링크(dotfiles 관리 등)면 링크가 아니라 그 끝의 실제 파일을 바꾼다.
    // 끊어진 링크(대상 파일이 아직 없음)는 canonicalize 가 실패한다 — 그때도 링크가 가리키는 자리에 쓴다.
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| match std::fs::read_link(path) {
        Ok(t) if t.is_absolute() => t,
        Ok(t) => path.parent().map(|d| d.join(&t)).unwrap_or(t),
        Err(_) => path.to_path_buf(),
    });
    let path = real.as_path();
    let dir = path.parent().ok_or_else(|| "no parent".to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(".mcp_config.json.budu.{}.tmp", std::process::id()));
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        if let Ok(meta) = std::fs::metadata(path) {
            let _ = f.set_permissions(meta.permissions());
        }
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res.map_err(|e| e.to_string())
}


/// 정식 설치본(…/X.app/Contents/MacOS/budu)에서 도는가. dev(`target/debug`)는 아니다.
pub(super) fn is_app_bundle_exe(exe: &std::path::Path) -> bool {
    let Some(macos) = exe.parent() else { return false };
    let Some(contents) = macos.parent() else { return false };
    let Some(app) = contents.parent() else { return false };
    macos.file_name().is_some_and(|n| n == "MacOS")
        && contents.file_name().is_some_and(|n| n == "Contents")
        && app.extension().is_some_and(|e| e == "app")
}
