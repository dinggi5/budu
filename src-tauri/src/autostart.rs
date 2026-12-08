// 로그인 시 자동 시작 + 희망값 보존·복구.
//
// Session 18 에서는 "OS 로그인 아이템이 진실 원천"이었다 — 앱은 아무것도 기억하지 않고
// 켤 때 `is_enabled()` 를 물었다. 상태를 한 곳에만 두는 건 옳았지만, **그 한 곳을 우리가
// 아닌 것도 지운다**는 게 문제였다.
//
// 캐스크의 `uninstall launchctl: "Budu"` 는 삭제뿐 아니라 `brew upgrade`·`brew reinstall`
// 에서도 돈다. 즉 업데이트 한 번에 LaunchAgent 가 사라지고, 앱은 "꺼짐"만 보게 된다 —
// 사용자가 켜 뒀다는 사실은 어디에도 안 남아 있으니 되살릴 수도 없다.
//
// 그래서 희망값(settings.autostart)을 따로 적고, 시작할 때 대조한다.
//
// **되살려도 되는 근거**. 처음엔 "버전이 바뀐 실행에서만"으로
// 좁혔다. 사용자가 직접 끈 걸 앱이 다시 켜는 게 무서웠기 때문인데, 그 게이트는 필요도
// 없으면서 `brew reinstall`(같은 버전)에서 복구를 놓치는 순수한 손해였다.
//
// auto-launch 0.5.0 의 LaunchAgent 모드에서 `is_enabled()` 는 **plist 파일이 있느냐**이고
// `disable()` 은 그 파일을 지운다(`macos.rs:145,162`). 즉 파일이 사라지는 경로는 둘뿐이다:
//   ① 우리 토글(set_autostart) — 이때 희망값도 **같이** 끔으로 적는다
//   ② 패키지 관리자(캐스크 uninstall launchctl) — 희망값은 켬으로 남는다
// 그래서 "희망값이 켬인데 파일이 없다" 는 곧 ②다. 되살리는 게 맞다.
//
// macOS 시스템 설정 > 로그인 항목의 토글은 launchd 의 비활성 DB 에 기록할 뿐 남의 plist
// 파일을 지우지 않는다 → 그 경우 `is_enabled()` 는 계속 true 라 이 분기에 아예 안 들어온다.
//

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

use crate::settings::{read_settings_for_update, save_settings};

fn os_enabled(app: &AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

fn os_set(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let l = app.autolaunch();
    if enabled { l.enable() } else { l.disable() }.map_err(|e| e.to_string())
}

/// 현재 자동 시작 여부. **OS 상태를 그대로 돌려준다** — 희망값이 아니라.
/// 설정 화면의 토글은 지금 실제로 어떤지를 보여야 한다(희망값은 복구 판단에만 쓴다).
#[tauri::command]
pub(crate) fn get_autostart(app: AppHandle) -> Result<bool, String> {
    os_enabled(&app)
}

#[tauri::command]
pub(crate) fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    // 🔴 희망값을 **먼저** 적는다. reconcile 이 "희망=켬 + 파일 없음 → 되살린다" 로 도는데,
    // 순서가 반대면 이런 창이 생긴다: OS 를 껐는데 저장이 실패 → 희망값은 켬으로 남음 →
    // 다음 실행에서 방금 끈 자동 시작이 되살아난다.
    //
    // 해석 안 되는 설정 파일 위에는 안 쓴다(read_settings_for_update 주석 참고).
    let prev_autostart = crate::settings::with_settings_lock(|| {
        let mut s = read_settings_for_update()?;
        let prev = s.autostart;
        s.autostart = Some(enabled);
        let _ = save_settings(&s);
        Some(prev)
    });

    let result = os_set(&app, enabled);

    if enabled && result.is_err() {
        if let Some(prev) = prev_autostart {
            crate::settings::with_settings_lock(|| {
                if let Some(mut s) = read_settings_for_update() {
                    s.autostart = prev;
                    let _ = save_settings(&s);
                }
            });
        }
    }

    // 저장 실패 자체는 삼키고 OS 반영 결과만 올린다. 이 커맨드의 약속은 "OS 설정을 바꾼다"고,
    // 저장이 안 됐다고 Err 를 내면 프론트가 낙관적 토글을 되돌려 **실제로 바뀐 상태를
    // 안 바뀐 것처럼** 보여준다(= 화면이 거짓말을 한다).
    result
}

/// 되살릴 것인가. reconcile 의 판단만 떼어낸 순수 함수 —
/// 여기가 이 기능에서 유일하게 미묘한 부분이라 테스트로 못을 박아 둔다.
///
/// - `want`: 희망값 (None = 아직 모름 — 이 필드가 없던 시절 설정이거나 첫 실행)
/// - `os_on`: 지금 OS 로그인 아이템(plist)이 있는지
///
/// 근거는 파일 머리말 참고. 요약하면 **"희망=켬 + 파일 없음" = macOS 패키지 관리자가 지웠다**이다.
/// Windows 는 작업 관리자 비활성화도 `is_enabled() == false` 로 읽히므로 자동 복구하지 않고 OS 상태를 따른다.
#[cfg(any(target_os = "macos", test))]
fn should_restore(want: Option<bool>, os_on: bool) -> bool {
    want == Some(true) && !os_on
}

