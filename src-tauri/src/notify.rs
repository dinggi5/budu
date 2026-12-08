// OS 알림 — 자율 결제(비번 없이 승인)를 보호자에게 사후 통지한다.
// 수동 승인(비번 입력)은 사람이 이미 봤으므로 알림 대상이 아니다.

/// macOS 알림. tauri-plugin-notification(notify-rust)은 옛 NSUserNotificationCenter 를 쓰는데
/// 최신 macOS(26에서 확인)가 이를 조용히 버린다 — show()가 Ok 인데 화면엔 안 뜸.
/// 동작이 확인된 osascript 경로를 쓴다. (장기적으론 UNUserNotificationCenter + 서명 번들이 정석)
use crate::i18n::{tf, ts};
use crate::settings::Settings;

/// OS 알림 범주 — 보안 경고는 항상 켜짐(필터·토글로 끌 수 없음).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotifyKind {
    Approval,
    AutoPay,
    Limit,
    #[allow(dead_code)]
    Security,
}

/// 설정(종류별 토글 + 계정·AI 필터)에 따라 이 알림을 보낼지 결정한다.
/// 보안 경고(`Security`)는 필터·토글과 무관하게 항상 보낸다.
pub(crate) fn should_notify(
    settings: &Settings,
    kind: NotifyKind,
    account: Option<u32>,
    agent: Option<&str>,
) -> bool {
    if kind == NotifyKind::Security {
        return true;
    }
    let enabled = match kind {
        NotifyKind::Approval => settings.notify_approval,
        NotifyKind::AutoPay => settings.notify_auto,
        NotifyKind::Limit => settings.notify_limit,
        NotifyKind::Security => true,
    };
    if !enabled {
        return false;
    }
    if let Some(idx) = account {
        if settings.notify_muted_accounts.contains(&idx) {
            return false;
        }
    }
    if let Some(a) = agent {
        let a = a.trim();
        if !a.is_empty() && settings.notify_muted_agents.iter().any(|m| m == a) {
            return false;
        }
    }
    true
}

/// 승인 요청 알림 문구 (title, body).
pub(crate) fn approval_notice(
    token: &str,
    amount: &str,
    to: &str,
    resource: &str,
    hide_amount: bool,
) -> (String, String) {
    let title = if hide_amount {
        ts!("결제 승인 요청", "Payment approval needed").to_string()
    } else {
        tf!("결제 승인 요청 · {amount} {token}", "Approval needed · {amount} {token}")
    };
    let target = if resource.is_empty() { short_addr(to) } else { resource.to_string() };
    let body = tf!("확인 후 승인해 주세요 · {target}", "Review and approve · {target}");
    (title, body)
}

/// 요청당 한 번만 승인 요청 OS 알림을 보낸다(창 깨우기·프론트 폴링 양쪽에서 불려도 중복 발송 방지).
pub(crate) fn notify_approval_once(req: &crate::ipc::PaymentRequest) {
    static LAST_ID: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    if let Ok(mut g) = LAST_ID.lock() {
        if g.as_deref() == Some(req.id.as_str()) {
            return;
        }
        *g = Some(req.id.clone());
    }
    let settings = crate::settings::read_settings();
    let agent_opt = req.agent.as_ref().map(|a| a.id.as_str());
    if !should_notify(&settings, NotifyKind::Approval, Some(req.account), agent_opt) {
        return;
    }
    let (title, body) = approval_notice(&req.token, &req.amount, &req.to, &req.resource, settings.notify_hide_amount);
    show_notification(&title, &body);
}

/// OS 알림 발송 — macOS 는 osascript, Windows 는 WinRT Toast(PowerShell + CREATE_NO_WINDOW).
#[cfg(target_os = "macos")]
pub(crate) fn show_notification(title: &str, body: &str) {
    let script = format!(
        "display notification \"{}\" with title \"{}\"",
        applescript_escape(body),
        applescript_escape(title)
    );
    match std::process::Command::new("osascript")
        .arg("-e")
        .arg(script)
        .spawn()
    {
        // 끝나길 기다리는 스레드 — 결제 경로를 안 막으면서 좀비 프로세스도 안 남긴다.
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => eprintln!("자율 결제 알림 실패: {e}"),
    }
}

/// Windows Toast 알림용 정적 PowerShell 스크립트.
/// 제목·본문은 스크립트 문자열에 끼워 넣지 않고 이스케이프된 XML 환경변수(`BUDU_TOAST_XML`)로만 전달한다.
#[cfg(target_os = "windows")]
const WINDOWS_TOAST_SCRIPT: &str = r#"
$id = 'com.dinggi5.budu'
$reg = "HKCU:\Software\Classes\AppUserModelId\$id"
if (-not (Test-Path $reg)) {
  New-Item -Path $reg -Force | Out-Null
  Set-ItemProperty -Path $reg -Name 'DisplayName' -Value 'Budu' -Type String
}
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml($env:BUDU_TOAST_XML)
$toast = New-Object Windows.UI.Notifications.ToastNotification $xml
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id).Show($toast)
"#;

