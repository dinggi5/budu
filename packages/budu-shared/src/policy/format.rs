// 한도 금액 파싱·표시, URL 가리기, 차단 사유 코드 번역(history.json detail).

/// 한도 기본값(USDC 십진 문자열). 설정 파일이 아직 없을 때 GUI 가 쓰고, MCP 가 같은 값을 보여 준다.
pub const DEFAULT_SINGLE_USDC: &str = "5";
pub const DEFAULT_DAILY_USDC: &str = "20";
/// 자율 결제 기본값 — 0 = 꺼짐(항상 사람 비밀번호).
pub const DEFAULT_AUTO_APPROVE_USDC: &str = "0";

/// 금액 글자를 못 읽은 까닭. 사람에게 할 말은 각 크레이트가 제 언어로 고른다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmountError {
    /// 숫자 꼴이 아님(빈 값·`.`·지수·구분자 포함).
    NotNumber,
    /// 소수 자리가 토큰 자릿수보다 길다(끝의 0 은 안 센다).
    TooManyDecimals,
    /// 정수부가 너무 길다(u128 을 넘길 수 있는 자릿수).
    TooLarge,
    /// 0 이 아닌 음수. `-0` 은 0 으로 받는다.
    Negative,
}

/// 십진 문자열 → base unit. 부호 하나(`+`·`-`)·숫자·점 하나, 숫자는 적어도 한 자리.
/// 넘친 소수 자리를 **조용히 버리지 않는다** — 옛 alloy `parse_units` 가 「0.0000001」 한도를 0(=무제한)으로 읽었다.
/// 정수+소수 자릿수 ≤ 38 이라 10^38 < u128::MAX 로 곱셈이 넘칠 수 없지만 checked 로 닫는다.
pub fn parse_amount(s: &str, dec: u8) -> Result<u128, AmountError> {
    let t = s.trim();
    let (neg, body) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if !body.bytes().any(|b| b.is_ascii_digit())
        || !body.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        || body.matches('.').count() > 1
    {
        return Err(AmountError::NotNumber);
    }
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let frac = frac.trim_end_matches('0');
    if frac.len() > dec as usize {
        return Err(AmountError::TooManyDecimals);
    }
    let int = int.trim_start_matches('0');
    if int.len() + dec as usize > 38 {
        return Err(AmountError::TooLarge);
    }
    let int_v: u128 = if int.is_empty() { 0 } else { int.parse().map_err(|_| AmountError::TooLarge)? };
    let frac_v: u128 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<width$}", width = dec as usize)
            .parse()
            .map_err(|_| AmountError::TooLarge)?
    };
    let v = 10u128
        .checked_pow(dec as u32)
        .and_then(|scale| int_v.checked_mul(scale))
        .and_then(|x| x.checked_add(frac_v))
        .ok_or(AmountError::TooLarge)?;
    if neg && v != 0 {
        return Err(AmountError::Negative);
    }
    Ok(v)
}

/// base unit → 사람이 읽는 십진(끝의 0 은 뗀다: 19750000, 6 → "19.75", 20000000 → "20").
pub fn format_amount(v: u128, dec: u8) -> String {
    if dec == 0 {
        return v.to_string();
    }
    let base = 10u128.pow(dec as u32);
    let (i, f) = (v / base, v % base);
    if f == 0 {
        return i.to_string();
    }
    let f = format!("{f:0width$}", width = dec as usize);
    format!("{i}.{}", f.trim_end_matches('0'))
}

/// 사용자/AI 에 노출되는 에러·로그 문자열에서 URL 을 통째로 `[RPC]` 로 가린다.
/// 커스텀 RPC 경로·쿼리엔 API 키가 들어가곤 한다(예: alchemy `…/v2/KEY`). alloy/reqwest 에러는
/// URL 을 그대로 실어 나르므로 — 특히 MCP/CLI 결과·거래내역은 AI 채팅으로 나가 키가 LLM 에 샐 수 있다.
/// **설정을 다시 읽지 않고 문자열에 보이는 URL 자체를 가린다** → 설정 변경·host 대소문자 정규화·
/// ws/wss 등에 흔들리지 않는다. URL 외 문자는 그대로 둔다.
/// 정본이 하나여야 한다 — 두 벌이면 한쪽만 고쳤을 때 다른 쪽으로 키가 샌다.
pub fn redact_urls(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(rel) = input[cursor..].find("://") {
        let sep = cursor + rel;
        if let Some(start) = scheme_start(input, cursor, sep) {
            out.push_str(&input[cursor..start]);
            // 토큰 끝: 공백·제어문자 또는 URL 에 못 들어가는 문자("· <· >· `)에서 멈춘다.
            // `)`·`,`·`'` 는 URL sub-delim 이라 종료자로 안 씀 — 그 뒤 키가 새지 않게 보수적으로.
            let token = &input[start..];
            let end = token
                .find(|c: char| {
                    c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '`')
                })
                .unwrap_or(token.len());
            out.push_str("[RPC]");
            cursor = start + end;
        } else {
            // "://" 앞에 유효 scheme 이 없다 → 그대로 두고 그 뒤부터 계속 스캔.
            out.push_str(&input[cursor..sep + 3]);
            cursor = sep + 3;
        }
    }
    out.push_str(&input[cursor..]);
    out
}