/// 시작할 때 한 번 — OS 상태와 희망값을 맞춘다.
///
/// - macOS: 희망값 "켬" + OS "꺼짐" → 되살린다 (Homebrew 업그레이드·재설치가 plist 를 지우고 간 경우)
/// - 그 외(및 Windows) → **OS 가 진실 원천**. 지금 상태를 희망값으로 채택한다
///
/// 실패는 전부 조용히 넘긴다. 자동 시작 기록 때문에 앱이 안 뜨면 그게 더 큰 손해다.
pub(crate) fn reconcile(app: &AppHandle) {
    let Ok(cur) = os_enabled(app) else {
        // OS 상태를 못 읽으면 아무것도 안 한다. 모르는 채로 희망값을 덮으면 기록이 오염된다.
        return;
    };

    // 🔴 파일이 있는데 해석이 안 되면 손대지 않는다. 여기가 **시작할 때마다** 도는
    // 읽고-쓰기 경로라, 기본값을 덮어쓰면 사용자의 한도·RPC·chain_id 가 조용히 사라진다
    // (메인넷 사용자가 테스트넷으로 돌아간다). 자동 시작 기록보다 그쪽이 훨씬 비싸다.
    crate::settings::with_settings_lock(|| {
        let Some(mut s) = read_settings_for_update() else {
            return;
        };

        #[cfg(target_os = "macos")]
        let restore = should_restore(s.autostart, cur);
        #[cfg(not(target_os = "macos"))]
        let restore = false;

        if restore {
            // 여기만이 앱이 사용자 대신 OS 설정을 바꾸는 자리다.
            if os_set(app, true).is_err() {
                // 못 켰으면 희망값을 그대로 둔다 → 다음 실행에서 다시 시도.
                return;
            }
            s.autostart = Some(true);
        } else {
            if cur && s.autostart == Some(true) {
                refresh_launch_args(app);
            }
            s.autostart = Some(cur);
        }

        let _ = save_settings(&s);
    });
}

/// 옛 빌드가 켠 자동 시작의 plist 에 `--autostart` 인자를 싣는다(macOS LaunchAgent 전용).
///
/// 인자가 없으면 로그인 때 `launched_by_autostart()` 가 false 라 큰 창이 매번 뜬다. `is_enabled()` 는 파일 유무만 봐서
/// reconcile 의 다른 갈래로는 고쳐지지 않는다. **plist 가 지금 이 실행 파일을 가리킬 때만** 다시 쓴다 — 아니면 디버그
/// 빌드를 한 번 켠 것만으로 자동 시작이 그 디버그 바이너리로 바뀐다(`enable()` 은 지금 실행 파일 경로로 쓴다).
#[cfg(target_os = "macos")]
fn refresh_launch_args(app: &AppHandle) {
    let (Some(home), Ok(exe)) = (std::env::var_os("HOME"), std::env::current_exe()) else {
        return;
    };
    let Ok(exe) = exe.canonicalize() else {
        return;
    };
    let plist = std::path::Path::new(&home)
        .join("Library/LaunchAgents")
        .join(format!("{}.plist", app.package_info().name));
    let Ok(text) = std::fs::read_to_string(&plist) else {
        return;
    };
    if needs_arg_refresh(&text, &exe.display().to_string(), crate::AUTOSTART_ARG) {
        let _ = os_set(app, true);
    }
}

#[cfg(not(target_os = "macos"))]
fn refresh_launch_args(_app: &AppHandle) {}

/// plist 를 다시 써야 하나 — 이 실행 파일을 가리키는데 자동 시작 인자가 없다 (순수 — 테스트용).
#[cfg(any(target_os = "macos", test))]
fn needs_arg_refresh(plist: &str, exe: &str, arg: &str) -> bool {
    plist.contains(&format!("<string>{exe}</string>")) && !plist.contains(&format!("<string>{arg}</string>"))
}

#[cfg(test)]
mod tests {
    use super::{needs_arg_refresh, should_restore};

    const EXE: &str = "/Applications/Budu.app/Contents/MacOS/budu";

    // 옛 plist(인자 없음) + 이 실행 파일 → 다시 쓴다. 인자가 이미 있거나 다른 실행 파일(디버그 빌드 등)이면 손대지 않는다.
    #[test]
    fn refreshes_only_own_plist_without_arg() {
        let old = format!("<array><string>{EXE}</string></array>");
        assert!(needs_arg_refresh(&old, EXE, "--autostart"));
        let new = format!("<array><string>{EXE}</string><string>--autostart</string></array>");
        assert!(!needs_arg_refresh(&new, EXE, "--autostart"));
        assert!(!needs_arg_refresh(&old, "/tmp/target/debug/budu", "--autostart"));
    }

    // 고치려던 그 버그: 켜 뒀는데 패키지 관리자가 LaunchAgent 를 지웠다 → 되살린다.
    //
    // `brew upgrade`(버전 바뀜)와 `brew reinstall`(버전 그대로)이 **같은 한 줄로** 잡히는 게
    // 요점이다. 처음엔 "버전이 바뀐 실행에서만" 되살리게 짰다가 재설치를 놓쳤다 —
    // 판단에서 버전을 빼자 두 경우가 하나가 됐다. 그래서 이 테스트도 하나면 된다.
    #[test]
    fn restores_what_package_manager_wiped() {
        assert!(should_restore(Some(true), false));
    }

    // 희망값이 "끔"이면 켜지 않는다. 우리 토글로 끈 경우가 여기다 —
    // set_autostart 가 OS 를 건드리기 **전에** 희망값을 적으므로 이 값은 믿을 수 있다.
    #[test]
    fn never_enables_what_user_did_not_want() {
        assert!(!should_restore(Some(false), false));
    }

    // 아직 모르는 상태(옛 설정 파일·첫 실행)에서는 아무것도 안 한다 — OS 상태를 채택할 뿐.
    #[test]
    fn does_nothing_when_wish_unknown() {
        assert!(!should_restore(None, false));
        assert!(!should_restore(None, true));
    }

    // 이미 켜져 있으면 할 일이 없다.
    #[test]
    fn no_op_when_already_on() {
        assert!(!should_restore(Some(true), true));
        assert!(!should_restore(Some(false), true));
    }
}
