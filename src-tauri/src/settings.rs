// 사용자 설정 (Session 7~) — 한도·자율 결제·RPC·잠금 동작. ~/.budu/settings.json 영속화.

use crate::i18n::ts;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::chain::{active_chain, chain_by_id};
use crate::limits::parse_usdc_nonneg;
use crate::policy::{self, SettingsFile};
use crate::store::{budu_dir, write_json};

/// 한도 기본값 (사용자가 설정 화면에서 조정 가능). 권한 모델의 가드레일. 정본은 `policy`(MCP 가 같은 값을 보여 준다).
/// 신규 기본 체인은 메인넷이라 이 값이 곧 **첫 사용자의 실돈 한도**다 — USDC 5/20 은 «AI 소액 결제 가드레일» 로 적정하다.
/// 자율 결제 기본 0 = 꺼짐 = 항상 사람 비번 승인 — 보호자가 설정에서 켜야만 작동한다.
use crate::policy::{DEFAULT_AUTO_APPROVE_USDC, DEFAULT_DAILY_USDC, DEFAULT_SINGLE_USDC};

mod edit;
mod file;
mod model;
pub(crate) use edit::*;
pub(crate) use file::*;
pub(crate) use model::{NetLimits, Settings};
#[cfg(test)]
use model::snap_lock_mins;

/// 에러·로그 문자열의 URL 을 `[RPC]` 로 가린다 — 정본은 `policy::redact_urls`(MCP·CLI 와 같은 함수).
pub(crate) use crate::policy::redact_urls;

/// 설정 파일 읽기-수정-쓰기 직렬화 잠금(비동기 금고 명령과 동기 설정 저장 간 덮어쓰기 경합 방지).
static SETTINGS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn with_settings_lock<T>(f: impl FnOnce() -> T) -> T {
    let _g = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    f()
}

/// 현재 한도 설정을 돌려준다 (없으면 기본값).
#[tauri::command]
pub(crate) fn get_settings() -> Settings {
    read_settings()
}

/// 설정 파일이 **있는데 못 읽고 있는가**. `read_settings` 는 그때 한도·옵션을 보수적
/// 기본값으로 조용히 접는다 — 사용자가 고른 값이 아니므로 화면에 알려야 한다(실물 하네스에서
/// 필드 하나 빠진 파일로 발견). 체인과 RPC 는 그 폴백을 타지 않는다(`policy::chain_id_for`·
/// `rpc_url_for` 가 그 두 필드만 따로 읽어 화면·송금·MCP 가 같은 값을 본다) — 그래서 배너 문구는
/// 「체인·RPC 는 화면에 보이는 대로」 다. 동작은 안 바꾼다 — 알림만. 판정은
/// `read_settings_for_update` 와 같다: 파일 없음은 정상(false), 깨짐·권한·홈 못 정함이 true.
/// 저장이 막히는 조건과 같은 하나의 술어라 문구도 같은 상황을 가리킨다.
#[tauri::command]
pub(crate) fn settings_file_broken() -> bool {
    read_settings_for_update().is_none()
}

/// 화면 언어를 고른다. 앱 관리 필드라 "저장하고 닫기"와 무관하게 즉시 적용된다.
///
/// 저장에 실패하면 전역 언어도 **안 바꾼다** — 화면만 영어로 바뀌고 다음 실행에 한국어로
/// 돌아오면, 사용자는 자기가 뭘 잘못했는지 알 수 없다. 실패는 실패로 보이는 쪽이 낫다.
#[tauri::command]
pub(crate) fn set_lang(app: tauri::AppHandle, lang: String) -> Result<(), String> {
    with_settings_lock(|| {
        let parsed = crate::i18n::parse(&lang);
        let mut s = read_settings_for_update().ok_or_else(|| {
            ts!(
                "설정 파일을 읽지 못해서 저장하지 않았습니다",
                "Couldn't read the settings file, so nothing was saved."
            )
            .to_string()
        })?;
        s.lang = Some(crate::i18n::code(parsed).to_string());
        save_settings(&s)?;
        crate::i18n::set(parsed);
        // 트레이 메뉴는 앱이 시작할 때 만들어져 있다 — 새 언어로 다시 붙인다.
        crate::tray::retitle(&app);
        Ok(())
    })
}