#[cfg(target_os = "windows")]
fn windows_powershell_exe() -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    const MAX_CHARS: usize = 4096;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemDirectoryW(lp_buffer: *mut u16, u_size: u32) -> u32;
    }

    let mut buf = vec![0u16; 260];
    let mut n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n > MAX_CHARS {
        return None;
    }
    if n >= buf.len() {
        buf.resize(n, 0);
        n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if n == 0 || n >= buf.len() {
            return None;
        }
    }
    let sys_dir = std::path::PathBuf::from(std::ffi::OsString::from_wide(&buf[..n]));
    let exe = sys_dir
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    exe.is_file().then_some(exe)
}

#[cfg(target_os = "windows")]
pub(crate) fn show_notification(title: &str, body: &str) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let Some(ps) = windows_powershell_exe() else {
        eprintln!("자율 결제 알림 실패: 시스템 PowerShell 경로를 찾지 못했습니다");
        return;
    };
    let xml = windows_toast_xml(title, body);
    match std::process::Command::new(ps)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            WINDOWS_TOAST_SCRIPT,
        ])
        .env("BUDU_TOAST_XML", xml)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => eprintln!("자율 결제 알림 실패: {e}"),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) fn show_notification(_title: &str, _body: &str) {}

/// AppleScript 문자열 리터럴 이스케이프. 알림 내용에 외부 입력(x402 리소스 URL)이 들어가므로
/// 따옴표/백슬래시를 막아 스크립트 주입을 차단한다.
#[cfg(any(target_os = "macos", test))]
fn applescript_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Windows Toast XML 텍스트 이스케이프.
/// 제어 문자를 제거·치환하고 5대 XML 특수문자를 이스케이프해 외부 URL 로 인한 XML 깨짐·태그 주입을 차단한다.
#[cfg(any(target_os = "windows", test))]
fn xml_escape(s: &str) -> String {
    const MAX_CHARS: usize = 256;
    let mut out = String::with_capacity(s.len().min(MAX_CHARS));
    for c in s.chars().take(MAX_CHARS) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\r' | '\n' | '\t' => out.push(' '),
            c if c.is_control() || matches!(c, '\u{FFFE}' | '\u{FFFF}') => {}
            c => out.push(c),
        }
    }
    out
}

/// Windows WinRT Toast XML 문서를 조립한다(순수 함수 — 테스트용).
#[cfg(any(target_os = "windows", test))]
fn windows_toast_xml(title: &str, body: &str) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        xml_escape(title),
        xml_escape(body)
    )
}

/// 자율 승인 알림 문구 (title, body). 순수 함수 — 테스트용 분리.
///
/// `hide_amount`(프라이버시): macOS 알림은 잠금 화면에도 뜨고 화면 공유·녹화에도
/// 잡힌다. 켜면 제목에서 금액을 뺀다("자율 결제"만). 대상(주소·리소스)은 body 에 남긴다 —
/// 알림의 목적이 "돈이 어디로 나갔는지 사후 인지"라, 다 가리면 알림을 끄는 것과 같아진다.
pub(crate) fn auto_pay_notice(
    kind: &str,
    token: &str,
    amount: &str,
    to: &str,
    resource: &str,
    hide_amount: bool,
) -> (String, String) {
    let title = if hide_amount {
        ts!("자율 결제", "Autopay").to_string()
    } else {
        tf!("자율 결제 {amount} {token}", "Autopay {amount} {token}")
    };
    let body = if kind == crate::policy::KIND_X402 {
        let target = if resource.is_empty() { to } else { resource };
        tf!("x402 결제 · {target}", "x402 payment · {target}")
    } else {
        // 지금은 x402 하나뿐이다 — 모르는 방식이 오면 받는 주소만 보인다.
        short_addr(to)
    };
    (title, body)
}

