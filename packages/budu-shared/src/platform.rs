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
