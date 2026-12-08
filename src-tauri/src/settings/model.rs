// 설정 데이터 모델 — Settings·NetLimits 구조체, 기본값, 정규화.

use super::*;

/// 세션 자동 잠금까지 유휴 시간(분). 0 = 유휴 잠금 안 함(앱 종료·긴급 잠금 시엔 항상 잠김).
const DEFAULT_AUTO_LOCK_MINS: &str = "30";
/// 설정 화면 자동 잠금 목록(분). 0 = 잠그지 않음. 목록 밖의 옛 값은 읽을 때 `snap_lock_mins` 가 짧은 쪽으로 접는다.
pub(crate) const LOCK_CHOICES: [u64; 7] = [10, 30, 60, 240, 1440, 10080, 0];

/// 목록 밖의 자동 잠금 값을 **가장 가까운 짧은 쪽**으로(잠금이 늦어지지 않게). 0·목록 값은 그대로.
/// 10분보다 짧은 값(1~9)은 더 짧은 목록 값이 없어 그대로 둔다 — 화면이 그 값을 한 칸 더 보여 준다.
/// 숫자가 아니면 손대지 않는다(저장 검증이 따로 막는다).
pub(super) fn snap_lock_mins(v: &str) -> String {
    let Ok(n) = v.trim().parse::<u64>() else {
        return v.to_string();
    };
    if n == 0 || n < 10 || LOCK_CHOICES.contains(&n) {
        return n.to_string();
    }
    let down = LOCK_CHOICES
        .iter()
        .copied()
        .filter(|&c| c != 0 && c <= n)
        .max()
        .unwrap_or(10);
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
    /// 승인 요청 알림: AI가 사람 승인이 필요한 결제를 요청할 때 OS 알림으로 알린다. 기본 켜짐.
    #[serde(default = "default_true")]
    pub(crate) notify_approval: bool,
    /// 한도·예산 경고 알림: AI 예산·한도 밖이라 막힌 결제를 OS 알림으로 알린다. 기본 켜짐.
    #[serde(default = "default_true")]
    pub(crate) notify_limit: bool,
    /// 알림에서 금액 숨기기 (프라이버시). macOS 알림은 잠금 화면에도
    /// 뜨고 화면 공유·녹화에도 잡힌다 — 켜면 제목이 금액 없이 "자율 결제"로만 나간다.
    /// 기본 꺼짐(기존 동작 보존 — 금액이 한눈에 보이는 쪽이 사후 인지엔 더 낫다).
    #[serde(default)]
    pub(crate) notify_hide_amount: bool,
    /// 알림을 끈 계정 인덱스 목록(보안 경고는 제외 — 항상 알림).
    #[serde(default)]
    pub(crate) notify_muted_accounts: Vec<u32>,
    /// 알림을 끈 AI 에이전트 ID 목록(보안 경고는 제외 — 항상 알림).
    #[serde(default)]
    pub(crate) notify_muted_agents: Vec<String>,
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

    /// 표시 통화 — "OFF"·"KRW"·"USD", 없음(모르는 값 포함) = 꺼짐(OFF) (`rates::currency_of`). 홈의 «≈ ₩…» 보조 표시에만
    /// 쓰이고 결제·한도와 무관하다. 앱 관리 필드다(set_display_currency 가 따로 저장 — preserve_managed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) display_currency: Option<String>,

    /// 화면 모드 — "light"·"dark", 그 밖(없음 포함) = 시스템을 따른다. 앱 관리 필드다(set_theme 이 따로 저장하고
    /// 그 자리에서 모든 창에 적용 — preserve_managed). 웹뷰의 prefers-color-scheme 이 앱 모양을 따라가서 CSS 는 그대로다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) theme: Option<String>,

    /// 회사 신원(도메인 증명 — `identity.rs`). 앱 관리 필드다(set_identity 가 따로 저장 — preserve_managed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) org: Option<crate::identity::OrgId>,

    /// 프라이버시 모드 — 홈 잔액·결제 금액을 `••••` 로 가린다(승인·송금 확인 창은 항상 실금액 표시).
    /// 앱 관리 필드다(set_hide_balances 가 즉시 저장 — 홈 눈 아이콘·설정 보안 토글과 실시간 연동).
    #[serde(default)]
    pub(crate) hide_balances: bool,

    /// 우선순위 수수료 단계 — "off"(없음) · "normal"(보통) · "fast"(빠름). 사람이 보내는 송금(SOL·USDC)에만 붙는다(`send/priority.rs`).
    /// 옛 파일엔 없다 → "off"(지금까지와 같은 수수료). 모르는 값도 `normalize` 가 "off" 로 접는다(더 내지 않는 쪽).
    /// 폼에서 오는 값이다. 설정 보호(서명) 대상은 아니다 — 더 내는 돈이 코드 상수로 묶여 있고 보내기 시트가 매번 보여 준다.
    #[serde(default = "default_priority_fee")]
    pub(crate) priority_fee: String,

    /// 앱 실행 시 자동으로 업데이트를 확인할지(기본 켜짐, 오프라인·폐쇄망에서 끌 수 있음).
    /// 앱 관리 필드다(set_auto_check_update 가 즉시 저장 — preserve_managed).
    #[serde(default = "default_true")]
    pub(crate) auto_check_update: bool,

    /// 비즈니스 모드 활성화 여부 — 한 번 켜면 재설치·빌드 전환·체인 전환 뒤에도 유지된다.
    /// 앱 관리 필드다(enable_business_mode 가 즉시 저장 — preserve_managed).
    #[serde(default)]
    pub(crate) business_mode: bool,

    /// 비즈니스 데이터 암호화 첨부 설정(SHA-256 / X25519 공개키 — `biz_privacy.rs`).
    /// 앱 관리 필드다(set_biz_privacy 가 즉시 저장 — preserve_managed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) biz_privacy: Option<crate::biz_privacy::BizPrivacyConfig>,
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

fn default_priority_fee() -> String {
    "off".into()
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
            notify_approval: true,
            notify_limit: true,
            notify_hide_amount: false,
            notify_muted_accounts: Vec::new(),
            notify_muted_agents: Vec::new(),
            auto_trusted_only: true,
            // 신규 기본 = 메인넷(`policy::NEW_INSTALL_CHAIN_ID`). 내려받는 사람은 쓰려고 받는다.
            // 옛 파일(필드 없음)은 default_chain_id 가, 깨진 파일과 «설정 파일만 없는 기존 지갑» 은
            // conservative() 가 따로 맡는다 — 여기는 **진짜 신규**(지갑도 설정도 없는 첫 실행)만.
            chain_id: policy::NEW_INSTALL_CHAIN_ID, // 메인넷 (policy.rs 주석)
            autostart: None,                        // 아직 모름 → 첫 실행에서 OS 상태를 채택
            lang: None,                             // 아직 안 고름 → 시스템 언어
            menubar: true,                          // 필드 doc 참고
            limits: BTreeMap::new(),                // normalize 가 평평한 칸으로 체인마다 채운다
            auto_learn_trusted: false,
            display_currency: None, // 기본 꺼짐(OFF)
            theme: None, // 시스템을 따른다
            org: None,
            hide_balances: false,
            priority_fee: default_priority_fee(),
            auto_check_update: true,
            business_mode: false,
            biz_privacy: None,
        }
    }
}