/// 메뉴바 아이콘을 켜고 끈다. 저장이 먼저, 그다음 아이콘 — 저장에 실패하면 아이콘도 안 바꾼다
/// (다음 실행에 되돌아가면 사람은 자기가 뭘 잘못했는지 알 수 없다, set_lang 과 같은 이유).
#[tauri::command]
pub(crate) fn set_menubar(app: tauri::AppHandle, on: bool) -> Result<(), String> {
    with_settings_lock(|| {
        let mut s = read_settings_for_update().ok_or_else(|| {
            ts!(
                "설정 파일을 읽지 못해서 저장하지 않았습니다",
                "Couldn't read the settings file, so nothing was saved."
            )
            .to_string()
        })?;
        let before = s.menubar;
        s.menubar = on;
        save_settings(&s)?;
        // 아이콘을 못 바꿨으면 저장도 되돌린다 — 화면은 실패를 보이는데 다음 실행에 바뀐 값이 살아나면 안 된다.
        if let Err(e) = crate::tray::set_visible(&app, on) {
            s.menubar = before;
            let _ = save_settings(&s);
            return Err(e.to_string());
        }
        Ok(())
    })
}

/// 저장된 화면 모드 → 창 모양. None = 시스템을 따른다(모르는 값도).
fn theme_of(s: &Settings) -> Option<tauri::Theme> {
    match s.theme.as_deref() {
        Some("light") => Some(tauri::Theme::Light),
        Some("dark") => Some(tauri::Theme::Dark),
        _ => None,
    }
}

/// 시작할 때 저장된 화면 모드를 앱 전체(지금·나중에 뜨는 창 모두)에 건다.
pub(crate) fn apply_theme(app: &tauri::AppHandle) {
    app.set_theme(theme_of(&read_settings()));
}

/// 화면 모드를 바꾼다("system"·"light"·"dark"). 저장이 먼저, 그다음 적용 — set_menubar 와 같은 이유.
#[tauri::command]
pub(crate) fn set_theme(app: tauri::AppHandle, theme: String) -> Result<(), String> {
    with_settings_lock(|| {
        let value = match theme.as_str() {
            "light" | "dark" => Some(theme),
            "system" => None,
            _ => return Err(ts!("알 수 없는 화면 모드입니다", "Unknown appearance").into()),
        };
        let mut s = read_settings_for_update().ok_or_else(|| {
            ts!(
                "설정 파일을 읽지 못해서 저장하지 않았습니다",
                "Couldn't read the settings file, so nothing was saved."
            )
            .to_string()
        })?;
        s.theme = value;
        save_settings(&s)?;
        app.set_theme(theme_of(&s));
        Ok(())
    })
}

/// 화면 모드("system"·"light"·"dark") — 설정 화면이 처음 그릴 때 묻는다.
#[tauri::command]
pub(crate) fn get_theme() -> String {
    match theme_of(&read_settings()) {
        Some(tauri::Theme::Light) => "light",
        Some(tauri::Theme::Dark) => "dark",
        _ => "system",
    }
    .to_string()
}

/// 메뉴바 아이콘을 두는가 — 설정 화면의 토글이 처음 그릴 때 묻는다.
#[tauri::command]
pub(crate) fn get_menubar() -> bool {
    read_settings().menubar
}

/// 프라이버시 모드(잔액·금액 가리기)를 켜고 끈다 — 홈 눈 아이콘·설정 보안 토글이 즉시 저장한다.
#[tauri::command]
pub(crate) fn set_hide_balances(on: bool) -> Result<(), String> {
    with_settings_lock(|| {
        let mut s = read_settings_for_update().ok_or_else(|| {
            ts!(
                "설정 파일을 읽지 못해서 저장하지 않았습니다",
                "Couldn't read the settings file, so nothing was saved."
            )
            .to_string()
        })?;
        s.hide_balances = on;
        save_settings(&s)
    })
}

/// 앱 실행 시 자동 업데이트 확인 여부(기본 켜짐, 깨진 설정 파일 시 닫힌 쪽 false).
#[tauri::command]
pub(crate) fn get_auto_check_update() -> bool {
    read_settings().auto_check_update
}

/// 앱 실행 시 자동 업데이트 확인 토글 — 설정 «정보» 탭에서 즉시 저장한다.
#[tauri::command]
pub(crate) fn set_auto_check_update(on: bool) -> Result<(), String> {
    with_settings_lock(|| {
        let mut s = read_settings_for_update().ok_or_else(|| {
            ts!(
                "설정 파일을 읽지 못해서 저장하지 않았습니다",
                "Couldn't read the settings file, so nothing was saved."
            )
            .to_string()
        })?;
        s.auto_check_update = on;
        save_settings(&s)
    })
}

