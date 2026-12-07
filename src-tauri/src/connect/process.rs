// 외부 CLI 프로세스 조립·시간 제한 실행 — Windows .cmd npm 심 우회, CREATE_NO_WINDOW, Job Object 트리 종료.

use super::*;
use std::path::Path;

/// npm/pnpm `.cmd` 심의 해석 결과 — JS 스크립트(`node.exe` 직접 실행) 또는 네이티브 `.exe` 직접 실행.
#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
pub(super) enum CmdShimTarget {
    NodeScript(Vec<String>),
    DirectExe(Vec<String>),
}

/// npm/pnpm `cmd-shim` 이 생성한 `.cmd` 파일에서 실제 실행 대상을 뽑는다.
/// `cmd.exe` 의 `%*` 재파싱(JSON 큰따옴표 손상 · 8,191자 제한)을 우회하기 위해
/// 추가 플래그가 없는 표준 JS 심과 네이티브 `.exe` 심(예: npm판 Claude `bin/claude.exe`)을 모두 처리한다.
#[cfg(any(windows, test))]
pub(super) fn parse_npm_cmd_shim_target(shim_text: &str) -> Option<CmdShimTarget> {
    for raw in shim_text.lines().rev() {
        let line = raw.trim();
        let Some(before_args) = line.strip_suffix("%*") else { continue };
        let before_args = before_args.trim_end();
        let Some(without_close) = before_args.strip_suffix('"') else { continue };
        let Some(open_idx) = without_close.rfind('"') else { continue };
        let quoted = &without_close[open_idx + 1..];
        let before_script = without_close[..open_idx].trim_end();

        let lower = quoted.to_ascii_lowercase();
        let rel = if lower.starts_with(r"%dp0%\")
            || lower.starts_with("%dp0%/")
            || lower.starts_with(r"%~dp0\")
            || lower.starts_with("%~dp0/")
        {
            &quoted[6..]
        } else if lower.starts_with("%~dp0") {
            &quoted[5..]
        } else {
            continue;
        };
        if rel.is_empty() || rel.contains(['%', '"', '\r', '\n', '\0']) {
            continue;
        }
        let parts: Vec<String> = rel.split(['\\', '/']).map(str::to_string).collect();
        if parts.is_empty() || parts.iter().any(|p| p.is_empty() || p == "." || p == "..") {
            continue;
        }
        let lower_rel = rel.to_ascii_lowercase();

        // 1) 네이티브 .exe 직접 호출 심: 앞 토큰이 없거나 구분자(& / | / @ / call) 직후여야 한다.
        if lower_rel.ends_with(".exe") {
            let direct_ok = before_script.is_empty()
                || matches!(before_script.as_bytes().last(), Some(b'&' | b'|' | b'@'))
                || before_script
                    .split_whitespace()
                    .last()
                    .is_some_and(|tok| tok.eq_ignore_ascii_case("call") || tok.eq_ignore_ascii_case("@call"));
            if direct_ok {
                return Some(CmdShimTarget::DirectExe(parts));
            }
            continue;
        }

        // 2) JS 스크립트 심: 바로 앞 토큰이 node 실행자여야 한다(커스텀 node 플래그가 있으면 .cmd 폴백).
        if !(lower_rel.ends_with(".js") || lower_rel.ends_with(".mjs") || lower_rel.ends_with(".cjs")) {
            continue;
        }
        let bytes = before_script.as_bytes();
        let ends_with_tok = |p: &str| {
            let pb = p.as_bytes();
            bytes.len() >= pb.len()
                && bytes[bytes.len() - pb.len()..].eq_ignore_ascii_case(pb)
                && (bytes.len() == pb.len()
                    || matches!(bytes[bytes.len() - pb.len() - 1], b' ' | b'\t' | b'&' | b'|'))
        };
        let prog_ok = [
            "\"%_prog%\"",
            "\"%dp0%\\node.exe\"",
            "\"%~dp0\\node.exe\"",
            "\"%~dp0node.exe\"",
            "\"%dp0%/node.exe\"",
            "\"%~dp0/node.exe\"",
        ]
        .iter()
        .any(|p| ends_with_tok(p))
            || before_script
                .split_whitespace()
                .last()
                .is_some_and(|tok| tok.eq_ignore_ascii_case("node") || tok.eq_ignore_ascii_case("node.exe"));
        if prog_ok {
            return Some(CmdShimTarget::NodeScript(parts));
        }
    }
    None
}

#[cfg(windows)]
pub(super) fn resolve_direct_exe(cli: &Path) -> Option<PathBuf> {
    if !cli.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("cmd")) {
        return None;
    }
    let shim_dir = cli.parent()?;
    let text = crate::store::read_to_string_limited(cli, 16 * 1024).ok()?;
    let CmdShimTarget::DirectExe(parts) = parse_npm_cmd_shim_target(&text)? else {
        return None;
    };
    let exe = parts.iter().fold(shim_dir.to_path_buf(), |acc, p| acc.join(p));
    is_trusted_executable(&exe).then_some(exe)
}

#[cfg(windows)]
fn find_node_exe(shim_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![shim_dir.join("node.exe")];
    for d in split_abs_env_path() {
        candidates.push(d.join("node.exe"));
    }
    if let Some(pf) = env_dir("ProgramFiles") {
        candidates.push(pf.join("nodejs").join("node.exe"));
    }
    if let Some(local) = env_dir("LOCALAPPDATA") {
        candidates.push(local.join("Volta").join("bin").join("node.exe"));
    }
    candidates.into_iter().find(|p| is_trusted_executable(p))
}

/// 외부 CLI 실행용 `Command` 를 조립한다.
/// Windows `.cmd` npm 심은 가능하면 네이티브 `.exe` 또는 `node.exe <script.js>` 로 직접 실행한다.
pub(super) fn build_cli_command(cli: &Path, augment_path: bool) -> Command {
    #[cfg(windows)]
    {
        let mut extra_paths: Vec<PathBuf> = cli.parent().map(|d| vec![d.to_path_buf()]).unwrap_or_default();
        let is_cmd = cli.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("cmd"));
        let mut cmd = if is_cmd {
            let resolved = cli.parent().and_then(|shim_dir| {
                let text = crate::store::read_to_string_limited(cli, 16 * 1024).ok()?;
                match parse_npm_cmd_shim_target(&text)? {
                    CmdShimTarget::DirectExe(parts) => {
                        let exe = parts.iter().fold(shim_dir.to_path_buf(), |acc, p| acc.join(p));
                        is_trusted_executable(&exe).then_some((exe, None))
                    }
                    CmdShimTarget::NodeScript(parts) => {
                        let script = parts.iter().fold(shim_dir.to_path_buf(), |acc, p| acc.join(p));
                        if !script.is_file() {
                            return None;
                        }
                        let node = find_node_exe(shim_dir)?;
                        Some((node, Some(script)))
                    }
                }
            });
            match resolved {
                Some((prog, script)) => {
                    if let Some(pd) = prog.parent() {
                        extra_paths.push(pd.to_path_buf());
                    }
                    let mut c = Command::new(&prog);
                    if let Some(s) = script {
                        c.arg(s);
                    }
                    c
                }
                None => Command::new(cli),
            }
        } else {
            Command::new(cli)
        };
        if augment_path || is_cmd {
            if let Some(appdata) = env_dir("APPDATA") {
                extra_paths.push(appdata.join("npm"));
            }
            if let Some(pf) = env_dir("ProgramFiles") {
                extra_paths.push(pf.join("nodejs"));
            }
            extra_paths.extend(split_abs_env_path());
            if let Ok(joined) = std::env::join_paths(extra_paths) {
                cmd.env("PATH", joined);
            }
        }
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new(cli);
        if augment_path {
            if let Some(dir) = cli.parent() {
                let rest = std::env::var_os("PATH").unwrap_or_default();
                let mut paths = vec![dir.to_path_buf(), PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")];
                paths.extend(std::env::split_paths(&rest).filter(|d| d.is_absolute()));
                if let Ok(joined) = std::env::join_paths(paths) {
                    cmd.env("PATH", joined);
                }
            }
        }
        cmd
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateJobObjectW(attrs: *const std::ffi::c_void, name: *const u16) -> *mut std::ffi::c_void;
    fn AssignProcessToJobObject(job: *mut std::ffi::c_void, proc: *mut std::ffi::c_void) -> i32;
    fn TerminateJobObject(job: *mut std::ffi::c_void, exit_code: u32) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

/// Windows Job Object RAII 래퍼 — 런처가 먼저 종료돼도 파이프를 물고 있는 손자 프로세스까지 한꺼번에 종료한다.
#[cfg(windows)]
struct WinJob(*mut std::ffi::c_void);

#[cfg(windows)]
impl WinJob {
    fn attach(child: &std::process::Child) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;
        let h = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if h.is_null() {
            return None;
        }
        let ok = unsafe { AssignProcessToJobObject(h, child.as_raw_handle()) };
        if ok == 0 {
            unsafe { CloseHandle(h) };
            return None;
        }
        Some(Self(h))
    }

    fn terminate(&self) {
        unsafe {
            TerminateJobObject(self.0, 1);
        }
    }
}

#[cfg(windows)]
impl Drop for WinJob {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn fallback_taskkill(pid: u32) {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let taskkill = std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("taskkill.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("taskkill.exe"));
    let _ = Command::new(taskkill)
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// 자식 프로세스를 최대 `secs` 초 기다린다 — CLI(node 등)가 걸려도 앱이 같이 멈추지 않게. 넘기면 죽이고 오류.
pub(super) fn output_within(mut cmd: Command, secs: u64) -> std::io::Result<std::process::Output> {
    use std::process::Stdio;
    #[cfg(unix)]
    let child = {
        use std::os::unix::process::CommandExt;
        // 자식을 새 프로세스 그룹의 우두머리로 — 넘기면 그룹째(셸이 띄운 손자까지) 죽여 파이프를 놓게 한다.
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()?
    };
    #[cfg(windows)]
    let (child, win_job) = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        let job = WinJob::attach(&child);
        (child, job)
    };
    let pid = child.id();
    // 파이프 읽기·기다리기는 딴 스레드에서(출력이 커도, 손자가 파이프를 물고 있어도 여기서 막히지 않게).
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(std::time::Duration::from_secs(secs)) {
        Ok(out) => out,
        Err(_) => {
            #[cfg(unix)]
            {
                let group = format!("-{pid}");
                let _ = Command::new("/bin/kill").args(["-TERM", "--", &group]).status();
                std::thread::sleep(std::time::Duration::from_millis(1500));
                let _ = Command::new("/bin/kill").args(["-9", "--", &group]).status();
            }
            #[cfg(windows)]
            {
                if let Some(job) = win_job {
                    job.terminate();
                } else {
                    fallback_taskkill(pid);
                }
            }
            Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out"))
        }
    }
}