/// `sep`(="://"의 시작 인덱스) 앞에서 scheme 시작 인덱스를 찾는다. scheme = `[A-Za-z][A-Za-z0-9+.-]*`.
/// `min` 미만으로는 내려가지 않는다(이미 처리한 영역 침범 방지). 유효 scheme 없으면 None.
fn scheme_start(s: &str, min: usize, sep: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut start = sep;
    while start > min {
        let c = bytes[start - 1];
        if c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.') {
            start -= 1;
        } else {
            break;
        }
    }
    // 최소 1글자 + 맨 앞은 영문자(RFC 3986 scheme).
    if start < sep && bytes[start].is_ascii_alphabetic() {
        Some(start)
    } else {
        None
    }
}

/// 구조화된 차단 사유 코드(`reason:...`)를 현재 언어의 사람 문장으로 변환한다.
/// 코드 형식이 아니거나 모르는 코드면 `None` (호출자가 원문을 그대로 표시한다).
/// 프론트엔드(`src/lib/ledger.ts`)의 `formatReason` 과 같은 코드표를 공유한다.
pub fn format_reason_code(raw: &str, english: bool) -> Option<String> {
    let body = raw.trim().strip_prefix("reason:")?;
    let (key, rest) = match body.split_once('|') {
        Some((k, r)) => (k, Some(r)),
        None => (body, None),
    };
    let pick = |ko: String, en: String| if english { en } else { ko };
    let non_empty_rest = || rest.filter(|r| !r.is_empty());
    let two_args = || {
        let (a, b) = rest?.split_once('|')?;
        (!a.is_empty() && !b.is_empty()).then_some((a, b))
    };
    let s = match key {
        "limit.single" => {
            let (cap, unit) = two_args()?;
            pick(
                format!("단일 거래 한도({cap} {unit})를 초과했습니다"),
                format!("Over the per-payment limit ({cap} {unit})"),
            )
        }
        "limit.daily" => {
            let (left, unit) = two_args()?;
            pick(
                format!("오늘 한도를 초과했습니다 — 남은 한도 {left} {unit}"),
                format!("Over today's limit — {left} {unit} left"),
            )
        }
        "limit.unreadable_spend" => pick(
            "오늘 쓴 금액 장부를 읽지 못해 결제를 막았습니다. 한도를 지킬 수 없어서입니다 — 내일(UTC) 새 장부로 풀리거나, 파일을 고치면 됩니다".into(),
            "Couldn't read today's spending ledger, so the payment was blocked — the limits can't be enforced without it. It clears with a fresh ledger tomorrow (UTC), or once the file is fixed".into(),
        ),
        "limit.unreadable_setting" => pick(
            "설정에서 한도를 읽지 못해 결제를 막았습니다. 설정에서 한도를 다시 저장해 주십시오".into(),
            "Payments are blocked because your limits couldn't be read. Save your limits again in Settings".into(),
        ),
        "limit.app_lock" => pick(
            "다른 Budu 가 같은 지갑을 쓰고 있지 않은지 확인하지 못해 결제를 막았습니다. ~/.budu/app.lock 을 만들 수 있는지(권한) 확인하고 앱을 다시 시작해 주십시오".into(),
            "Payments are blocked because Budu couldn't confirm it's the only copy using this wallet. Check that ~/.budu/app.lock can be created (permissions), then restart the app".into(),
        ),
        "precheck.limit.single" => {
            let (cap, unit) = two_args()?;
            pick(
                format!("승인 창 전 한도 검사 — 단일 거래 한도({cap} {unit})를 초과했습니다"),
                format!("Limit check before approval — Over the per-payment limit ({cap} {unit})"),
            )
        }
        "precheck.limit.daily" => {
            let (left, unit) = two_args()?;
            pick(
                format!("승인 창 전 한도 검사 — 오늘 한도를 초과했습니다 — 남은 한도 {left} {unit}"),
                format!("Limit check before approval — Over today's limit — {left} {unit} left"),
            )
        }
        "precheck.limit.unreadable_spend" => pick(
            "승인 창 전 한도 검사 — 오늘 쓴 금액 장부를 읽지 못해 결제를 막았습니다. 한도를 지킬 수 없어서입니다 — 내일(UTC) 새 장부로 풀리거나, 파일을 고치면 됩니다".into(),
            "Limit check before approval — Couldn't read today's spending ledger, so the payment was blocked — the limits can't be enforced without it. It clears with a fresh ledger tomorrow (UTC), or once the file is fixed".into(),
        ),
        "precheck.limit.unreadable_setting" => pick(
            "승인 창 전 한도 검사 — 설정에서 한도를 읽지 못해 결제를 막았습니다. 설정에서 한도를 다시 저장해 주십시오".into(),
            "Limit check before approval — Payments are blocked because your limits couldn't be read. Save your limits again in Settings".into(),
        ),
        "precheck.limit.invalid_amount" => pick(
            "승인 창 전 한도 검사 — 금액 형식이 올바르지 않습니다".into(),
            "Limit check before approval — Invalid amount format".into(),
        ),
        "lock.emergency" => pick(
            "긴급 잠금 (x402 서명)".into(),
            "Emergency lock (x402 signature)".into(),
        ),
        "precheck.legacy" => pick(
            "승인 창 전 지갑 검사 — 이 지갑은 옛 형식(이더리움 주소)이라 결제할 수 없었어요 — 부두 앱의 시드 백업에서 단어를 적어 두고 ~/.budu/wallet.enc 를 wallet.enc.old 로 이름을 바꾼 뒤 앱을 다시 열어 그 단어로 가져오면 돼요".into(),
            "Wallet check before approval — This wallet still uses the old format (an Ethereum address), so it couldn't pay — write down the words from Back up your words in the Budu app, rename ~/.budu/wallet.enc to wallet.enc.old, reopen the app, then import those words".into(),
        ),
        "precheck.agent.bad_sig" => pick(
            "승인 창 전 에이전트 검사 — 결제 요청의 에이전트 서명이 맞지 않습니다 — 누가 요청을 고쳤을 수 있어 처리하지 않았습니다. 아무것도 결제하지 않았습니다".into(),
            "Agent check before approval — The payment request's agent signature doesn't match — it may have been altered, so it wasn't processed. Nothing was paid".into(),
        ),
        "mandate.stale" => pick(
            "AI 예산 밖 — AI 예산이 이 AI의 예전 키에 묶여 있습니다(다시 등록한 뒤 AI 예산을 다시 서명하지 않았습니다)".into(),
            "Outside the mandate — the mandate is bound to this AI's previous key (it was re-registered without re-signing the mandate)".into(),
        ),
        "mandate.expired" => pick(
            "AI 예산 밖 — AI 예산 기간이 끝났습니다".into(),
            "Outside the mandate — the mandate has expired".into(),
        ),
        "mandate.seller" => pick(
            "AI 예산 밖 — AI 예산이 허용하지 않은 판매자입니다".into(),
            "Outside the mandate — this seller isn't allowed by the mandate".into(),
        ),
        "mandate.budget" => {
            let left = non_empty_rest()?;
            pick(
                format!("AI 예산 밖 — AI 예산을 넘습니다(남은 {left} USDC)"),
                format!("Outside the mandate — it's over the mandate budget ({left} USDC left)"),
            )
        }
        "mandate.daily" => {
            let left = non_empty_rest()?;
            pick(
                format!("AI 예산 밖 — AI 예산의 오늘 한도를 넘습니다(남은 {left} USDC)"),
                format!("Outside the mandate — it's over the mandate's daily limit ({left} USDC left today)"),
            )
        }
        "mandate.usage_unreadable" => pick(
            "AI 예산 밖 — 내역을 못 읽어 AI 예산 사용액을 셀 수 없습니다(AI 예산을 끝내고 새로 주면 다시 셉니다)".into(),
            "Outside the mandate — the history couldn't be read, so the mandate's spending can't be counted (end it and give a new one to start over)".into(),
        ),
        "mandate.archive_damaged" => {
            let path = non_empty_rest()?;
            pick(
                format!("AI 예산 밖 — 보관 파일({path})에 깨진 줄이 있습니다 — 그 줄을 고치거나 지우면 AI 예산 사용액을 다시 셉니다"),
                format!("Outside the mandate — the history archive ({path}) has a damaged line — fix or delete that line to count the mandate's spending again"),
            )
        }
        _ => return None,
    };
    Some(s)
}
