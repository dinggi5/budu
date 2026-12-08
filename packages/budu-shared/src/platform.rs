// OS 별 공통 저수준 헬퍼 — 디렉터리 디스크 동기화, Windows 선호 UI 언어 조회.

use std::path::Path;

/// 디렉터리 항목(rename·하드링크 결과)을 디스크까지 내린다.
/// Unix 는 디렉터리 파일 디스크립터를 열어 `sync_all` 한다.
/// Windows 는 `File::open(dir)` 이 권한 오류로 실패하고 일반 사용자에게 디렉터리 flush API 가 없으므로 no-op.
#[cfg(unix)]
pub fn sync_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
pub fn sync_dir(_dir: &Path) -> std::io::Result<()> {
    Ok(())
}

/// UTF-16 코드 유닛 슬라이스에 `\\?\` 또는 `\\?\UNC\` 확장 길이 접두를 붙여 NUL 종료 버퍼로 만든다.
/// `to_string_lossy` 를 거치지 않아 비정상 UTF-16 서로게이트가 든 Windows 경로도 손상 없이 보존한다.
#[cfg(any(windows, test))]
pub(crate) fn windows_extended_wide(raw: &[u16]) -> Vec<u16> {
    const BS: u16 = b'\\' as u16;
    const SL: u16 = b'/' as u16;
    const Q: u16 = b'?' as u16;
    const DOT: u16 = b'.' as u16;
    const COLON: u16 = b':' as u16;
    let mut out = Vec::with_capacity(raw.len() + 9);
    if raw.len() >= 4 && raw[0] == BS && raw[1] == BS && (raw[2] == Q || raw[2] == DOT) && raw[3] == BS {
        out.extend_from_slice(raw);
        out.push(0);
        return out;
    }
    let norm: Vec<u16> = raw.iter().map(|&c| if c == SL { BS } else { c }).collect();
    if norm.len() >= 2 && norm[0] == BS && norm[1] == BS {
        out.extend("\\\\?\\UNC\\".encode_utf16());
        out.extend_from_slice(&norm[2..]);
    } else if norm.len() >= 3
        && u8::try_from(norm[0]).is_ok_and(|b| b.is_ascii_alphabetic())
        && norm[1] == COLON
        && norm[2] == BS
    {
        out.extend("\\\\?\\".encode_utf16());
        out.extend_from_slice(&norm);
    } else {
        out.extend_from_slice(&norm);
    }
    out.push(0);
    out
}

