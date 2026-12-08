// 설정 저장 — 한도 검증, 바뀐 칸만 합치기, 서명된 값으로 되돌리기.

use super::*;

/// 한도 설정을 저장한다. 모든 값이 십진수로 파싱되는지 검증 후 기록.
/// 화면 명령이 아니다 — 화면은 `save_settings_edit`(바뀐 칸만 합쳐 여기로)로 들어온다.
pub(crate) fn set_settings(mut settings: Settings) -> Result<(), String> {
    // 체인을 먼저 검증한다(미지원 거부). 한도는 아래에서 **체인마다 그 체인의 decimals** 로 검증한다.
    chain_by_id(settings.chain_id).ok_or(ts!(
        "지원하지 않는 체인입니다",
        "That chain isn't supported"
    ))?;
    // 체인별 한도가 정본 — 빠진 체인은 채우고 평평한 칸을 들어온 체인 값으로 맞춘 뒤 **모든 체인**을 검증한다.
    // 음수 거부(parse_usdc_nonneg) — 옛 alloy 시절 음수 한도가 거대 U256 = "사실상 무제한"으로 둔갑해 가드레일이
    // 조용히 무력화되는 함정 차단. 0 은 정상(=무제한 의도). 모르는 체인 키는 normalize 가 남기지만 검증은 아는 체인만.
    settings = settings.normalize();
    let active = settings.chain_id.to_string();
    for (id, l) in &settings.limits {
        let Some(c) = id.parse::<u64>().ok().and_then(chain_by_id) else {
            continue;
        };
        // 화면에 안 보이는 체인의 「모름」(깨진 파일에서 살리지 못한 칸)은 그대로 둔다 — 결제 단계가 막으니 안전하고,
        // 여기서 거절하면 보이는 칸을 다 채워도 저장이 안 풀린다. 보이는(활성) 체인은 끝까지 검증한다.
        if id != &active {
            let unknown = |v: &str| v.trim() == crate::limits::LIMIT_UNKNOWN;
            let l2 = NetLimits {
                single_usdc: if unknown(&l.single_usdc) { "0".into() } else { l.single_usdc.clone() },
                daily_usdc: if unknown(&l.daily_usdc) { "0".into() } else { l.daily_usdc.clone() },
                auto_approve_usdc: l.auto_approve_usdc.clone(),
            };
            validate_limits(&l2, c.usdc_decimals)?;
            continue;
        }
        // 빈 칸 = 「모름」(깨진 설정 파일에서 살리지 못한 값) 또는 사람이 비운 칸 — «올바르지 않음» 대신 무엇을 하면 되는지 말한다.
        if l.single_usdc.trim() == crate::limits::LIMIT_UNKNOWN || l.daily_usdc.trim() == crate::limits::LIMIT_UNKNOWN {
            return Err(ts!(
                "이 네트워크의 한도가 비어 있습니다. 한도를 입력하십시오.",
                "This network's limits are empty. Enter the limits."
            )
            .into());
        }
        validate_limits(l, c.usdc_decimals)?;
    }
    settings.auto_lock_mins.trim().parse::<u64>().map_err(|_| {
        ts!(
            "자동 잠금(분)은 정수로 입력하십시오",
            "Auto-lock minutes must be a whole number"
        )
        .to_string()
    })?;
    let rpc = settings.rpc_url.trim();
    if !(rpc.is_empty() || rpc.starts_with("http://") || rpc.starts_with("https://")) {
        return Err(ts!(
            "RPC 주소는 http(s):// 로 시작해야 합니다",
            "An RPC address has to start with http:// or https://"
        )
        .into());
    }
    // 앱 관리 필드는 클라이언트가 보낸 값을 버리고 디스크 값을 지킨다.
    // 프론트 Settings 타입엔 이것들이 없어서 폼 저장은 항상 기본값(None/true)을 실어 보낸다 —
    // 그대로 쓰면 "저장하고 닫기" 한 번에 자동 시작 희망값이 지워진다(=고치려던 버그의 재발).
    preserve_managed(&mut settings, &read_settings());
    save_settings(&settings)
}

/// 한도 셋을 검증한다 — 숫자·음수 아님.
fn validate_limits(l: &NetLimits, dec: u8) -> Result<(), String> {
    parse_usdc_nonneg(&l.single_usdc, dec).map_err(|_| {
        ts!(
            "단일 USDC 한도가 올바르지 않습니다 (음수 불가)",
            "The per-payment USDC limit isn't valid (no negatives)"
        )
        .to_string()
    })?;
    parse_usdc_nonneg(&l.daily_usdc, dec).map_err(|_| {
        ts!(
            "일일 USDC 한도가 올바르지 않습니다 (음수 불가)",
            "The daily USDC limit isn't valid (no negatives)"
        )
        .to_string()
    })?;
    parse_usdc_nonneg(&l.auto_approve_usdc, dec).map_err(|_| {
        ts!(
            "자율 결제 한도가 올바르지 않습니다 (음수 불가)",
            "The autopay limit isn't valid (no negatives)"
        )
        .to_string()
    })?;
    Ok(())
}

