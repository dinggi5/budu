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
pub(crate) use edit::*;
pub(crate) use file::*;
/// 세션 자동 잠금까지 유휴 시간(분). 0 = 유휴 잠금 안 함(앱 종료·긴급 잠금 시엔 항상 잠김).
const DEFAULT_AUTO_LOCK_MINS: &str = "30";
/// 설정 화면 자동 잠금 목록(분). 0 = 잠그지 않음. 목록 밖의 옛 값은 읽을 때 `snap_lock_mins` 가 짧은 쪽으로 접는다.
pub(crate) const LOCK_CHOICES: [u64; 7] = [10, 30, 60, 240, 1440, 10080, 0];

/// 목록 밖의 자동 잠금 값을 **가장 가까운 짧은 쪽**으로(잠금이 늦어지지 않게). 0·목록 값은 그대로.
/// 10분보다 짧은 값(1~9)은 더 짧은 목록 값이 없어 그대로 둔다 — 화면이 그 값을 한 칸 더 보여 준다.
/// 숫자가 아니면 손대지 않는다(저장 검증이 따로 막는다).
fn snap_lock_mins(v: &str) -> String {
    let Ok(n) = v.trim().parse::<u64>() else {
        return v.to_string();
    };
    if n == 0 || n < 10 || LOCK_CHOICES.contains(&n) {
        return n.to_string();
    }
    let down = LOCK_CHOICES.iter().copied().filter(|&c| c != 0 && c <= n).max().unwrap_or(10);
    down.to_string()
}

/// 네트워크 하나의 한도 묶음 — 결제당·하루·자율 결제 금액. 체인마다 따로 둔다
/// (사용액·내역·화이트리스트가 이미 체인별이라, 한도만 공통이면 데브넷 연습 값이 메인넷 실돈에 그대로 걸린다).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct NetLimits {
    pub(crate) single_usdc: String,
    pub(crate) daily_usdc: String,
    pub(crate) auto_approve_usdc: String,
}

/// **chain_id 필드가 없는 설정 파일**의 serde 기본값 — `policy::FALLBACK_CHAIN_ID`(데브넷).
/// 신규 기본(`Settings::default()`, 파일 자체가 없음)과는 다른 질문이다 — «필드가 없는 옛 파일» 의 해석은
/// 언제나 데브넷이어야 한다. 언젠가 신규 기본을 메인넷으로 바꾸더라도 여기를 따라 바꾸면 앱 업데이트 한 번에
/// 옛 사용자가 조용히 실돈 체인으로 옮겨진다.
///
/// 읽기 경로(`read_settings`)는 이 값을 쓰지 않는다 — 체인은 늘 `policy::chain_id_for` 가 정한다
/// (같은 답: 필드 없음 → 테스트넷). 이 기본값이 실제로 쓰이는 곳은 **다시 저장할 목적**으로 파일을
/// 그대로 읽는 `read_settings_for_update` 다(옛 파일을 저장해도 테스트넷이 명시적으로 박히게).
fn default_chain_id() -> u64 {
    policy::FALLBACK_CHAIN_ID
}

