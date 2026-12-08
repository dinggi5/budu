// settings.json 읽기·쓰기 — 깨진 파일 살리기, 새 설치 고정, 지금 쓰는 RPC.

use super::*;

/// 지갑 파일이 이미 있는가 — settings.json 이 없거나 필드가 비었을 때 "진짜 신규 설치"와
/// "기존 사용자"를 가른다. 암호화본(wallet.enc)만 본다 — 옛 평문(wallet.json)은 1.3.1 부터 지갑으로 치지 않는다.
/// (언어 기본값도 같은 질문을 쓴다 — i18n::init)
pub(crate) fn wallet_exists() -> bool {
    budu_dir()
        .map(|d| policy::wallet_exists_in(&d))
        .unwrap_or(false)
}

fn settings_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("settings.json"))
}

/// settings.json 을 세 갈래(없음/못 읽음/본문)로 읽는다. 홈을 못 정하면 「못 읽음」.
fn settings_file() -> SettingsFile {
    settings_path()
        .map(|p| SettingsFile::read(&p))
        .unwrap_or(SettingsFile::Unreadable)
}

/// 설정을 읽는다. 파일이 **없으면** 기본값(신규 = 데브넷), 있는데 **못 읽으면** 보수적
/// 기본값(데브넷). 판단만 떼어낸 `settings_for_read` 에 이유와 테스트가 있다.
pub(crate) fn read_settings() -> Settings {
    settings_for_read(&settings_file(), wallet_exists())
}

/// `read_settings` 의 판단만 떼어낸 순수 함수 (IO 없이 테스트하려고).
/// 없음 + 지갑 없음 = 진짜 신규 → 신규 기본(`NEW_INSTALL_CHAIN_ID`). 없음 + 지갑 있음 = 설정 파일이 없던 시절의 기존
/// 사용자 → 테스트넷 보수. 못 읽음·해석 안 됨 → 보수적 기본값.
///
/// 🔴 **체인만은 어느 갈래든 `policy::chain_id_for` 가 정한다** — chain.rs 의 `selected_chain_id`
/// (돈이 나가는 쪽)가 같은 파일을 읽는 바로 그 함수다. 정상 파일이면 Settings 가 읽은 값과 같고
/// (같은 필드를 같은 규칙으로 읽는다), 다른 필드 하나가 깨져 Settings 로는 못 읽는 파일이면 chain_id
/// 만은 그대로 살린다. 실물 하네스에서 두 판정이 갈려 **화면은 「연습용 Base Sepolia」인데
/// 송금은 메인넷 실돈**이었던 것을 그때는 클로저로 이어 붙였고, 그 뒤 판정 자체를 하나로 합쳤다
/// — 갈릴 길이 코드에 없다.
pub(super) fn settings_for_read(file: &SettingsFile, wallet_exists: bool) -> Settings {
    let mut s = match file {
        SettingsFile::Missing if !wallet_exists => Settings::default(),
        SettingsFile::Missing => Settings::conservative(),
        // 있는데 못 읽음 — 사용자가 정한 한도를 모른다. 보수 기본(20)으로 채우면 낮춰 둔 한도가 **올라간다**.
        // 표시 통화도 꺼짐으로 닫아, 깨진 설정 때문에 의도치 않은 시세 요청이 나가지 않게 한다.
        SettingsFile::Unreadable => {
            let mut s = Settings::conservative().with_limits_unknown();
            s.display_currency = Some("OFF".into());
            s.auto_check_update = false;
            s
        }
        SettingsFile::Text(text) => {
            serde_json::from_str(text).unwrap_or_else(|_| salvage_limits(text))
        }
    };
    s.chain_id = supported_or_fallback(policy::chain_id_for(file, || wallet_exists));
    // RPC 도 같다 — `effective_rpc`(잔액·송금이 붙는 쪽)와 MCP 가 같은 `policy::rpc_url_for`
    // 로 같은 파일을 읽는다. 한도 필드 하나가 깨진 파일에서 화면은 「공식」이라 그리는데 잔액은
    // 커스텀 RPC 에 붙거나(또는 그 반대) MCP 만 커스텀을 쓰는 상태를 없앤다.
    s.rpc_url = policy::rpc_url_for(file);
    s.normalize()
}

