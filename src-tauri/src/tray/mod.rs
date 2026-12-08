// 메뉴바 상주 — 트레이 아이콘 + 팝오버 창 제어.
//
// **팝오버는 옵션이고 결제 승인을 받지 않는다.** 승인은 큰 창(appwin.rs)이
// 맡는다 — 팝오버는 잔액·상태·「창 열기」·대기 요청이 있으면 「승인하러 가기」 띠만. 여기엔 보통 메뉴바
// 팝오버의 동작뿐이다(바깥을 누르면 숨는다).
//
// 설계 결정:
//   · 메뉴바 아이콘 자체가 옵션이다(설정 「메뉴바에 두기」, `settings.menubar`, 기본 켬). 끄면 트레이를
//     없애고 팝오버도 숨긴다 — 앱은 도크와 큰 창으로 쓴다.
//   · 팝오버 위치는 TrayIcon::rect() 로 직접 계산한다 → 위치 플러그인 의존성 0.

use crate::i18n::ts;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Runtime, WebviewWindow, Window,
};

mod position;
#[cfg(test)]
use position::{
    fit_height, popover_origin, target_size, tray_is_bottom, Rect4, SCREEN_MARGIN, TRAY_GAP,
    WINDOW_H, WINDOW_W,
};
use position::position_at_tray;

/// 트레이 아이콘 id — rect() 조회·아이콘 교체 때 다시 찾으려고 고정한다.
const TRAY_ID: &str = "budu";

/// blur 로 숨긴 직후 들어오는 트레이 클릭은 "닫기"로 본다. macOS 는 트레이를 누르면 창이 먼저
/// 포커스를 잃으므로, 이 유예가 없으면 열린 팝오버를 클릭해도 닫혔다 곧바로 다시 열린다.
const REOPEN_GUARD: Duration = Duration::from_millis(250);

const ICON_NORMAL: &[u8] = include_bytes!("../../icons/tray-normal.png");
const ICON_LOCKED: &[u8] = include_bytes!("../../icons/tray-locked.png");

/// 템플릿 PNG(검정+알파)를 대상 작업표시줄 밝기에 맞춰 틴트한다(Windows 다크/라이트 가시성 대응).
/// 알파 채널은 그대로 유지해 안티앨리어싱을 보존한다.
#[cfg(any(not(target_os = "macos"), test))]
pub(super) fn tint_tray_rgba(rgba: &[u8], light_surface: bool) -> Vec<u8> {
    let (r, g, b) = if light_surface {
        (0x1A, 0x1A, 0x19)
    } else {
        (0xFF, 0xFF, 0xFF)
    };
    let mut out = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        if px[3] == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            out.extend_from_slice(&[r, g, b, px[3]]);
        }
    }
    out
}

/// Windows 작업표시줄이 라이트 테마인지 레지스트리(`SystemUsesLightTheme`)에서 읽는다.
/// 읽지 못하면 Windows 기본(다크 작업표시줄 → 밝은 아이콘)으로 폴백한다.
#[cfg(target_os = "windows")]
fn taskbar_is_light() -> bool {
    use std::ffi::c_void;
    const HKEY_CURRENT_USER: *mut c_void = -2147483647i32 as isize as *mut c_void;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: *mut c_void,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut c_void,
            pcb_data: *mut u32,
        ) -> u32;
    }

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "SystemUsesLightTheme\0".encode_utf16().collect();
    let mut data: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast::<c_void>(),
            &mut size,
        )
    };
    status == 0 && data != 0
}

#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
fn taskbar_is_light() -> bool {
    false
}

/// OS 에 맞는 트레이 아이콘 이미지와 적용한 작업표시줄 밝기(Windows 전용)를 만든다.
/// macOS 는 시스템 템플릿 렌더링에 맡기고, Windows 는 작업표시줄 테마에 맞춰 밝은/어두운 실루엣으로 틴트한다.
fn tray_icon_image(bytes: &[u8]) -> tauri::Result<(Image<'static>, bool)> {
    #[cfg(target_os = "macos")]
    {
        Image::from_bytes(bytes).map(|img| (img.to_owned(), false))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let img = Image::from_bytes(bytes)?;
        let light = taskbar_is_light();
        let tinted = tint_tray_rgba(img.rgba(), light);
        Ok((Image::new_owned(tinted, img.width(), img.height()), light))
    }
}

/// Windows 사용자 지정 색 설정에서 "Windows 모드"만 바꿀 때는 창 `ThemeChanged` 가 오지 않는다.
/// 감시 스레드가 주기적으로 `SystemUsesLightTheme` 변화를 감지해 트레이 아이콘 색을 즉시 갱신한다.
/// 마지막 적용값은 `set_icon` 이 성공했을 때만 기록해 일시적 실패 시 다음 틱에서 재시도한다.
#[cfg(target_os = "windows")]
static LAST_TASKBAR_LIGHT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);

