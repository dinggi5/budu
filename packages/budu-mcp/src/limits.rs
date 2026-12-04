// 한도·자율 결제·긴급 잠금 — AI 에게 **읽기 전용으로** 보여 주는 값.
//
// 정본(실제로 막는 쪽)은 앱(src-tauri `settings.rs`·`limits.rs`·`lock.rs`)이다. 여기는 같은 파일
// (settings.json · spend*.json · lock.json)을 읽어 «지금 이 결제가 한도에 걸릴지» 를 AI 가 미리 말할 수 있게만
// 한다. 그래서 판정이 앱과 갈릴 수 있는 자리는 전부 **보수 쪽**으로 접는다 — 못 읽은 한도는 "unknown"(앱은 그때
// 결제를 막는다), 못 읽은 잠금 파일은 «잠김», 못 읽은 자율 금액은 «꺼짐».

use serde::Serialize;
use std::path::Path;

use crate::policy::SettingsFile;

/// USDC 소수 자릿수 — 두 클러스터 모두 6.
const DEC: u8 = 6;

/// 앱의 신규·보수 기본값(`settings.rs` DEFAULT_*) — 설정 파일이 아직 없을 때 앱이 쓰는 값과 같아야 한다.
const DEFAULT_SINGLE: u128 = 5_000_000;
const DEFAULT_DAILY: u128 = 20_000_000;

/// 한도 한 칸. 0 = 그 한도 없음(앱 규칙).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cap {
    Known(u128),
    Unknown,
}

/// AI 에게 주는 모양. 금액은 USDC 십진수 문자열, 또는 `"unlimited"`(한도 없음)·`"unknown"`(앱이 못 읽음 —
/// 그 상태에선 앱이 결제를 막는다). 숫자 0 을 그대로 주면 «한 푼도 못 쓴다» 로 읽히기 쉬워 말로 적는다.
#[derive(Serialize, Debug, PartialEq)]
pub struct LimitsView {
    pub per_payment_usdc: String,
    pub daily_usdc: String,
    pub spent_today_usdc: String,
    /// 오늘(UTC) 남은 일일 한도.
    pub left_today_usdc: String,
    /// 자율 결제(비번 없는 자동 승인)가 켜져 있나. 켜져 있어도 앱에서 잠금을 푼 동안만 돈다.
    pub autopay: bool,
    /// 자율 결제 한 건의 상한. 꺼져 있으면 "0".
    pub autopay_max_usdc: String,
    /// 자율 결제는 화이트리스트 주소에만.
    pub autopay_whitelist_only: bool,
    /// 긴급 잠금 — 켜져 있으면 모든 결제가 거절된다.
    pub emergency_lock: bool,
}

