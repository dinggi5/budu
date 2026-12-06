// 응답 종류(mime) 판정과 파일로 저장하기 — 저장 폴더 · 새 이름 · 맥 격리 표시.

use super::*;

/// Content-Type 에서 파라미터를 뗀 소문자 mime.
pub fn mime_of(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// 글자로 보여 줄 mime 인가.
pub(super) fn is_textual(mime: &str) -> bool {
    mime.starts_with("text/")
        || mime == "application/json"
        || mime.ends_with("+json")
        || mime == "application/xml"
        || mime.ends_with("+xml")
        || mime == "application/javascript"
        || mime == "application/x-ndjson"
        || mime == "application/x-www-form-urlencoded"
}

/// MCP image content 로 붙일 수 있는 mime.
pub(super) fn inline_image_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    )
}

/// 저장 파일 확장자 — 서버가 준 파일 이름은 쓰지 않는다(경로 조작 방지). 모르는 mime 은 `bin`.
pub(super) fn extension_for(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        "audio/mpeg" => "mp3",
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        "audio/ogg" => "ogg",
        "video/mp4" => "mp4",
        "text/csv" => "csv",
        "text/html" => "html",
        "text/markdown" => "md",
        m if m == "application/json" || m.ends_with("+json") => "json",
        m if m.starts_with("text/") => "txt",
        _ => "bin",
    }
}

/// 저장 폴더. `BUDU_DOWNLOAD_DIR` > `~/Downloads/Budu` > `~/.budu/downloads`.
pub(super) fn download_dirs() -> Vec<PathBuf> {
    let mut dirs_out = Vec::new();
    if let Some(d) = std::env::var_os("BUDU_DOWNLOAD_DIR").filter(|v| !v.is_empty()) {
        // 지정했으면 그 폴더만 쓴다 — 다른 곳으로 몰래 새지 않는다.
        dirs_out.push(PathBuf::from(d));
        return dirs_out;
    }
    if let Some(d) = dirs::download_dir() {
        dirs_out.push(d.join("Budu"));
    }
    if let Ok(j) = crate::wallet::budu_dir() {
        dirs_out.push(j.join("downloads"));
    }
    dirs_out
}

/// 지금 쓰려는 경로를 밖에 알리는 자리 — 저장이 늦어 결과를 먼저 낼 때 그 경로를 말하려고.
pub(super) type Trying = std::sync::Arc<std::sync::Mutex<Option<PathBuf>>>;

/// 새 파일을 만들어 쓴다(덮어쓰지 않는다). 첫 폴더가 막히면(권한 등) 다음 폴더로.
/// `trying` 이 있으면 쓰기 **전에** 그 경로를 적어 둔다 — 쓰기가 권한 창에 막혀 있는 동안 읽힌다.
pub(super) fn save_bytes(bytes: &[u8], ext: &str, trying: Option<&Trying>) -> Result<PathBuf, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let mut last_err = ts!("저장할 폴더가 없어요", "No folder to save into").to_string();
    for dir in download_dirs() {
        for attempt in 0..8u32 {
            let name = format!(
                "budu-{}-{:06}{}.{ext}",
                now.as_secs(),
                now.subsec_micros(),
                if attempt == 0 {
                    String::new()
                } else {
                    format!("-{attempt}")
                }
            );
            let path = dir.join(name);
            if let Some(t) = trying {
                if let Ok(mut g) = t.lock() {
                    *g = Some(path.clone());
                }
            }
            match write_new(&dir, &path, bytes) {
                Ok(p) => return Ok(p),
                Err(WriteErr::Exists) => continue,
                Err(WriteErr::Other(e)) => {
                    last_err = e;
                    break;
                }
            }
        }
    }
    Err(last_err)
}

enum WriteErr {
    Exists,
    Other(String),
}

fn write_new(dir: &Path, path: &Path, bytes: &[u8]) -> Result<PathBuf, WriteErr> {
    use std::io::Write;
    std::fs::create_dir_all(dir).map_err(|e| WriteErr::Other(e.to_string()))?;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    // 받은 콘텐츠는 이 사용자만 읽는다 — **만들 때부터** 0600. 다 쓴 뒤에 좁히면 그 사이 연
    // 다른 계정의 핸들은 좁힌 뒤에도 읽힌다.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = match opts.open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(WriteErr::Exists),
        Err(e) => return Err(WriteErr::Other(e.to_string())),
    };
    if let Err(e) = f.write_all(bytes) {
        let _ = std::fs::remove_file(path);
        return Err(WriteErr::Other(e.to_string()));
    }
    mark_quarantine(path);
    Ok(path.to_path_buf())
}

/// macOS: 인터넷에서 받은 파일 표시(`com.apple.quarantine`)를 붙인다 — 열 때 Gatekeeper 가 확인한다.
/// 붙이지 못해도 저장은 그대로 둔다.
#[cfg(target_os = "macos")]
fn mark_quarantine(path: &Path) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = std::process::Command::new("/usr/bin/xattr")
        .arg("-w")
        .arg("com.apple.quarantine")
        .arg(format!("0081;{secs:x};Budu;"))
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(not(target_os = "macos"))]
fn mark_quarantine(_path: &Path) {}