/// 사용자 조정 가능한 한도 설정 (십진수 문자열). 권한 모델의 가드레일.
///
/// 🔴 한도 셋(single·daily·auto_approve)의 정본은 **`limits`(체인별)** 다. 평평한 세 칸은 읽을 때
/// `normalize` 가 활성 체인 값으로 채우는 **보기 칸**이다 — 결제·세션·홈은 지금처럼 평평한 칸을 읽으면 된다.
/// 평평한 칸은 파일에도 함께 쓴다(옛 빌드로 되돌려도 활성 체인 한도가 그대로 걸리게).
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Settings {
    pub(crate) single_usdc: String,
    pub(crate) daily_usdc: String,
    /// 자율 결제 한도 (USDC, 십진수). 이 금액 이하의 AI 결제 요청은 세션이 잠금 해제돼 있으면
    /// 비번 없이 자동 승인된다. "0"이면 자율 결제 꺼짐(항상 사람 비번). 옛 설정 파일엔 없어서 기본 "0".
    #[serde(default = "default_auto_approve_usdc")]
    pub(crate) auto_approve_usdc: String,
    /// 세션 자동 잠금 유휴 시간(분). "0"이면 유휴 잠금 안 함. 옛 파일 호환 위해 기본값 지정.
    #[serde(default = "default_auto_lock_mins")]
    pub(crate) auto_lock_mins: String,
    /// 잔액 조회·송금에 쓸 RPC 엔드포인트. 사용자가 프라이버시·속도 이유로 바꿀 수 있다.
    /// **빈 값 = "활성 체인의 공식 RPC를 따라간다"** (effective_rpc 가 active_chain().default_rpc 로 해석).
    /// 읽기는 chain_id 처럼 `policy::rpc_url_for` 가 정본이다 — read_settings 가 어느 갈래든
    /// 이 필드를 그 답으로 덮는다(MCP 와 같은 함수).
    /// 기본을 구체 URL 로 박아 저장하면 active_chain() 을 메인넷으로 바꿔도 옛 RPC 에 고정되는
    /// 함정이 생긴다 → 기본은 빈 값으로 둬서 체인 전환을 자동으로 따라가게 한다.
    #[serde(default)]
    pub(crate) rpc_url: String,
    /// 자리비움 자동 잠금: 창이 포커스를 잃으면(다른 앱 전환·화면 잠금) 세션을 즉시 잠근다. 기본 꺼짐.
    #[serde(default)]
    pub(crate) lock_on_blur: bool,
    /// 자율 결제 알림: 비번 없이 자동 승인된 결제를 OS 알림으로 사후 통지. 기본 켜짐
    /// (자율 = 보호자가 모르는 새 돈이 나가는 유일한 경로라, 끄는 쪽이 명시적 선택이어야 함).
    #[serde(default = "default_true")]
    pub(crate) notify_auto: bool,
    /// 자율 결제 알림에서 금액 숨기기 (프라이버시). macOS 알림은 잠금 화면에도
    /// 뜨고 화면 공유·녹화에도 잡힌다 — 켜면 제목이 금액 없이 "자율 결제"로만 나간다.
    /// 기본 꺼짐(기존 동작 보존 — 금액이 한눈에 보이는 쪽이 사후 인지엔 더 낫다).
    #[serde(default)]
    pub(crate) notify_hide_amount: bool,
    /// 자율 결제는 화이트리스트 주소만. 기본 켜짐 — 끄면 한도 이하 금액이면 목록에 없는 주소에도 비번 없이 나간다.
    /// 목록은 사용자가 직접 넣는다(자동 학습은 `auto_learn_trusted`, 기본 꺼짐).
    #[serde(default = "default_true")]
    pub(crate) auto_trusted_only: bool,
    /// 활성 클러스터 번호 — 데브넷(103) ↔ 메인넷(101) 런타임 전환. chain::active_chain() 이 이 값을 읽는다.
    /// 옛 설정엔 없어서 기본 = 테스트넷(실돈 안전). 체인별로 사용액·내역·신뢰목록 파일이 분리된다.
    #[serde(default = "default_chain_id")]
    pub(crate) chain_id: u64,
    // ── 아래 둘은 **앱이 관리하는 필드**다. 설정 화면 폼에서 오는 값이 아니라서
    //    set_settings 가 클라이언트가 보낸 값을 무시하고 디스크 값을 지킨다(preserve_managed).
    //    프론트 Settings 타입엔 이 둘이 없으므로, 안 지키면 "저장하고 닫기" 한 번에 기본값으로 덮인다.
    /// 로그인 시 자동 시작 **희망값**.
    ///
    /// OS 로그인 아이템(LaunchAgent)만 보면 "사용자가 껐다"와 "패키지 관리자가 지웠다"를 구별할
    /// 수 없다. 캐스크의 `uninstall launchctl:` 은 `brew upgrade`·`brew reinstall` 때도 돌아서
    /// plist 를 내린다 → 업데이트 한 번에 자동 시작이 조용히 꺼진다.
    /// 그래서 희망값을 여기 따로 적어 두고, 시작할 때 대조한다(autostart::reconcile).
    ///
    /// None = 아직 모름(이 필드가 없던 시절의 설정 파일) → 첫 실행에서 OS 상태를 그대로 채택한다.
    /// **기본을 false 로 두면 안 된다** — 자동 시작을 켜 둔 기존 사용자가 "꺼짐을 원했다"로
    /// 기록되고, 그 뒤 진짜로 꺼졌을 때 복구 대상에서 빠진다.
    #[serde(default)]
    pub(crate) autostart: Option<bool>,

    /// 화면 언어. `None` = 아직 안 고름 → 시스템 언어를 따라간다(i18n::init).
    ///
    /// **기본을 "ko" 로 박지 않는다** — 그러면 영어 맥에서 첫 실행이 한국어로 열리고,
    /// 사용자가 언어를 고르지도 않았는데 "골랐다"로 기록돼 시스템 언어를 영영 안 따라간다.
    /// 폼에서 오는 값이 아니라 앱 관리 필드다(set_lang 이 따로 저장 — preserve_managed).
    #[serde(default)]
    pub(crate) lang: Option<String>,

    /// 메뉴바에 아이콘을 둘까. 기본 켬 — 옛 파일(필드 없음)의 주인은 메뉴바로 써 온 사람이라
    /// 그대로 두고, 신규도 켬(잔액·작업 예산을 메뉴바에서 한눈에). 끄면 앱은 도크와 큰 창으로만 쓴다.
    /// 폼에서 오는 값이 아니라 앱 관리 필드다(set_menubar 가 따로 저장하고 그 자리에서 아이콘을 켜고 끈다).
    #[serde(default = "default_true")]
    pub(crate) menubar: bool,

    /// 체인별 한도(키 = chain_id 문자열, 예 "101"). 옛 파일엔 없다 → 읽을 때 평평한 칸의 값을
    /// **모든 체인에 복사**한다(누구의 한도도 몰래 풀리지 않게). 폼에서 오는 값이다(`limits.<id>.<칸>` 으로 합침).
    #[serde(default)]
    pub(crate) limits: BTreeMap<String, NetLimits>,

    /// 사람이 비번으로 승인한 x402 받는 주소를 화이트리스트에 저절로 넣을까. 기본 꺼짐 —
    /// 화이트리스트는 사용자가 직접 넣은 것만. 이미 학습된 주소는 그대로 남는다.
    #[serde(default)]
    pub(crate) auto_learn_trusted: bool,

    /// 화면 모드 — "light"·"dark", 그 밖(없음 포함) = 시스템을 따른다. 앱 관리 필드다(set_theme 이 따로 저장하고
    /// 그 자리에서 모든 창에 적용 — preserve_managed). 웹뷰의 prefers-color-scheme 이 앱 모양을 따라가서 CSS 는 그대로다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) theme: Option<String>,

    /// 회사 신원(도메인 증명 — `identity.rs`). 앱 관리 필드다(set_identity 가 따로 저장 — preserve_managed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) org: Option<crate::identity::OrgId>,
}

