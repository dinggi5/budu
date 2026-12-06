// 금액 파싱·포맷, 단일/일일 한도 검사, 승인 창 전 한도 미리보기.

use super::*;

/// 예약·한도 검사 실패 사유 — 화면·AI 응답용 문구와 `history.json` 저장용 구조화 코드를 함께 쥔다.
#[derive(Debug, PartialEq)]
pub(crate) struct ReserveError {
    pub(crate) message: String,
    pub(crate) code: Option<String>,
}

impl ReserveError {
    pub(crate) fn history_detail(&self) -> &str {
        self.code.as_deref().unwrap_or(&self.message)
    }
}

/// 설정에서 한도를 확인하지 못했다는 표시 — `settings::salvage_limits` 가 못 살린 칸에 넣는다. 빈 값이라 설정 화면의
/// 칸이 비어 보이고, 저장하려면 숫자를 넣어야 한다(검증이 빈 값을 거부한다).
pub(crate) const LIMIT_UNKNOWN: &str = "";

/// 결제 직전 한도 읽기 — 「모름」이면 막는다. 금액 파서와 따로 두는 이유: 빈 **금액**은 형식 오류지만 빈 **한도**는
/// 「설정을 못 읽었다」라 사람이 할 일이 다르다.
pub(crate) fn parse_limit_usdc(s: &str, dec: u8) -> Result<u128, String> {
    limit_known(s)?;
    parse_usdc_nonneg(s, dec)
}

fn limit_known(s: &str) -> Result<(), String> {
    if s.trim() == LIMIT_UNKNOWN {
        return Err(ts!(
            "설정에서 한도를 읽지 못해 결제를 막았습니다. 설정에서 한도를 다시 저장해 주십시오.",
            "Payments are blocked because your limits couldn't be read. Save your limits again in Settings."
        )
        .into());
    }
    Ok(())
}

/// USDC 금액/한도 문자열을 base unit 으로 파싱한다. **음수는 거부**한다(「-0」 은 0).
/// 규칙의 정본은 `policy::parse_amount`(MCP 와 같은 함수) — 여기는 사람에게 할 말만 고른다.
/// (옛 alloy `parse_units` 는 음수를 2의 보수 거대 수로, 넘친 소수 자리를 조용히 버려서 한도가 「무제한」으로 둔갑했다.)
pub(crate) fn parse_usdc_nonneg(s: &str, dec: u8) -> Result<u128, String> {
    use crate::policy::AmountError as E;
    crate::policy::parse_amount(s, dec).map_err(|e| match e {
        E::NotNumber => ts!("숫자로 입력해 주십시오", "Enter a number").to_string(),
        E::TooManyDecimals => tf!(
            "소수점 아래는 {dec}자리까지만 쓸 수 있습니다",
            "Use at most {dec} digits after the decimal point"
        ),
        E::TooLarge => ts!("금액이 너무 큽니다", "That amount is too large").to_string(),
        E::Negative => ts!(
            "음수 금액은 허용되지 않습니다",
            "A negative amount isn't allowed"
        )
        .to_string(),
    })
}

/// base unit → 십진수, 소수 자리를 다 채운다("1.000000"). 끝 0 을 지우려면 `policy::format_amount`.
pub(super) fn format_units(v: u128, dec: u8) -> String {
    if dec == 0 {
        return v.to_string();
    }
    let base = 10u128.pow(dec as u32);
    format!("{}.{:0width$}", v / base, v % base, width = dec as usize)
}

/// 단일 + 일일 누적 한도를 검사한다 (체인에 보내기 전에). 통과하면 Ok.
/// 한도가 0이면 "무제한"으로 보고 그 검사를 건너뛴다.
#[cfg(test)]
pub(crate) fn enforce_caps(
    amount: u128,
    single_cap: u128,
    spent_today: u128,
    daily_cap: u128,
    unit: &str,
    decimals: u8,
) -> Result<(), String> {
    enforce_caps_detailed(amount, single_cap, spent_today, daily_cap, unit, decimals, false)
        .map_err(|e| e.message)
}

pub(super) fn enforce_caps_detailed(
    amount: u128,
    single_cap: u128,
    spent_today: u128,
    daily_cap: u128,
    unit: &str,
    decimals: u8,
    precheck: bool,
) -> Result<(), ReserveError> {
    let prefix = if precheck { "precheck.limit" } else { "limit" };
    if single_cap != 0 && amount > single_cap {
        let s = crate::policy::format_amount(single_cap, decimals);
        return Err(ReserveError {
            message: tf!(
                "단일 거래 한도({s} {unit})를 초과했습니다",
                "Over the per-payment limit ({s} {unit})"
            ),
            code: Some(format!("reason:{prefix}.single|{s}|{unit}")),
        });
    }
    if daily_cap != 0 && spent_today.saturating_add(amount) > daily_cap {
        let remaining = daily_cap.saturating_sub(spent_today);
        let r = crate::policy::format_amount(remaining, decimals);
        return Err(ReserveError {
            message: tf!(
                "오늘 한도를 초과했습니다 — 남은 한도 {r} {unit}",
                "Over today's limit — {r} {unit} left"
            ),
            code: Some(format!("reason:{prefix}.daily|{r}|{unit}")),
        });
    }
    Ok(())
}