#[cfg(target_os = "windows")]
fn record_taskbar_light(light: bool) {
    LAST_TASKBAR_LIGHT.store(u8::from(light), std::sync::atomic::Ordering::Relaxed);
}

#[cfg(target_os = "windows")]
pub(crate) fn sync_theme_icon<R: Runtime>(app: &AppHandle<R>) {
    let cur = u8::from(taskbar_is_light());
    if LAST_TASKBAR_LIGHT.load(std::sync::atomic::Ordering::Relaxed) != cur {
        refresh_icon(app);
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn sync_theme_icon<R: Runtime>(_app: &AppHandle<R>) {}

/// 팝오버 런타임 상태.
#[derive(Default)]
pub(crate) struct PopoverState {
    /// blur 로 자동으로 숨긴 시각 (REOPEN_GUARD 참고).
    last_auto_hide: Mutex<Option<Instant>>,
}

/// 팝오버를 숨긴다(⌘W·「승인하러 가기」). 팝오버는 승인을 안 받으니 «닫아 둠» 같은 기록이 없다.
pub(crate) fn hide<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window("main")
        .map(|w| {
            let _ = w.set_always_on_top(false); // show 가 건 고정을 숨기기 전에 푼다
            w.hide().is_ok()
        })
        .unwrap_or(false)
}

/// 팝오버를 트레이 아래에 띄우고 포커스를 준다.
pub(crate) fn show<R: Runtime>(app: &AppHandle<R>) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    // 크기를 기본값으로 되돌려도 되는 건 **지금 사용자 눈에 없는 창**일 때뿐이다. show 는 이미
    // 보이는 창에도 불린다(트레이 메뉴 '열기' 등) — 그때
    // 창이 커지면 승인 버튼이 손 아래에서 움직인다.
    // · 최소화된 창은 macOS 에서 visible 로 잡히지만 화면엔 없다 → 되돌려도 안전(안 그러면
    //   줄어든 크기가 숨겼다 열기 전까지 고착된다).
    // · 조회 실패는 "보이는 중"으로 본다 — 틀렸을 때 손해가 작은 쪽(안 키움).
    let hidden = !win.is_visible().unwrap_or(true) || win.is_minimized().unwrap_or(false);
    position_at_tray(app, &win, hidden);
    let _ = win.unminimize();
    // 승인 대기 중인 큰 창은 «항상 위»(floating 레벨)라, 보통 레벨의 팝오버가 그 밑에 깔린다.
    // 팝오버도 같은 레벨에 두고 앞으로 올린다 — 포커스를 잃으면 어차피 숨으니 남는 부작용이 없다.
    let _ = win.set_always_on_top(true);
    let _ = win.show();
    let _ = win.set_focus();
}

/// 트레이 아이콘 좌클릭 — 열려 있으면 닫고, 닫혀 있으면 연다.
fn toggle<R: Runtime>(app: &AppHandle<R>) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };

    // 방금 blur 로 스스로 숨었다면, 그 blur 를 일으킨 게 바로 이 클릭이다 → 다시 열지 않는다.
    if let Ok(mut g) = app.state::<PopoverState>().last_auto_hide.lock() {
        if g.map(|t| t.elapsed() < REOPEN_GUARD).unwrap_or(false) {
            *g = None;
            return;
        }
        *g = None;
    }

    if win.is_visible().unwrap_or(false) {
        // 보이지만 뒤에 있으면 닫지 말고 앞으로.
        if win.is_focused().unwrap_or(false) {
            hide(app);
        } else {
            // 숨김 없이 앞으로만 올리는 경로에서도 자리를 다시 잡는다
            // (hide_unless_held 의 hold 분기와 같은 이유 — 보이는 동안은 재배치가 없다).
            position_at_tray(app, &win, false);
            let _ = win.set_focus();
        }
    } else {
        show(app);
    }
}

/// 창이 포커스를 잃었을 때 — 팝오버를 숨긴다(lib.rs 의 on_window_event 에서 호출).
/// 승인은 큰 창이 받으니 대기 요청이 있어도 붙잡아 두지 않는다 — 보통 메뉴바 팝오버처럼.
pub(crate) fn on_blur<R: Runtime>(win: &Window<R>) {
    let app = win.app_handle();
    let _ = win.set_always_on_top(false); // show 가 건 고정 — 숨는 창에 남기지 않는다
    // 실제로 숨었을 때만 재열림 가드를 건다 — hide 가 실패했는데 가드가 걸리면
    // 뒤이은 트레이 클릭이 통째로 무시돼 토글이 한 번 안 먹는다.
    if win.hide().is_ok() {
        if let Ok(mut g) = app.state::<PopoverState>().last_auto_hide.lock() {
            *g = Some(Instant::now());
        }
    }
}

