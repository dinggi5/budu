// 우선순위 수수료 — 네트워크가 붐빌 때 송금이 밀리거나 버려지지 않게 수수료를 조금 더 낸다.
//
// 설정에서 고른 단계(없음 · 보통 · 빠름)에 따라, 조립과 자체 검증을 마친 송금 메시지(SOL · USDC)에
// Compute Budget 명령 둘을 붙인다 — SetComputeUnitLimit(쓸 연산량 상한) · SetComputeUnitPrice(연산량 1 당 가격).
// 더 내는 돈 = 상한 × 가격 ÷ 1,000,000 (올림). 상한도 가격도 코드 상수라 «시트에 보인 수수료 = 실제 수수료» 다.
// RPC 가 알려 주는 최근 시세를 쓰지 않는 이유: 이상한 RPC 가 값을 부풀려도 지갑이 더 내지 않고,
// 시트를 본 뒤 서명할 때 값이 달라지지 않는다.
//
// «없음» 이면 아무것도 붙이지 않는다 — 메시지가 이 기능이 생기기 전과 한 바이트도 다르지 않다.
// x402 결제는 수수료를 facilitator 가 내고 명령 구성이 규격으로 정해져 있어 이 길을 타지 않는다.

use super::*;

/// Compute Budget 프로그램.
pub(crate) const COMPUTE_BUDGET_PROGRAM: &str = "ComputeBudget111111111111111111111111111111";
const IX_SET_UNIT_LIMIT: u8 = 2;
const IX_SET_UNIT_PRICE: u8 = 3;
/// 붙이면 늘어나는 바이트 — 프로그램 주소 32 + 상한 명령 8 + 가격 명령 12.
pub(super) const PRIORITY_EXTRA_LEN: usize = 52;

// 연산량 상한 — 실제로 쓰는 양보다 넉넉히 잡는다(모자라면 송금이 실패하고 수수료만 나간다).
// 괄호 안은 시뮬레이션으로 잰 값(2026-12). 토큰 프로그램이 바뀌어 더 들게 되어도 버티도록 여유를 크게 둔다.
/// SOL: System Transfer 150 + Compute Budget 명령 둘 300 (실측 450).
pub(crate) const CU_SOL: u32 = 2_000;
/// USDC(받는 쪽 계좌가 이미 있음): TransferChecked + Compute Budget 명령 둘 (실측 405).
pub(crate) const CU_USDC: u32 = 20_000;
/// USDC(받는 쪽 계좌 만들기 포함): 계좌가 이미 있으면 약 6천, 새로 만들면 약 1.4만부터 — 계좌 주소를 찾는 반복
/// 한 번마다 1,500 씩 더 든다(반복 11번인 주소에서 약 3만).
pub(crate) const CU_USDC_CREATE: u32 = 80_000;
/// Token-2022 송금 연산량 상한 — 확장(ImmutableOwner·TransferFee 등) 오버헤드 여유 포함.
pub(crate) const CU_TOKEN_2022: u32 = 40_000;
pub(crate) const CU_TOKEN_2022_CREATE: u32 = 100_000;

/// 우선순위 수수료 단계.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Priority {
    Off,
    Normal,
    Fast,
}

impl Priority {
    /// 설정 값("off" · "normal" · "fast") → 단계. 모르는 값은 None.
    pub(crate) fn parse(s: &str) -> Option<Priority> {
        match s {
            "off" => Some(Priority::Off),
            "normal" => Some(Priority::Normal),
            "fast" => Some(Priority::Fast),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Priority::Off => "off",
            Priority::Normal => "normal",
            Priority::Fast => "fast",
        }
    }

    /// 지금 설정의 단계 — 모르는 값은 «없음»(더 내지 않는 쪽).
    pub(crate) fn current() -> Priority {
        Priority::parse(&crate::settings::read_settings().priority_fee).unwrap_or(Priority::Off)
    }

    /// 연산량 1 당 가격(백만분의 1 lamport).
    pub(super) fn price(self) -> u64 {
        match self {
            Priority::Off => 0,
            Priority::Normal => 50_000,
            Priority::Fast => 1_000_000,
        }
    }

    /// 연산량 상한 `cu` 에 이 단계가 더 내는 lamports — 런타임과 같은 올림 계산.
    pub(crate) fn extra(self, cu: u32) -> u64 {
        (cu as u64 * self.price()).div_ceil(1_000_000)
    }
}

/// SPL / Token-2022 송금의 연산량 상한.
pub(crate) fn token_cu(create: bool, token_2022: bool) -> u32 {
    match (create, token_2022) {
        (true, true) => CU_TOKEN_2022_CREATE,
        (false, true) => CU_TOKEN_2022,
        (true, false) => CU_USDC_CREATE,
        (false, false) => CU_USDC,
    }
}

/// SOL 송금의 수수료(기본 + 우선순위).
pub(crate) fn sol_fee(p: Priority) -> u64 {
    FEE_LAMPORTS + p.extra(CU_SOL)
}

/// USDC 송금의 수수료(기본 + 우선순위).
pub(crate) fn usdc_fee(p: Priority, create: bool) -> u64 {
    token_fee(p, create, false)
}