fn default_true() -> bool {
    true
}

fn default_auto_approve_usdc() -> String {
    DEFAULT_AUTO_APPROVE_USDC.to_string()
}

fn default_auto_lock_mins() -> String {
    DEFAULT_AUTO_LOCK_MINS.to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            single_usdc: DEFAULT_SINGLE_USDC.into(),
            daily_usdc: DEFAULT_DAILY_USDC.into(),
            auto_approve_usdc: DEFAULT_AUTO_APPROVE_USDC.into(),
            auto_lock_mins: DEFAULT_AUTO_LOCK_MINS.into(),
            rpc_url: String::new(), // 빈 값 = 활성 체인 공식 RPC 따라감 (effective_rpc 가 해석)
            lock_on_blur: false,
            notify_auto: true,
            notify_hide_amount: false,
            auto_trusted_only: true,
            // 신규 기본 = 메인넷(`policy::NEW_INSTALL_CHAIN_ID`). 내려받는 사람은 쓰려고 받는다.
            // 옛 파일(필드 없음)은 default_chain_id 가, 깨진 파일과 «설정 파일만 없는 기존 지갑» 은
            // conservative() 가 따로 맡는다 — 여기는 **진짜 신규**(지갑도 설정도 없는 첫 실행)만.
            chain_id: policy::NEW_INSTALL_CHAIN_ID, // 메인넷 (policy.rs 주석)
            autostart: None,    // 아직 모름 → 첫 실행에서 OS 상태를 채택
            lang: None,         // 아직 안 고름 → 시스템 언어
            menubar: true,      // 필드 doc 참고
            limits: BTreeMap::new(), // normalize 가 평평한 칸으로 체인마다 채운다
            auto_learn_trusted: false,
            theme: None, // 시스템을 따른다
            org: None,
        }
    }
}