/// 십진수 USDC → base unit. 자릿수 넘침·음수·빈 값은 None(앱 `parse_usdc_nonneg` 처럼 조용히 버리지 않는다).
/// 부호는 앱과 같이 받는다 — 앱은 입력한 글자 그대로 저장하므로 `+1` 같은 값이 파일에 있을 수 있다. `-0` 은 0.
fn parse_usdc(s: &str) -> Option<u128> {
    let t = s.trim();
    let (neg, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let v = parse_unsigned(t)?;
    (!neg || v == 0).then_some(v)
}

fn parse_unsigned(t: &str) -> Option<u128> {
    let (int, frac) = t.split_once('.').unwrap_or((t, ""));
    if int.is_empty() && frac.is_empty() {
        return None;
    }
    let frac = frac.trim_end_matches('0');
    if !int.bytes().all(|b| b.is_ascii_digit())
        || !frac.bytes().all(|b| b.is_ascii_digit())
        || frac.len() > DEC as usize
    {
        return None;
    }
    let int: u128 = if int.is_empty() { 0 } else { int.parse().ok()? };
    let frac: u128 = format!("{frac:0<width$}", width = DEC as usize).parse().ok()?;
    int.checked_mul(10u128.pow(DEC as u32))?.checked_add(frac)
}

fn fmt_usdc(v: u128) -> String {
    let base = 10u128.pow(DEC as u32);
    let (i, f) = (v / base, v % base);
    if f == 0 {
        return i.to_string();
    }
    let f = format!("{f:0width$}", width = DEC as usize);
    format!("{i}.{}", f.trim_end_matches('0'))
}

fn cap_text(c: Cap) -> String {
    match c {
        Cap::Unknown => "unknown".into(),
        Cap::Known(0) => "unlimited".into(),
        Cap::Known(v) => fmt_usdc(v),
    }
}

/// settings.json 에서 활성 체인의 한도 셋 + 화이트리스트 전용 여부. 앱 `Settings::normalize` 처럼
/// `limits.<chain_id>` 가 있으면 그것, 없으면 평평한 칸. 한도 칸이 없거나 숫자가 아니면 Unknown,
/// 자율 금액은 없으면 앱 기본 "0"(꺼짐), 못 읽으면 꺼짐.
fn caps_in(file: &SettingsFile, chain_id: u64) -> (Cap, Cap, u128, bool) {
    let text = match file {
        SettingsFile::Missing => return (Cap::Known(DEFAULT_SINGLE), Cap::Known(DEFAULT_DAILY), 0, true),
        SettingsFile::Unreadable => return (Cap::Unknown, Cap::Unknown, 0, true),
        SettingsFile::Text(t) => t,
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return (Cap::Unknown, Cap::Unknown, 0, true);
    };
    let entry = v
        .get("limits")
        .and_then(|m| m.get(chain_id.to_string()))
        .filter(|e| e.is_object())
        .unwrap_or(&v);
    let cap = |k: &str| {
        entry
            .get(k)
            .and_then(|x| x.as_str())
            .and_then(parse_usdc)
            .map_or(Cap::Unknown, Cap::Known)
    };
    let auto = match entry.get("auto_approve_usdc") {
        None => 0,
        Some(x) => x.as_str().and_then(parse_usdc).unwrap_or(0),
    };
    let trusted_only = v.get("auto_trusted_only").and_then(|x| x.as_bool()).unwrap_or(true);
    (cap("single_usdc"), cap("daily_usdc"), auto, trusted_only)
}

/// 오늘 쓴 금액 — 앱 장부(spend*.json `{day, usdc}`, day = UTC 날 수). 없으면 0, 날이 지났으면 0,
/// 오늘 장부인데 못 읽으면 Unknown(앱도 그때는 결제를 막는다).
fn spent_in(raw: Option<Result<String, ()>>, today: u64) -> Cap {
    let text = match raw {
        None => return Cap::Known(0),
        Some(Err(())) => return Cap::Unknown,
        Some(Ok(t)) => t,
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Cap::Unknown;
    };
    if v.get("day").and_then(|d| d.as_u64()).is_some_and(|d| d != today) {
        return Cap::Known(0);
    }
    v.get("usdc")
        .and_then(|u| u.as_str())
        .filter(|u| !u.trim().is_empty())
        .and_then(|u| u.parse::<u128>().ok())
        .map_or(Cap::Unknown, Cap::Known)
}

/// 긴급 잠금 — 앱 `lock.rs` 와 같은 규칙: 없으면 해제, 있는데 못 읽으면 **잠김**.
fn locked_in(raw: Option<Result<String, ()>>) -> bool {
    match raw {
        None => false,
        Some(Err(())) => true,
        Some(Ok(t)) => serde_json::from_str::<serde_json::Value>(&t)
            .ok()
            .and_then(|v| v.get("locked").and_then(|l| l.as_bool()))
            .unwrap_or(true),
    }
}

fn view(single: Cap, daily: Cap, auto: u128, trusted_only: bool, spent: Cap, locked: bool) -> LimitsView {
    let left = match (daily, spent) {
        (Cap::Known(0), _) => "unlimited".into(),
        (Cap::Known(d), Cap::Known(s)) => fmt_usdc(d.saturating_sub(s)),
        _ => "unknown".into(),
    };
    LimitsView {
        per_payment_usdc: cap_text(single),
        daily_usdc: cap_text(daily),
        spent_today_usdc: match spent {
            Cap::Known(s) => fmt_usdc(s),
            Cap::Unknown => "unknown".into(),
        },
        left_today_usdc: left,
        autopay: auto > 0,
        autopay_max_usdc: fmt_usdc(auto),
        autopay_whitelist_only: trusted_only,
        emergency_lock: locked,
    }
}

/// 파일 하나를 세 갈래로 — 없음(None) / 못 읽음(Some(Err)) / 본문.
fn read_raw(path: &Path) -> Option<Result<String, ()>> {
    match std::fs::read_to_string(path) {
        Ok(t) => Some(Ok(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some(Err(())),
    }
}

/// 활성 체인의 한도 상태. 홈 폴더를 못 정하면 전부 «모름·잠김» 쪽으로.
pub fn read_limits() -> LimitsView {
    let Ok(dir) = crate::wallet::budu_dir() else {
        return view(Cap::Unknown, Cap::Unknown, 0, true, Cap::Unknown, true);
    };
    let chain_id = crate::chain::active_chain().chain_id;
    let (single, daily, auto, trusted_only) = caps_in(&SettingsFile::read(&dir.join("settings.json")), chain_id);
    let today = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0);
    let spent = spent_in(read_raw(&dir.join(crate::chain::chain_file("spend"))), today);
    let locked = locked_in(read_raw(&dir.join("lock.json")));
    view(single, daily, auto, trusted_only, spent, locked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usdc_parse_and_format_round_trip() {
        assert_eq!(parse_usdc("5"), Some(5_000_000));
        assert_eq!(parse_usdc("0.25"), Some(250_000));
        assert_eq!(parse_usdc(" .5 "), Some(500_000));
        assert_eq!(parse_usdc("1.000000"), Some(1_000_000));
        assert_eq!(parse_usdc("+1"), Some(1_000_000));
        assert_eq!(parse_usdc("-0"), Some(0));
        assert_eq!(parse_usdc("-0.00"), Some(0));
        for bad in ["", ".", "-1", "+-1", "--0", "1.0000001", "1e3", "abc", "1,000"] {
            assert_eq!(parse_usdc(bad), None, "{bad}");
        }
        assert_eq!(fmt_usdc(19_750_000), "19.75");
        assert_eq!(fmt_usdc(20_000_000), "20");
        assert_eq!(fmt_usdc(1), "0.000001");
    }

    /// 체인별 칸이 평평한 칸보다 먼저, 0 은 «unlimited», 없는 한도 칸은 «unknown», 자율 금액은 없으면 꺼짐.
    #[test]
    fn caps_follow_app_rules() {
        let file = SettingsFile::Text(
            r#"{"single_usdc":"5","daily_usdc":"20","auto_approve_usdc":"0",
                "limits":{"101":{"single_usdc":"1","daily_usdc":"0","auto_approve_usdc":"0.1"}},
                "auto_trusted_only":false}"#
                .into(),
        );
        let (s, d, a, t) = caps_in(&file, 101);
        assert_eq!((s, d, a, t), (Cap::Known(1_000_000), Cap::Known(0), 100_000, false));
        // 데브넷은 체인별 칸이 없으니 평평한 칸.
        let (s, d, a, t) = caps_in(&file, 103);
        assert_eq!((s, d, a, t), (Cap::Known(5_000_000), Cap::Known(20_000_000), 0, false));
        assert_eq!(cap_text(Cap::Known(0)), "unlimited");

        let (s, d, a, _) = caps_in(&SettingsFile::Text(r#"{"single_usdc":"2"}"#.into()), 103);
        assert_eq!((s, d, a), (Cap::Known(2_000_000), Cap::Unknown, 0));
        let (s, d, _, t) = caps_in(&SettingsFile::Missing, 101);
        assert_eq!((s, d, t), (Cap::Known(DEFAULT_SINGLE), Cap::Known(DEFAULT_DAILY), true));
        let (s, d, a, _) = caps_in(&SettingsFile::Text("{broken".into()), 101);
        assert_eq!((s, d, a), (Cap::Unknown, Cap::Unknown, 0));
        assert_eq!(caps_in(&SettingsFile::Unreadable, 101).0, Cap::Unknown);
    }

    #[test]
    fn spent_and_lock_fold_to_the_safe_side() {
        assert_eq!(spent_in(None, 9), Cap::Known(0));
        assert_eq!(spent_in(Some(Ok(r#"{"day":9,"usdc":"1500000"}"#.into())), 9), Cap::Known(1_500_000));
        assert_eq!(spent_in(Some(Ok(r#"{"day":8,"usdc":"1500000"}"#.into())), 9), Cap::Known(0));
        assert_eq!(spent_in(Some(Ok(r#"{"day":9,"usdc":""}"#.into())), 9), Cap::Unknown);
        assert_eq!(spent_in(Some(Ok("{".into())), 9), Cap::Unknown);
        assert_eq!(spent_in(Some(Err(())), 9), Cap::Unknown);

        assert!(!locked_in(None));
        assert!(locked_in(Some(Ok(r#"{"locked":true}"#.into()))));
        assert!(!locked_in(Some(Ok(r#"{"locked":false}"#.into()))));
        assert!(locked_in(Some(Ok("garbage".into()))));
        assert!(locked_in(Some(Err(()))));
    }

    #[test]
    fn view_reports_room_left_in_words_when_not_a_number() {
        let v = view(Cap::Known(5_000_000), Cap::Known(20_000_000), 100_000, true, Cap::Known(250_000), false);
        assert_eq!(v.left_today_usdc, "19.75");
        assert!(v.autopay);
        assert_eq!(v.autopay_max_usdc, "0.1");
        let v = view(Cap::Known(0), Cap::Known(0), 0, true, Cap::Unknown, false);
        assert_eq!((v.per_payment_usdc.as_str(), v.left_today_usdc.as_str()), ("unlimited", "unlimited"));
        assert!(!v.autopay);
        let v = view(Cap::Known(1), Cap::Known(20_000_000), 0, true, Cap::Unknown, false);
        assert_eq!((v.spent_today_usdc.as_str(), v.left_today_usdc.as_str()), ("unknown", "unknown"));
        // 다 썼으면 0 — 음수로 넘어가지 않는다.
        let v = view(Cap::Known(1), Cap::Known(1_000_000), 0, true, Cap::Known(3_000_000), false);
        assert_eq!(v.left_today_usdc, "0");
    }
}