/// SPL / Token-2022 송금의 수수료(기본 + 우선순위).
pub(crate) fn token_fee(p: Priority, create: bool, token_2022: bool) -> u64 {
    FEE_LAMPORTS + p.extra(token_cu(create, token_2022))
}

/// 검증을 마친 송금 메시지 `base` 에 Compute Budget 명령 둘을 붙인다.
/// 프로그램 주소는 계정 표 **맨 끝**(읽기 전용 · 서명 없음)에 넣는다 — 원래 명령이 가리키는 계정 번호가 하나도 안 바뀐다.
/// 명령은 맨 앞에 둔다(상한 → 가격 → 원래 명령들). 계정이 없는 명령이라 [프로그램 번호, 계정 0개, 데이터 길이, 데이터].
pub(crate) fn with_priority(base: &[u8], cu: u32, price: u64) -> Result<Vec<u8>, String> {
    // 우리 송금 메시지는 계정 수 · 명령 수가 작아 길이 칸이 한 바이트다(127 이하) — 그 가정을 벗어나면 멈춘다.
    let n = *base.get(3).ok_or("메시지 길이")? as usize;
    let keys_end = 4 + 32 * n;
    let ix_at = keys_end + 32; // 블록해시 다음 = 명령 수 칸
    if n == 0 || n > 126 || base.len() <= ix_at || base[ix_at] > 125 || base[2] == u8::MAX {
        return Err("메시지 모양".into());
    }
    let program = parse_pubkey(COMPUTE_BUDGET_PROGRAM).expect("상수");
    let mut m = Vec::with_capacity(base.len() + PRIORITY_EXTRA_LEN);
    m.extend_from_slice(&[base[0], base[1], base[2] + 1, n as u8 + 1]);
    m.extend_from_slice(&base[4..keys_end]);
    m.extend_from_slice(&program);
    m.extend_from_slice(&base[keys_end..ix_at]);
    m.push(base[ix_at] + 2);
    m.extend_from_slice(&[n as u8, 0, 5, IX_SET_UNIT_LIMIT]);
    m.extend_from_slice(&cu.to_le_bytes());
    m.extend_from_slice(&[n as u8, 0, 9, IX_SET_UNIT_PRICE]);
    m.extend_from_slice(&price.to_le_bytes());
    m.extend_from_slice(&base[ix_at + 1..]);
    Ok(m)
}

/// 붙인 결과를 다시 읽어 «원래 메시지 + 그 두 명령뿐» 인지 본다 — 붙이는 코드가 틀려도 서명 전에 멈추게.
/// `base` 는 종류별 자체 검증(verify_message 등)을 이미 통과한 바이트다.
pub(crate) fn verify_priority(m: &[u8], base: &[u8], cu: u32, price: u64) -> Result<(), String> {
    let n = *base.get(3).ok_or("메시지 길이")? as usize;
    let keys_end = 4 + 32 * n;
    let ix_at = keys_end + 32;
    if n > 126 || base.len() <= ix_at || m.len() != base.len() + PRIORITY_EXTRA_LEN {
        return Err("메시지 길이".into());
    }
    // 헤더: 서명 수 · 읽기 전용 서명 수는 그대로, 읽기 전용 비서명과 계정 수만 하나씩 늘었다.
    if m[..2] != base[..2] || m[2] as usize != base[2] as usize + 1 || m[3] as usize != n + 1 {
        return Err("헤더".into());
    }
    if m[4..keys_end] != base[4..keys_end] {
        return Err("계정".into());
    }
    if m[keys_end..keys_end + 32] != parse_pubkey(COMPUTE_BUDGET_PROGRAM).expect("상수") {
        return Err("프로그램".into());
    }
    let at = ix_at + 32; // 붙인 메시지의 명령 수 칸
    if m[keys_end + 32..at] != base[keys_end..ix_at] {
        return Err("블록해시".into());
    }
    if base[ix_at] > 125 || m[at] != base[ix_at] + 2 {
        return Err("명령 수".into());
    }
    if m[at + 1..at + 5] != [n as u8, 0, 5, IX_SET_UNIT_LIMIT] || m[at + 5..at + 9] != cu.to_le_bytes() {
        return Err("연산량 상한 명령".into());
    }
    if m[at + 9..at + 13] != [n as u8, 0, 9, IX_SET_UNIT_PRICE] || m[at + 13..at + 21] != price.to_le_bytes() {
        return Err("가격 명령".into());
    }
    if m[at + 21..] != base[ix_at + 1..] {
        return Err("원래 명령".into());
    }
    Ok(())
}

/// 단계가 «없음» 이 아니면 명령을 붙이고, 붙인 결과를 다시 검증한다(조립 → 자체 검증을 한 번 더).
pub(super) fn apply(base: Vec<u8>, cu: u32, p: Priority) -> Result<Vec<u8>, String> {
    if p == Priority::Off {
        return Ok(base);
    }
    let m = with_priority(&base, cu, p.price())?;
    verify_priority(&m, &base, cu, p.price())?;
    Ok(m)
}