impl Settings {
    /// 기존 사용자를 대신할 보수적 기본값 — 체인만 테스트넷.
    ///
    /// 신규 기본(`default()`)과 보수적 폴백을 갈라 둔다 — 신규 기본이 언젠가 메인넷이 돼도 «기본값으로 접는»
    /// 경로가 기존 사용자를 실돈 체인으로 옮기지 않게. **진짜 신규**(지갑도 설정도 없음)만 default() 를 받고,
    /// 아래 두 경우는 이걸 받는다 —
    /// ① 설정 파일이 **있는데 못 읽는** 경우(깨짐·권한): 표시·동작용 폴백. 저장은
    ///    read_settings_for_update 가 막는다.
    /// ② 설정 파일은 없는데 **지갑 파일이 있는** 경우(옛 설치는 저장 버튼을
    ///    눌러야만 settings.json 이 생겼다): 테스트넷 시절 사용자다 — 이 경우는
    ///    reconcile 이 이 값을 저장해 테스트넷을 명시적으로 못박는다.
    /// 한도 둘을 「모름」으로 — 결제 쪽 `limits::parse_limit_*` 가 이 값을 보면 막는다.
    fn with_limits_unknown(mut self) -> Self {
        for slot in [
            &mut self.single_usdc,
            &mut self.daily_usdc,
        ] {
            *slot = crate::limits::LIMIT_UNKNOWN.into();
        }
        self.limits.clear(); // normalize 가 「모름」을 체인마다 복사한다
        self
    }

    /// 지금 평평한 칸의 한도 셋.
    fn flat_limits(&self) -> NetLimits {
        NetLimits {
            single_usdc: self.single_usdc.clone(),
            daily_usdc: self.daily_usdc.clone(),
            auto_approve_usdc: self.auto_approve_usdc.clone(),
        }
    }

    /// 읽은 뒤 한 번 — ① 체인별 한도에 빠진 체인은 평평한 칸 값으로 채운다(옛 파일 = 두 네트워크에 복사)
    /// ② 평평한 칸을 **활성 체인** 값으로 맞춘다 ③ 자동 잠금을 목록으로 접는다.
    /// 모르는 키(지원 안 하는 체인)는 남겨 둔다 — 지우면 그 체인을 아는 다른 빌드의 한도가 사라진다.
    pub(crate) fn normalize(mut self) -> Self {
        let flat = self.flat_limits();
        for id in policy::SUPPORTED_CHAIN_IDS {
            self.limits.entry(id.to_string()).or_insert_with(|| flat.clone());
        }
        if let Some(l) = self.limits.get(&self.chain_id.to_string()).cloned() {
            self.single_usdc = l.single_usdc;
            self.daily_usdc = l.daily_usdc;
            self.auto_approve_usdc = l.auto_approve_usdc;
        }
        self.auto_lock_mins = snap_lock_mins(&self.auto_lock_mins);
        self
    }

    fn conservative() -> Self {
        Settings {
            chain_id: policy::FALLBACK_CHAIN_ID,
            ..Settings::default()
        }
    }
}

/// 에러·로그 문자열의 URL 을 `[RPC]` 로 가린다 — 정본은 `policy::redact_urls`(MCP·CLI 와 같은 함수).
pub(crate) use crate::policy::redact_urls;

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
}

/// 메뉴바 아이콘을 켜고 끈다. 저장이 먼저, 그다음 아이콘 — 저장에 실패하면 아이콘도 안 바꾼다
/// (다음 실행에 되돌아가면 사람은 자기가 뭘 잘못했는지 알 수 없다, set_lang 과 같은 이유).
#[tauri::command]
pub(crate) fn set_menubar(app: tauri::AppHandle, on: bool) -> Result<(), String> {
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
}

#[cfg(test)]
mod tests;