/// 주소 축약 표시 ("HAgk14Jp…KpqK"). 솔라나 주소는 base58(ASCII)이라 바이트 슬라이스 안전.
fn short_addr(a: &str) -> String {
    if a.len() > 12 {
        format!("{}…{}", &a[..8], &a[a.len() - 4..])
    } else {
        a.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 자율 승인 알림 문구: x402는 리소스 URL, 송금은 축약 주소. 알림은 비밀(비번·니모닉) 미포함.
    #[test]
    fn auto_pay_notice_formats() {
        let (t, b) = auto_pay_notice(
            crate::policy::KIND_X402,
            "USDC",
            "0.01",
            "2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4",
            "https://port.budu.example/wave",
            false,
        );
        assert_eq!(t, "자율 결제 0.01 USDC");
        assert_eq!(b, "x402 결제 · https://port.budu.example/wave");

        // x402인데 리소스가 비면 주소로 폴백
        let (_, b) = auto_pay_notice(crate::policy::KIND_X402, "USDC", "0.01", "0xABCD", "", false);
        assert_eq!(b, "x402 결제 · 0xABCD");

        let (t, b) = auto_pay_notice(
            "transfer",
            "USDC",
            "1.5",
            "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk",
            "",
            false,
        );
        assert_eq!(t, "자율 결제 1.5 USDC");
        assert_eq!(b, "HAgk14Jp…Kpqk");
    }

    // 금액 숨기기: 제목에서 금액·토큰이 빠지고, body(대상)는 그대로 남는다.
    // 잠금 화면·화면 공유에 금액이 안 보이게 하는 옵션이라 제목만 본다.
    #[test]
    fn auto_pay_notice_hides_amount() {
        let (t, b) = auto_pay_notice(
            crate::policy::KIND_X402,
            "USDC",
            "0.01",
            "0xABCD",
            "https://port.budu.example/wave",
            true,
        );
        assert_eq!(t, "자율 결제");
        assert!(!t.contains("0.01") && !t.contains("USDC"));
        assert_eq!(b, "x402 결제 · https://port.budu.example/wave");

        let (t, b) = auto_pay_notice(
            "transfer",
            "USDC",
            "1.5",
            "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk",
            "",
            true,
        );
        assert_eq!(t, "자율 결제");
        assert_eq!(b, "HAgk14Jp…Kpqk");
    }

    // 알림은 osascript 문자열 리터럴로 들어간다 — 외부 입력(리소스 URL)의 따옴표/백슬래시가
    // 스크립트를 깨거나 주입하지 못하게 이스케이프되는지.
    #[test]
    fn applescript_escape_blocks_injection() {
        assert_eq!(
            applescript_escape(r#"a" & (do shell script "rm") & ""#),
            r#"a\" & (do shell script \"rm\") & \""#
        );
        assert_eq!(applescript_escape(r"back\slash"), r"back\\slash");
        assert_eq!(applescript_escape("평범한 문장"), "평범한 문장");
    }

    // Windows Toast XML 이스케이프: 외부 리소스 URL 의 태그·따옴표·제어문자가 XML 구조를 깨거나
    // 임의의 toast 액션 태그를 주입하지 못하게 차단하는지 검증.
    #[test]
    fn xml_escape_blocks_markup_and_control_chars() {
        assert_eq!(
            xml_escape(r#"<text>a&b</text><actions>"x"'y'"#),
            "&lt;text&gt;a&amp;b&lt;/text&gt;&lt;actions&gt;&quot;x&quot;&apos;y&apos;"
        );
        assert_eq!(xml_escape("줄바꿈\r\n탭\t널\0제어\x07끝"), "줄바꿈  탭 널제어끝");
        let xml = windows_toast_xml("제목 <1>", "https://a.example/?x=1&y=<tag>");
        assert!(xml.starts_with("<toast><visual><binding template=\"ToastGeneric\">"));
        assert!(xml.contains("<text>제목 &lt;1&gt;</text>"));
        assert!(xml.contains("<text>https://a.example/?x=1&amp;y=&lt;tag&gt;</text>"));
        assert!(xml.ends_with("</binding></visual></toast>"));
    }

    #[test]
    fn xml_escape_caps_length_safely_on_unicode() {
        let long = "가".repeat(400);
        let escaped = xml_escape(&long);
        assert_eq!(escaped.chars().count(), 256);
    }

    #[test]
    fn should_notify_respects_toggles_and_filters() {
        let mut s = Settings::default();
        assert!(should_notify(&s, NotifyKind::Approval, Some(0), Some("codex")));
        assert!(should_notify(&s, NotifyKind::AutoPay, Some(0), Some("codex")));
        assert!(should_notify(&s, NotifyKind::Limit, Some(0), Some("codex")));
        assert!(should_notify(&s, NotifyKind::Security, Some(0), Some("codex")));

        s.notify_auto = false;
        assert!(!should_notify(&s, NotifyKind::AutoPay, Some(0), Some("codex")));
        assert!(should_notify(&s, NotifyKind::Approval, Some(0), Some("codex")));

        s.notify_muted_accounts.push(1);
        assert!(!should_notify(&s, NotifyKind::Approval, Some(1), Some("codex")));
        assert!(should_notify(&s, NotifyKind::Approval, Some(0), Some("codex")));
        // 보안 경고는 계정·AI 필터와 무관하게 항상 켜짐
        assert!(should_notify(&s, NotifyKind::Security, Some(1), Some("codex")));

        s.notify_muted_agents.push("codex".into());
        assert!(!should_notify(&s, NotifyKind::Limit, Some(0), Some("codex")));
        assert!(should_notify(&s, NotifyKind::Limit, Some(0), Some("claude-code")));
        assert!(should_notify(&s, NotifyKind::Security, Some(0), Some("codex")));
    }
}
