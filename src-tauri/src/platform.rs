// 앱 셸의 OS 별 분기 — 단일 인스턴스 재열기(Windows), Dock 재열기(macOS), 폴더 잠금 시점.

use std::time::Duration;

use crate::store;

const APP_LOCK_WAIT: Duration = Duration::from_secs(8);

/// 같은 데이터 폴더를 쓰는 앱을 하나로 제한한다. 이미 다른 프로세스가 쥐고 있으면 false.
fn acquire_app_lock() -> bool {
    match store::hold_app_lock(APP_LOCK_WAIT) {
        store::AppLock::Busy => {
            eprintln!("[budu] 같은 지갑 폴더를 쓰는 Budu 가 이미 떠 있습니다 — 이 실행은 끝냅니다");
            false
        }
        store::AppLock::Unavailable => {
            eprintln!("[budu] 지갑 폴더 잠금을 못 잡았습니다 — 결제는 막힌 채로 뜹니다");
            true
        }
        store::AppLock::Held => true,
    }
}

/// 빌더 생성 전 잠금 획득 — Windows 는 `tauri-plugin-single-instance` 가 먼저 실행돼야
/// 트레이 숨김 상태에서 재실행 시 기존 창을 즉시 깨울 수 있으므로 setup 단계로 미룬다.
#[cfg(not(target_os = "windows"))]
pub(crate) fn acquire_app_lock_early() -> bool {
    acquire_app_lock()
}

#[cfg(target_os = "windows")]
pub(crate) fn acquire_app_lock_early() -> bool {
    true
}

/// Windows 전용: 단일 인스턴스 플러그인 확인 뒤 실제 기본 인스턴스에서만 폴더 잠금을 쥔다.
#[cfg(target_os = "windows")]
pub(crate) fn acquire_app_lock_in_setup(app: &tauri::AppHandle) {
    if !acquire_app_lock() {
        tauri_plugin_single_instance::destroy(app);
        std::process::exit(0);
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn acquire_app_lock_in_setup(_app: &tauri::AppHandle) {}

/// 두 번째 실행 인자에 `--autostart` 가 없으면 사용자가 직접 연 것이므로 숨은 큰 창을 띄운다.
#[cfg(any(target_os = "windows", test))]
fn should_show_on_relaunch(argv: &[String]) -> bool {
    !argv.iter().any(|a| a == crate::AUTOSTART_ARG)
}

/// Windows 단일 인스턴스 플러그인 등록 — 트레이 숨김 뒤 앱을 다시 켜면 기존 큰 창을 앞으로 띄운다.
/// `WM_COPYDATA` 콜백은 메인 스레드 안에서 실행되므로, 첫 창 생성 시 WebView2 교착을 피하기 위해
/// 별도 스레드에서 `appwin::show` 를 호출한다.
#[cfg(target_os = "windows")]
pub(crate) fn attach_single_instance(
    builder: tauri::Builder<tauri::Wry>,
) -> tauri::Builder<tauri::Wry> {
    builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
        if should_show_on_relaunch(&argv) || crate::wallet::needs_setup() {
            let handle = app.clone();
            std::thread::spawn(move || crate::appwin::show(&handle));
        }
    }))
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn attach_single_instance(
    builder: tauri::Builder<tauri::Wry>,
) -> tauri::Builder<tauri::Wry> {
    builder
}

/// 런 루프 플랫폼 이벤트 — macOS 는 Dock 아이콘 클릭(`RunEvent::Reopen`)으로 숨겨진 큰 창을 복원한다.
pub(crate) fn on_run_event(app: &tauri::AppHandle, event: &tauri::RunEvent) {
    #[cfg(target_os = "macos")]
    if let tauri::RunEvent::Reopen { .. } = event {
        crate::appwin::show(app);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, event);
}

#[cfg(test)]
mod tests {
    use super::should_show_on_relaunch;

    #[test]
    fn relaunch_shows_window_for_user_launch_and_skips_autostart() {
        assert!(should_show_on_relaunch(&["budu.exe".into()]));
        assert!(should_show_on_relaunch(&[]));
        assert!(!should_show_on_relaunch(&[
            "budu.exe".into(),
            "--autostart".into()
        ]));
    }
}