/// 비즈니스 모드를 활성화해 `~/.budu/settings.json` 에 영구 저장한다(한 번 켜면 유지).
#[tauri::command]
pub(crate) fn enable_business_mode() -> Result<(), String> {
    with_settings_lock(|| {
        let mut s = read_settings_for_update().ok_or_else(|| {
            ts!(
                "설정 파일을 읽지 못해서 저장하지 않았습니다",
                "Couldn't read the settings file, so nothing was saved."
            )
            .to_string()
        })?;
        if !s.business_mode {
            s.business_mode = true;
            save_settings(&s)?;
        }
        Ok(())
    })
}

/// 금고 연결 시 비즈니스 모드 플래그를 함께 굳힌다(직렬화 잠금 아래 수행, 실패해도 주 동작은 막지 않음).
pub(crate) fn mark_business_mode_on() {
    let _ = enable_business_mode();
}

/// 현재 화면 언어 코드("ko"/"en"). 프론트가 첫 화면을 그리기 전에 물어본다 —
/// 설정에 값이 없으면 i18n::init 이 시작할 때 정한 **시스템 언어**가 나온다.
#[tauri::command]
pub(crate) fn get_lang() -> String {
    crate::i18n::code(crate::i18n::lang()).to_string()
}

/// 설정 화면의 저장 — **이 창에서 바꾼 칸만** 지금 저장된 값 위에 얹는다.
///
/// 창이 둘이면 두 설정 화면이 같은 파일을 고친다. 폼 전체를 보내면(예전 `set_settings`) 손대지 않은 칸이
/// 그 창이 열릴 때의 옛 값으로 되돌아갔다 — 다른 창에서 끈 자율 결제가 되살아나는 식. 프론트에서 읽고 합쳐
/// 보내는 것도 안 된다(두 창이 같은 옛 값을 읽은 뒤 차례로 쓰면 같은 일이 난다). 합치기를 **여기 한 곳**에서
/// 하면 동기 커맨드라 메인 스레드에서 한 줄로 선다.
///
/// `base_chain_id` = 폼을 채울 때의 체인. 네트워크 칸을 안 바꿨는데 그 사이 다른 창이 체인을 바꿨으면 거절한다 —
/// 테스트넷을 보며 고친 한도가 메인넷에 조용히 얹히면 안 된다(메인넷 경고도 못 봤다).
/// 파일을 못 읽는 상태(깨짐)면 예전처럼 폼 전체를 쓴다 — 그게 깨진 설정을 푸는 길이다.
#[tauri::command]
pub(crate) fn save_settings_edit(
    form: Settings,
    changed: Vec<String>,
    base_chain_id: u64,
) -> Result<(), String> {
    with_settings_lock(|| {
        // 파일을 못 읽는 상태(깨짐)면 예전처럼 폼 전체를 쓴다 — 그게 깨진 설정을 푸는 길이다.
        let merged = match read_settings_for_update() {
            Some(cur) => merge_edit(&cur, &form, &changed, base_chain_id)?,
            None => form,
        };
        // 설정 보호 — 한도·자율 결제·화이트리스트 칸이 바뀌면 다시 서명한다(잠긴 채면 방향과 무관하게 잠금부터).
        let next = merged.clone().normalize();
        let change = crate::seal_store::Change::begin(
            |v| {
                v.limits = crate::seal_store::to_seal_limits(&next.limits);
                v.auto_trusted_only = next.auto_trusted_only;
                v.auto_learn_trusted = next.auto_learn_trusted;
            },
            None,
        )?;
        set_settings(merged)?;
        change.done();
        Ok(())
    })
}

/// 홈 드롭다운의 빠른 네트워크 전환 — 디스크의 현재 설정을 정상으로 읽었을 때만 `chain_id`·`rpc_url` 두 칸만 바꾼다.
/// 설정 파일이 깨졌으면 기본값으로 덮어쓰지 않고 거절한다(복구는 설정 화면에서 명시적 저장으로만).
#[tauri::command]
pub(crate) fn switch_chain(chain_id: u64, rpc_url: String) -> Result<(), String> {
    with_settings_lock(|| {
        let mut cur = read_settings_for_update().ok_or_else(|| {
            ts!(
                "설정 파일을 읽을 수 없어 네트워크를 전환하지 못했습니다. 설정 화면에서 확인해 주십시오.",
                "Couldn't read your settings file to switch networks. Please check Settings."
            )
            .to_string()
        })?;
        cur.chain_id = chain_id;
        cur.rpc_url = rpc_url;
        set_settings(cur)
    })
}

#[cfg(test)]
mod tests;