/// 승인 창에 보여 줄 한도 상황 — 전부 보기 좋은 십진수. 빈 값 = 그 한도 없음(0 = 무제한).
#[derive(Serialize, Debug, PartialEq)]
pub(crate) struct LimitRoom {
    /// 건당 한도.
    pub(super) single: String,
    /// 일일 한도.
    pub(super) daily: String,
    /// 오늘 이미 쓴 금액.
    pub(super) spent: String,
    /// 이 결제를 하고 나면 오늘 남는 한도(일일 한도가 없으면 빈 값).
    pub(super) left_after: String,
}

/// 한도 상황을 계산한다 (순수 — 테스트용). 한도를 넘으면 `enforce_caps` 와 같은 문구로 Err.
#[cfg(test)]
pub(super) fn room_for(
    amount: u128,
    single: u128,
    daily: u128,
    spent: u128,
    decimals: u8,
) -> Result<LimitRoom, String> {
    room_for_detailed(amount, single, daily, spent, decimals).map_err(|e| e.message)
}

fn room_for_detailed(
    amount: u128,
    single: u128,
    daily: u128,
    spent: u128,
    decimals: u8,
) -> Result<LimitRoom, ReserveError> {
    enforce_caps_detailed(amount, single, spent, daily, "USDC", decimals, true)?;
    let fmt = |v: u128| crate::policy::format_amount(v, decimals);
    let cap = |v: u128| if v == 0 { String::new() } else { fmt(v) };
    Ok(LimitRoom {
        single: cap(single),
        daily: cap(daily),
        spent: fmt(spent),
        left_after: if daily == 0 {
            String::new()
        } else {
            fmt(daily.saturating_sub(spent.saturating_add(amount)))
        },
    })
}

/// 🔴 **승인 창 전 한도 검사**.
/// 예약하지 않고 **읽기만** 한다 — 실제 방어선은 여전히 서명 직전의 `reserve_spend` 다(그 사이 다른 결제가 끼면 거기서 막힌다).
/// 한도를 넘으면 `Over`, 한도·장부·금액을 못 읽으면 `Unreadable`(둘 다 서명 단계도 어차피 막는다). 둘을 가르는 건 AI·사람에게
/// 할 말이 달라서다 — 장부가 깨진 걸 «한도 초과» 라고 하면 원인을 잘못 안다.
#[derive(Debug, PartialEq)]
pub(crate) enum Precheck {
    Over { message: String, code: Option<String> },
    Unreadable { message: String, code: Option<String> },
}

pub(crate) fn precheck_usdc(amount_usdc: &str) -> Result<LimitRoom, Precheck> {
    let dec = active_chain().usdc_decimals;
    let amount =
        parse_usdc_nonneg(amount_usdc.trim(), dec).map_err(|message| Precheck::Unreadable {
            message,
            code: Some("reason:precheck.limit.invalid_amount".into()),
        })?;
    let settings = crate::settings::read_settings_for_active_chain();
    let parse_lim = |v: &str| {
        parse_limit_usdc(v, dec).map_err(|message| Precheck::Unreadable {
            message,
            code: Some("reason:precheck.limit.unreadable_setting".into()),
        })
    };
    let single = parse_lim(&settings.single_usdc)?;
    let daily = parse_lim(&settings.daily_usdc)?;
    let spend = spend_for_preview().map(Ok).unwrap_or_else(|| {
        Err(Precheck::Unreadable {
            message: ts!(
                "오늘 쓴 금액 장부를 읽지 못해 결제를 막았습니다. 한도를 지킬 수 없어서입니다 — 내일(UTC) 새 장부로 풀리거나, 파일을 고치면 됩니다.",
                "Couldn't read today's spending ledger, so the payment was blocked — the limits can't be enforced without it. It clears with a fresh ledger tomorrow (UTC), or once the file is fixed."
            )
            .to_string(),
            code: Some("reason:precheck.limit.unreadable_spend".into()),
        })
    })?;
    room_for_detailed(amount, single, daily, spent_of(&spend, "USDC"), dec).map_err(|e| {
        Precheck::Over {
            message: e.message,
            code: e.code,
        }
    })
}
