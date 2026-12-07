// 금액 — 문자열 → 최소 단위, 잔액으로 보낼 수 있는지.

use super::*;

// ── 금액 ─────────────────────────────────────────────────────────────────────────────────

/// "0.5" → 500_000_000 lamports. 숫자·점만, 소수 9자리까지, 0 보다 커야 한다 (순수 — 테스트용).
pub(crate) fn parse_sol(s: &str) -> Result<u64, String> {
    parse_amount(s, SOL_DECIMALS, "SOL")
}

/// "1.5" → 1_500_000 (USDC 6자리).
pub(crate) fn parse_usdc(s: &str, decimals: u8) -> Result<u64, String> {
    parse_amount(s, decimals as u32, "USDC")
}

fn parse_amount(s: &str, decimals: u32, unit: &str) -> Result<u64, String> {
    let bad = || -> String {
        tf!(
            "{unit} 금액을 숫자로 적어 주십시오 (소수 {decimals}자리까지)",
            "Enter the {unit} amount as a number (up to {decimals} decimals)"
        )
    };
    let s = s.trim();
    let (int, frac) = s.split_once('.').unwrap_or((s, ""));
    if (int.is_empty() && frac.is_empty())
        || !int.bytes().all(|b| b.is_ascii_digit())
        || !frac.bytes().all(|b| b.is_ascii_digit())
        || frac.len() > decimals as usize
    {
        return Err(bad());
    }
    let int: u64 = if int.is_empty() { 0 } else { int.parse().map_err(|_| bad())? };
    let mut f = frac.to_string();
    while f.len() < decimals as usize {
        f.push('0');
    }
    let frac: u64 = if f.is_empty() { 0 } else { f.parse().map_err(|_| bad())? };
    let v = int
        .checked_mul(10u64.pow(decimals))
        .and_then(|x| x.checked_add(frac))
        .ok_or_else(bad)?;
    if v == 0 {
        return Err(ts!("0보다 큰 금액이어야 합니다", "The amount must be greater than 0").into());
    }
    Ok(v)
}

/// 잔액·받는 계정으로 이 송금이 체인에서 받아들여질지 미리 본다 (순수 — 테스트용).
/// 런타임 규칙: 보내고 남는 SOL 은 0 이거나 rent 면제 최소 이상, 아직 없는 계정에 처음 보내는 SOL 도 그 최소 이상.
/// `fee` = 이 송금의 수수료(기본 + 우선순위 — `sol_fee`).
pub(crate) fn check_amounts(balance: u64, lamports: u64, to_exists: bool, rent: &Rent, fee: u64) -> Result<(), String> {
    let min = solana::format_units(rent.sys, SOL_DECIMALS as u8);
    let need = lamports.checked_add(fee).ok_or("overflow")?;
    if need > balance {
        let fee = solana::format_units(fee, 9);
        let need = solana::format_units(need, 9);
        let have = solana::format_units(balance, 9);
        return Err(tf!(
            "SOL 이 모자랍니다 — 수수료 {fee} SOL 까지 {need} SOL 이 필요한데 {have} SOL 이 있습니다",
            "Not enough SOL — this needs {need} SOL including the {fee} SOL fee, and you have {have} SOL"
        ));
    }
    let rest = balance - need;
    if rest != 0 && rest < rent.sys {
        return Err(tf!(
            "보내고 남는 SOL 이 너무 적습니다 — 전부 보내거나 {min} SOL 이상 남겨 주십시오",
            "That would leave too little SOL — send all of it, or keep at least {min} SOL"
        ));
    }
    if !to_exists && lamports < rent.sys {
        return Err(tf!(
            "처음 쓰는 주소에는 {min} SOL 이상 보내야 합니다 (솔라나 계정 최소 잔액)",
            "A brand-new address needs at least {min} SOL (Solana's minimum account balance)"
        ));
    }
    Ok(())
}

/// USDC 송금에 필요한 SOL — 수수료(`usdc_fee`) + (받는 쪽 USDC 계좌가 없으면) 그 계좌 렌트.
pub(crate) fn usdc_sol_need(fee: u64, to_ata_exists: bool, rent: &Rent) -> u64 {
    fee + if to_ata_exists { 0 } else { rent.ata }
}

/// 확인 화면에서 본 SOL 비용(수수료 · 계좌 만들기 값)보다 실제 비용이 커졌으면 멈춘다 —
/// 시트를 연 뒤 받는 쪽 계좌가 없어졌거나 우선순위 수수료 단계가 올라간 경우다. 싸진 쪽은 그대로 보낸다.
pub(crate) fn check_quoted(actual: u64, quoted: Option<u64>) -> Result<(), String> {
    match quoted {
        Some(max) if actual > max => Err(ts!(
            "확인 화면에서 본 수수료·계좌 생성 비용보다 실제 비용이 커져 보내지 않았습니다 — 시트를 다시 열어 비용을 확인하십시오.",
            "The required SOL fee/rent rose above the quoted amount you reviewed, so nothing was sent — reopen the sheet to review the updated cost."
        )
        .into()),
        _ => Ok(()),
    }
}

/// USDC 송금이 체인에서 받아들여질지 미리 본다 (순수 — 테스트용).
/// USDC 는 내 USDC 잔액 안에서, SOL 은 수수료(+새 계좌 렌트)만큼 있어야 하고, 내고 남는 SOL 은 0 이거나 rent 면제 최소 이상.
pub(crate) fn check_usdc_amounts(
    sol: u64,
    usdc: u64,
    units: u64,
    to_ata_exists: bool,
    decimals: u8,
    rent: &Rent,
    fee: u64,
) -> Result<(), String> {
    if units > usdc {
        let need = solana::format_units(units, decimals);
        let have = solana::format_units(usdc, decimals);
        return Err(tf!(
            "USDC 가 모자랍니다 — {need} USDC 를 보내려는데 {have} USDC 가 있습니다",
            "Not enough USDC — you're sending {need} USDC and have {have} USDC"
        ));
    }
    let need = usdc_sol_need(fee, to_ata_exists, rent);
    if need > sol {
        let need_s = solana::format_units(need, 9);
        return Err(if to_ata_exists {
            tf!(
                "USDC 를 보내려면 수수료로 SOL 이 {need_s} 필요합니다 — 받기로 SOL 을 채우십시오",
                "Sending USDC needs {need_s} SOL for the fee — top up SOL with Receive"
            )
        } else {
            tf!(
                "USDC 를 보내려면 SOL 이 {need_s} 필요합니다 — 받는 쪽에 USDC 계좌가 없어 만들어 주는 값이 들어요. 받기로 SOL 을 채우십시오",
                "Sending USDC needs {need_s} SOL — the recipient has no USDC account yet, so this pays to open one. Top up SOL with Receive"
            )
        });
    }
    let rest = sol - need;
    if rest != 0 && rest < rent.sys {
        let min = solana::format_units(rent.sys + need, 9);
        return Err(tf!(
            "보내고 남는 SOL 이 너무 적습니다 — SOL 이 {min} 이상 있어야 합니다. 받기로 SOL 을 채우십시오",
            "That would leave too little SOL — you need at least {min} SOL. Top up SOL with Receive"
        ));
    }
    Ok(())
}