/// 긴급 잠금 상태를 트레이 아이콘에 반영한다 (평상시 = 열쇠구멍 동전 / 잠김 = 자물쇠).
pub(crate) fn refresh_icon<R: Runtime>(app: &AppHandle<R>) {
    let locked = crate::lock::read_lock();
    let bytes = if locked { ICON_LOCKED } else { ICON_NORMAL };
    let Ok((icon, light)) = tray_icon_image(bytes) else {
        return;
    };
    #[cfg(not(target_os = "windows"))]
    let _ = light;
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        // macOS 는 아이콘과 템플릿 지정을 한 번에(따로 하면 한 프레임 깜빡임), Windows 는 틴트된 아이콘 적용.
        #[cfg(target_os = "macos")]
        let _ = tray.set_icon_templated(Some(icon));
        #[cfg(not(target_os = "macos"))]
        {
            if tray.set_icon(Some(icon)).is_ok() {
                #[cfg(target_os = "windows")]
                record_taskbar_light(light);
            }
        }
        let _ = tray.set_tooltip(Some(if locked {
            ts!("Budu — 긴급 잠금", "Budu — emergency lock")
        } else {
            "Budu"
        }));
    }
}

/// 우클릭 메뉴 — 언어가 바뀌면 통째로 다시 만든다(항목 핸들을 들고 있지 않아도 되게).
/// 메뉴 이벤트 핸들러는 트레이 쪽에 붙어 있고 id 는 그대로라, 바꿔 껴도 동작이 유지된다.
fn menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    // 「Budu 열기」 = 큰 창. 팝오버는 아이콘 좌클릭.
    let open_i = MenuItem::with_id(
        app,
        "open",
        ts!("Budu 열기", "Open Budu"),
        true,
        None::<&str>,
    )?;
    let quit_i = MenuItem::with_id(app, "quit", ts!("종료", "Quit"), true, None::<&str>)?;
    Menu::with_items(app, &[&open_i, &quit_i])
}

/// 언어를 바꾼 뒤 메뉴바의 글자를 새 언어로 갈아 끼운다.
/// 실패해도 조용히 넘어간다 — 메뉴 글자 하나 때문에 언어 변경 자체를 실패로 돌릴 이유가 없다.
pub(crate) fn retitle<R: Runtime>(app: &AppHandle<R>) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(m) = menu(app) {
            let _ = tray.set_menu(Some(m));
        }
    }
    refresh_icon(app); // 툴팁도 언어를 탄다
}

/// 트레이 아이콘을 만든다. 좌클릭 = 팝오버 토글, 우클릭 = 메뉴.
pub(crate) fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let menu = menu(app)?;
    let (icon, light) = tray_icon_image(ICON_NORMAL)?;
    #[cfg(not(target_os = "windows"))]
    let _ = light;
    let builder = TrayIconBuilder::with_id(TRAY_ID);
    #[cfg(target_os = "macos")]
    let builder = builder.icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.icon(icon);

    builder
        .tooltip("Budu")
        .menu(&menu)
        // 좌클릭은 팝오버 토글로 쓰므로 메뉴는 우클릭에만.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => {
                // Windows 메뉴 이벤트 핸들러 안에서 첫 WebView2 창을 동기 생성하면 교착될 수 있어 별도 스레드로 연다.
                #[cfg(target_os = "windows")]
                {
                    let handle = app.clone();
                    std::thread::spawn(move || crate::appwin::show(&handle));
                }
                #[cfg(not(target_os = "windows"))]
                crate::appwin::show(app);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle(tray.app_handle());
            }
        })
        .build(app)?;

    #[cfg(target_os = "windows")]
    record_taskbar_light(light);
    // 앱을 껐다 켜도 잠금 상태가 아이콘에 남아 있어야 한다.
    refresh_icon(app);
    Ok(())
}

/// 메뉴바 아이콘을 켜고 끈다(설정 「메뉴바에 두기」). 이미 그 상태면 아무것도 안 한다.
/// 끄면 팝오버도 숨긴다 — 아이콘 없이 떠 있는 팝오버는 닫을 길이 바깥 클릭뿐이다.
pub(crate) fn set_visible<R: Runtime>(app: &AppHandle<R>, on: bool) -> tauri::Result<()> {
    let has = app.tray_by_id(TRAY_ID).is_some();
    if on && !has {
        build(app)?;
    } else if !on && has {
        hide(app);
        let _ = app.remove_tray_by_id(TRAY_ID);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