impl Settings {
    /// 한도 둘을 「모름」으로 — 결제 쪽 `limits::parse_limit_*` 가 이 값을 보면 막는다.
    pub(super) fn with_limits_unknown(mut self) -> Self {
        for slot in [&mut self.single_usdc, &mut self.daily_usdc] {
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
    /// ② 평평한 칸을 **활성 체인** 값으로 맞춘다 ③ 자동 잠금을 목록으로 접는다 ④ 모르는 우선순위 수수료 단계는 «없음» 으로.
    /// 모르는 키(지원 안 하는 체인)는 남겨 둔다 — 지우면 그 체인을 아는 다른 빌드의 한도가 사라진다.
    pub(crate) fn normalize(mut self) -> Self {
        let flat = self.flat_limits();
        for id in policy::SUPPORTED_CHAIN_IDS {
            self.limits
                .entry(id.to_string())
                .or_insert_with(|| flat.clone());
        }
        if let Some(l) = self.limits.get(&self.chain_id.to_string()).cloned() {
            self.single_usdc = l.single_usdc;
            self.daily_usdc = l.daily_usdc;
            self.auto_approve_usdc = l.auto_approve_usdc;
        }
        self.auto_lock_mins = snap_lock_mins(&self.auto_lock_mins);
        if crate::send::Priority::parse(&self.priority_fee).is_none() {
            self.priority_fee = default_priority_fee();
        }
        self
    }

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
    pub(super) fn conservative() -> Self {
        Settings {
            chain_id: policy::FALLBACK_CHAIN_ID,
            ..Settings::default()
        }
    }
}