/// 통째로는 못 읽는 설정에서 **한도 넷만은 살린다**. 다른 필드 하나가 깨졌다고 보수 기본값으로
/// 가면 사용자가 1 USDC 로 낮춰 둔 일일 한도가 기본 20 으로 **올라가** 그만큼 더 나갈 수 있었다 — 체인·RPC 를 필드
/// 단위로 살리는 것과 같은 처방을 돈의 상한에도. JSON 자체가 깨져 아무것도 못 읽으면 보수 기본값 그대로다.
/// 자율 승인 한도는 살리지 않는다 — 보수 기본값이 「자율 꺼짐」이라 그쪽이 더 안전하다.
/// **못 살린 한도 칸은 「모름」(`LIMIT_UNKNOWN`)** 이다 — 72 까진 보수 기본 20 으로 채워, 1 로 낮춰 둔
/// 한도의 칸이 빠지거나(`null`·숫자) JSON 이 통째로 깨지면 한도가 **올라갔다**. 모르는 한도로는 결제하지 않는다
/// (`limits::parse_limit_*` 가 막고, 설정 화면에서 다시 저장하면 풀린다).
fn salvage_limits(text: &str) -> Settings {
    let mut s = Settings::conservative().with_limits_unknown();
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        s.display_currency = Some("OFF".into());
        s.auto_check_update = false;
        return s;
    };
    if let Some(cur) = v.get("display_currency").and_then(|x| x.as_str()) {
        s.display_currency = Some(cur.to_string());
    }
    if v.get("business_mode").and_then(|x| x.as_bool()) == Some(true) {
        s.business_mode = true;
    }
    // 깨진 설정(부분 손상 포함)에서는 자동 업데이트 확인을 fail-closed 로 꺼 의도치 않은 외부 요청을 막는다.
    s.auto_check_update = false;
    for (key, slot) in [
        ("single_usdc", &mut s.single_usdc),
        ("daily_usdc", &mut s.daily_usdc),
    ] {
        if let Some(x) = v.get(key).and_then(|x| x.as_str()) {
            *slot = x.to_string();
        }
    }
    // 체인별 한도도 같은 처방 — 있는 칸만 살리고 못 살린 칸은 「모름」, 자율 금액은 꺼짐(0).
    // 체인 항목 자체가 없으면 normalize 가 위 평평한 값으로 채운다.
    if let Some(map) = v.get("limits").and_then(|m| m.as_object()) {
        let unknown = || crate::limits::LIMIT_UNKNOWN.to_string();
        let str_of = |o: &serde_json::Value, k: &str| o.get(k).and_then(|x| x.as_str()).map(str::to_string);
        for (id, o) in map {
            if !o.is_object() {
                continue;
            }
            s.limits.insert(
                id.clone(),
                NetLimits {
                    single_usdc: str_of(o, "single_usdc").unwrap_or_else(unknown),
                    daily_usdc: str_of(o, "daily_usdc").unwrap_or_else(unknown),
                    auto_approve_usdc: DEFAULT_AUTO_APPROVE_USDC.into(),
                },
            );
        }
    }
    s
}

/// **덮어쓸 목적으로** 설정을 읽는다. 파일이 있는데 해석이 안 되면 `None`.
///
/// `read_settings` 는 어떤 실패든 기본값으로 삼킨다. 읽기만 할 땐 그게 맞다 — 설정을 못
/// 읽었다고 앱이 안 뜨면 더 손해다. 하지만 **읽은 값을 다시 저장하는 경로**에서는 그 관대함이
/// 그대로 데이터 유실이 된다: 해석 못 한 파일 위에 기본값을 쓰면 사용자의 한도·커스텀 RPC·
/// chain_id 가 한 번에 사라진다(메인넷 사용자가 조용히 테스트넷으로 돌아간다).
///
/// autostart::reconcile 이 **시작할 때마다** settings.json 을 읽고 쓰므로, 저장 경로는 이쪽을 쓴다.
pub(crate) fn read_settings_for_update() -> Option<Settings> {
    settings_for_update(&settings_file(), wallet_exists())
}