/// [되돌리기] — 한도·자율 결제 칸을 서명된 값으로(`seal_store::seal_revert`). 나머지 칸(네트워크·잠금·언어 …)은 그대로다.
pub(crate) fn restore_sealed(s: &crate::seal::Sealed) -> Result<(), String> {
    with_settings_lock(|| {
        let mut st = read_settings_for_update()
            .ok_or(ts!("설정 파일을 읽지 못했습니다", "Couldn't read the settings file"))?
            .normalize();
        for (id, l) in &s.limits {
            st.limits.insert(
                id.clone(),
                NetLimits {
                    single_usdc: l.single_usdc.clone(),
                    daily_usdc: l.daily_usdc.clone(),
                    auto_approve_usdc: l.auto_approve_usdc.clone(),
                },
            );
        }
        // 서명에 없는 네트워크(모르는 키 포함)의 자율은 끈다 — 남겨 두면 되돌린 뒤에도 느슨한 채라 팝업이 다시 뜬다.
        for (id, l) in st.limits.iter_mut() {
            if !s.limits.contains_key(id) {
                l.auto_approve_usdc = "0".into();
            }
        }
        st.auto_trusted_only = s.auto_trusted_only;
        st.auto_learn_trusted = s.auto_learn_trusted;
        save_settings(&st.normalize())
    })
}

/// `save_settings_edit` 의 판단만 (IO 없이 테스트하려고).
pub(super) fn merge_edit(
    cur: &Settings,
    form: &Settings,
    changed: &[String],
    base_chain_id: u64,
) -> Result<Settings, String> {
    if !changed.iter().any(|k| k == "chain_id") && cur.chain_id != base_chain_id {
        return Err(ts!(
            "설정을 연 뒤 다른 창에서 네트워크가 바뀌었습니다. 저장하지 않았습니다 — 설정을 닫았다 다시 열어 주십시오.",
            "The network was changed in another window after you opened Settings. Nothing was saved — close and reopen Settings."
        )
        .into());
    }
    let bad = || ts!("설정을 합치지 못했습니다", "Couldn't merge the settings").to_string();
    let mut out = serde_json::to_value(cur).map_err(|_| bad())?;
    let src = serde_json::to_value(form).map_err(|_| bad())?;
    let (Some(o), Some(f)) = (out.as_object_mut(), src.as_object()) else {
        return Err(bad());
    };
    for k in changed {
        // 체인별 한도는 칸 하나씩 — `limits.<chain_id>.<칸>`. 통째로 얹으면 다른 창이 고친 다른 네트워크 한도가 되돌아간다.
        if let Some(rest) = k.strip_prefix("limits.") {
            let Some((id, field)) = rest.split_once('.') else { continue };
            if !["single_usdc", "daily_usdc", "auto_approve_usdc"].contains(&field) {
                continue;
            }
            let Some(v) = f.get("limits").and_then(|m| m.get(id)).and_then(|l| l.get(field)).cloned() else {
                continue;
            };
            let map = o.entry("limits").or_insert_with(|| serde_json::json!({}));
            let Some(map) = map.as_object_mut() else { continue };
            // 지금 파일에 그 체인이 없으면(있을 수 없지만) 폼의 그 체인 묶음을 통째로 바탕으로 쓴다.
            let entry = map
                .entry(id.to_string())
                .or_insert_with(|| f["limits"][id].clone());
            if let Some(e) = entry.as_object_mut() {
                e.insert(field.to_string(), v);
            }
            continue;
        }
        // 모르는 이름은 버린다 — 프론트가 엉뚱한 키를 보내도 파일에 새 칸이 생기지 않게.
        if o.contains_key(k) {
            if let Some(v) = f.get(k) {
                o.insert(k.clone(), v.clone());
            }
        }
    }
    serde_json::from_value(out).map_err(|_| bad())
}

/// 앱이 관리하는 필드(자동 시작 희망값·화면 언어·메뉴바·화면 모드·회사 신원·잔액 가리기·표시 통화)를 `from` 에서 가져온다.
pub(super) fn preserve_managed(settings: &mut Settings, from: &Settings) {
    settings.autostart = from.autostart;
    settings.lang = from.lang.clone();
    settings.menubar = from.menubar;
    settings.theme = from.theme.clone();
    settings.org = from.org.clone();
    settings.hide_balances = from.hide_balances;
    settings.display_currency = from.display_currency.clone();
    settings.auto_check_update = from.auto_check_update;
    settings.business_mode = from.business_mode;
    settings.biz_privacy = from.biz_privacy.clone();
}