/// 내구성 원자 파일 교체 — Unix 는 `fs::rename`(이후 호출자가 `sync_dir`),
/// Windows 는 `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` 로
/// 대상 덮어쓰기와 NTFS 메타데이터 쓰기 관통을 한 번에 요청한다.
/// 다른 리더가 대상 파일을 열어 둔 채 `ERROR_ACCESS_DENIED` 가 나면 POSIX 교체 시맨틱을 지원하는 `fs::rename` 으로 폴백한다.
pub fn replace_file_durable(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt as _;
        const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
        const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
        const ERROR_ACCESS_DENIED: i32 = 5;
        #[link(name = "kernel32")]
        extern "system" {
            fn MoveFileExW(src: *const u16, dst: *const u16, flags: u32) -> i32;
        }
        let abs_from = std::path::absolute(from).unwrap_or_else(|_| from.to_path_buf());
        let abs_to = std::path::absolute(to).unwrap_or_else(|_| to.to_path_buf());
        let raw_from: Vec<u16> = abs_from.as_os_str().encode_wide().collect();
        let raw_to: Vec<u16> = abs_to.as_os_str().encode_wide().collect();
        let src = windows_extended_wide(&raw_from);
        let dst = windows_extended_wide(&raw_to);
        let ok = unsafe {
            MoveFileExW(
                src.as_ptr(),
                dst.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(ERROR_ACCESS_DENIED) {
                return std::fs::rename(from, to);
            }
            return Err(err);
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(from, to)
    }
}

/// NUL 종료 UTF-16 버퍼에서 첫 비어 있지 않은 문자열을 꺼낸다(Windows 로케일 버퍼 파싱용).
#[cfg(any(target_os = "windows", test))]
pub fn first_utf16_zstr(buf: &[u16]) -> Option<String> {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Windows 사용자 선호 UI 언어 첫 항목(예: `"ko-KR"`, `"en-US"`).
/// macOS 의 `AppleLanguages` 와 같은 기준으로 지역 형식이 아닌 UI 언어 순서를 우선 조회하고,
/// 실패 시 사용자 기본 로케일 이름(`GetUserDefaultLocaleName`)으로 폴백한다.
#[cfg(target_os = "windows")]
pub fn windows_preferred_locale() -> Option<String> {
    const MUI_LANGUAGE_NAME: u32 = 0x8;
    const MAX_CHARS: u32 = 4096;
    const LOCALE_NAME_MAX_LENGTH: usize = 85;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserPreferredUILanguages(
            dw_flags: u32,
            pul_num_languages: *mut u32,
            pwsz_languages_buffer: *mut u16,
            pcch_languages_buffer: *mut u32,
        ) -> i32;
        fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
    }

    let mut num: u32 = 0;
    let mut len: u32 = 0;
    let ok = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut num,
            std::ptr::null_mut(),
            &mut len,
        )
    };
    if ok != 0 && len > 0 && len <= MAX_CHARS {
        let mut buf = vec![0u16; len as usize];
        let mut cap = len;
        let ok2 = unsafe {
            GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut num, buf.as_mut_ptr(), &mut cap)
        };
        if ok2 != 0 && num > 0 {
            let valid = (cap as usize).min(buf.len());
            if let Some(tag) = first_utf16_zstr(&buf[..valid]) {
                return Some(tag);
            }
        }
    }

    let mut buf = [0u16; LOCALE_NAME_MAX_LENGTH];
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n > 0 {
        let valid = (n as usize).min(buf.len());
        return first_utf16_zstr(&buf[..valid]);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_dir_succeeds_on_existing_dir() {
        assert!(sync_dir(&std::env::temp_dir()).is_ok());
    }

    #[test]
    fn replace_file_durable_creates_and_overwrites() {
        let dir = std::env::temp_dir().join(format!("budu-replace-durable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src1 = dir.join("tmp1");
        let src2 = dir.join("tmp2");
        let dst = dir.join("target.json");

        std::fs::write(&src1, b"v1").unwrap();
        replace_file_durable(&src1, &dst).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"v1");
        assert!(!src1.exists());

        std::fs::write(&src2, b"v2").unwrap();
        replace_file_durable(&src2, &dst).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"v2");
        assert!(!src2.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn windows_extended_wide_preserves_surrogates_and_adds_prefix() {
        let to_u16 = |s: &str| -> Vec<u16> { s.encode_utf16().collect() };
        assert_eq!(
            windows_extended_wide(&to_u16(r"C:\Users\me\budu\spend.json")),
            to_u16("\\\u{005c}?\\C:\\Users\\me\\budu\\spend.json\0")
        );
        assert_eq!(
            windows_extended_wide(&to_u16(r"\\srv\share\budu\spend.json")),
            to_u16("\\\\?\\UNC\\srv\\share\\budu\\spend.json\0")
        );
        assert_eq!(
            windows_extended_wide(&to_u16(r"\\?\C:\already\prefixed")),
            to_u16("\\\\?\\C:\\already\\prefixed\0")
        );
        // 짝 없는 UTF-16 서로게이트(0xD800)가 U+FFFD 로 바뀌지 않고 그대로 유지되어야 한다.
        let mut with_surrogate = to_u16(r"C:\dir\");
        with_surrogate.push(0xD800);
        let got = windows_extended_wide(&with_surrogate);
        assert!(got.contains(&0xD800));
        assert!(!got.contains(&0xFFFD));
    }

    #[cfg(unix)]
    #[test]
    fn sync_dir_errors_on_missing_dir_unix() {
        let missing = std::env::temp_dir().join(format!(
            "budu-sync-dir-missing-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&missing);
        assert!(sync_dir(&missing).is_err());
    }

    #[test]
    fn first_utf16_zstr_extracts_first_locale() {
        let multi: Vec<u16> = "en-US\0ko-KR\0\0".encode_utf16().collect();
        assert_eq!(first_utf16_zstr(&multi).as_deref(), Some("en-US"));
        let single: Vec<u16> = "ko-KR\0".encode_utf16().collect();
        assert_eq!(first_utf16_zstr(&single).as_deref(), Some("ko-KR"));
        assert_eq!(first_utf16_zstr(&[0, 0]), None);
        assert_eq!(first_utf16_zstr(&[]), None);
    }
}