/// `read_settings_for_update` 의 판단만 떼어낸 순수 함수 (IO 없이 테스트하려고).
/// 파일이 없을 때 지갑이 이미 있으면(설정 파일이 없던 시절의 기존 사용자) 보수적
/// 기본(테스트넷)을 돌려준다 — reconcile 이 이걸 저장해 테스트넷을 명시적으로 못박는다.
/// 진짜 신규(지갑도 없음)만 신규 기본(`default()`)을 받는다.
/// 있는데 못 읽음(권한·홈 못 정함)·해석 안 됨 → None: 덮어쓰지 않는다.
pub(super) fn settings_for_update(file: &SettingsFile, wallet_exists: bool) -> Option<Settings> {
    match file {
        SettingsFile::Missing if !wallet_exists => Some(Settings::default().normalize()),
        SettingsFile::Missing => Some(Settings::conservative().normalize()),
        SettingsFile::Unreadable => None,
        SettingsFile::Text(text) => serde_json::from_str::<Settings>(text).ok().map(|mut s| {
            // 모르는 체인이면 RPC 도 같이 버린다 — 읽기 경로(`policy::rpc_url_for`)는 이미 버리는데,
            // 여기서 chain_id 만 접고 rpc_url 을 남기면 시작 때 autostart·언어 저장이 「데브넷 + 옛 체인 RPC」를
            // 파일에 박아 숨어 있던 RPC 가 되살아난다. 의도: 이 빌드가 모르는 chain_id 는 데브넷 + 공식 RPC 로 굳힌다.
            if chain_by_id(s.chain_id).is_none() {
                s.rpc_url.clear();
            }
            s.chain_id = supported_or_fallback(s.chain_id);
            s.normalize()
        }),
    }
}

/// 모르는 chain_id를 폴백(데브넷)으로.
/// 잔액·결제(active_chain)와 MCP 는 이미 그렇게 접는데, 화면·저장 경로가 원래 값을 들고 있으면 네트워크 버튼이 둘 다
/// 꺼진 채로 뜨고 한도만 바꿔 저장해도 `set_settings` 가 「지원하지 않는 체인」으로 **영원히** 거절했다(한도를 못 낮춘다).
fn supported_or_fallback(id: u64) -> u64 {
    chain_by_id(id).map(|c| c.chain_id).unwrap_or(policy::FALLBACK_CHAIN_ID)
}

/// 설정을 그대로 저장한다 (앱 내부용 — 사용자 입력 검증 없음).
///
/// `set_settings` 는 폼에서 온 값을 검증하는 경로라, 앱이 스스로 한 필드만 갱신할 때
/// 그걸 통과시킬 이유가 없다(그리고 통과시키면 옛 설정 파일의 어긋난 값 때문에
/// 자동 시작 기록 같은 게 저장에 실패한다). 검증이 필요한 값은 여기로 오지 않는다.
pub(crate) fn save_settings(settings: &Settings) -> Result<(), String> {
    write_json(settings_path()?, settings)
}

/// 결제 경로용 — 평평한 한도 칸을 **지금 고정된 체인**(`active_chain()`, 결제 중이면 PINNED_CHAIN) 값으로 맞춘다.
/// `read_settings` 는 파일의 활성 체인으로 비추므로, 결제 도중 다른 창이 네트워크를 바꾸면 메인넷 결제에 데브넷 한도가
/// 걸릴 수 있었다(한도가 체인별이 된 뒤 생긴 틈). 한도·자율 금액을 읽는 결제·세션 경로는 이걸 쓴다.
pub(crate) fn read_settings_for_active_chain() -> Settings {
    let mut s = read_settings();
    if let Some(l) = s.limits.get(&active_chain().chain_id.to_string()).cloned() {
        s.single_usdc = l.single_usdc;
        s.daily_usdc = l.daily_usdc;
        s.auto_approve_usdc = l.auto_approve_usdc;
    }
    s
}

/// 설정 파일이 없고 지갑도 없으면(진짜 신규) 신규 기본을 저장한다. 그 밖엔 아무것도 안 한다.
pub(crate) fn pin_new_install() {
    if settings_file() == SettingsFile::Missing && !wallet_exists() {
        let _ = save_settings(&Settings::default().normalize());
    }
}

/// 잔액·송금·서명이 실제로 붙는 RPC. 판정은 `policy::rpc_url_for` + `policy::pick_rpc` — MCP
/// `effective_rpc` 와 **같은 함수**로 같은 settings.json 을 읽는다. 지정한 게 없으면 활성
/// 체인의 공식 RPC. GUI 에는 환경변수로 체인을 갈아타는 경로가 없어 `forced_other_chain` 은 늘 false.
pub(crate) fn effective_rpc() -> String {
    policy::pick_rpc(
        &policy::rpc_url_for(&settings_file()),
        false,
        active_chain().default_rpc,
    )
}
