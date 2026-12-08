// 송금 트랜잭션 조립 · 자체 검증 · 서명 (SOL · USDC · 임의 SPL / Token-2022).

use super::*;

// ── 조립·검증·서명 ───────────────────────────────────────────────────────────────────────

pub(crate) fn push_compact_u16(out: &mut Vec<u8>, mut n: usize) {
    loop {
        let mut b = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(b);
            return;
        }
        b |= 0x80;
        out.push(b);
    }
}

/// 레거시 메시지: 헤더 [서명 1, 읽기전용 서명 0, 읽기전용 비서명 1] · 계정 [나, 받는 쪽, System] · 블록해시 ·
/// 명령 1개 = System Transfer(프로그램 2, 계정 [0, 1], 데이터 [2u32 LE, lamports u64 LE]).
pub(crate) fn build_message(from: &[u8; 32], to: &[u8; 32], lamports: u64, blockhash: &[u8; 32]) -> Result<Vec<u8>, String> {
    let system = parse_pubkey(SYSTEM_PROGRAM).expect("상수");
    if from == to {
        return Err("받는 주소가 내 주소".into());
    }
    if *to == system {
        return Err("받는 주소가 System Program".into());
    }
    if lamports == 0 {
        return Err("금액이 0".into());
    }
    let mut m = Vec::with_capacity(150);
    m.extend_from_slice(&[1, 0, 1]);
    push_compact_u16(&mut m, 3);
    m.extend_from_slice(from);
    m.extend_from_slice(to);
    m.extend_from_slice(&system);
    m.extend_from_slice(blockhash);
    push_compact_u16(&mut m, 1);
    m.push(2);
    push_compact_u16(&mut m, 2);
    m.extend_from_slice(&[0, 1]);
    push_compact_u16(&mut m, 12);
    m.extend_from_slice(&IX_TRANSFER.to_le_bytes());
    m.extend_from_slice(&lamports.to_le_bytes());
    Ok(m)
}

/// 만든 바이트를 다시 읽어 «내가 승인한 그 송금 하나뿐» 인지 본다 — 조립 코드가 틀려도 서명 전에 멈추게.
pub(crate) fn verify_message(m: &[u8], from: &[u8; 32], to: &[u8; 32], lamports: u64, blockhash: &[u8; 32]) -> Result<(), String> {
    if m.len() != 150 {
        return Err("메시지 길이".into());
    }
    if m[..4] != [1, 0, 1, 3] {
        return Err("헤더".into());
    }
    if &m[4..36] != from || &m[36..68] != to || m[68..100] != parse_pubkey(SYSTEM_PROGRAM).expect("상수") {
        return Err("계정".into());
    }
    if &m[100..132] != blockhash {
        return Err("블록해시".into());
    }
    if m[132..138] != [1, 2, 2, 0, 1, 12] {
        return Err("명령 모양".into());
    }
    if m[138..142] != IX_TRANSFER.to_le_bytes() || m[142..150] != lamports.to_le_bytes() {
        return Err("명령 데이터".into());
    }
    Ok(())
}

/// 조립 → 자체 검증 → 우선순위 수수료 적용 (서명 전 시뮬레이션에도 그대로 사용).
pub(crate) fn build_verified_transfer_message(from: &[u8; 32], to: &[u8; 32], lamports: u64, blockhash: &[u8; 32], p: Priority) -> Result<Vec<u8>, String> {
    let msg = build_message(from, to, lamports, blockhash)?;
    verify_message(&msg, from, to, lamports, blockhash)?;
    apply(msg, CU_SOL, p)
}

/// 조립 → 자체 검증 → (우선순위 수수료를 켰으면 붙이고 다시 검증) → 서명 → (트랜잭션 바이트, 서명).
#[cfg(test)]
pub(crate) fn sign_transfer(kp: &SolKeypair, to: &[u8; 32], lamports: u64, blockhash: &[u8; 32], p: Priority) -> Result<(Vec<u8>, [u8; 64]), String> {
    let from = kp.public_key();
    sign_message(kp, build_verified_transfer_message(&from, to, lamports, blockhash, p)?)
}

// ── SPL / Token-2022 조립·검증·서명 ───────────────────────────────────────────────────────

/// SPL / Token-2022 송금 메시지 입력.
pub(crate) struct TokenTransfer<'a> {
    pub(crate) from: &'a [u8; 32],
    pub(crate) from_account: &'a [u8; 32],
    pub(crate) to: &'a [u8; 32],
    pub(crate) mint: &'a [u8; 32],
    pub(crate) token_program: &'a str,
    pub(crate) decimals: u8,
    pub(crate) units: u64,
    pub(crate) blockhash: &'a [u8; 32],
}

pub(super) fn token_keys(t: &TokenTransfer<'_>) -> Result<UsdcKeys, String> {
    if t.token_program != solana::TOKEN_PROGRAM_ID && t.token_program != solana::TOKEN_2022_PROGRAM_ID {
        return Err("지원하지 않는 토큰 프로그램".into());
    }
    let to_s = encode_pubkey(t.to);
    let mint_s = encode_pubkey(t.mint);
    let to_ata = solana::associated_token_address_for_program(&to_s, &mint_s, t.token_program)
        .and_then(|a| parse_pubkey(&a))
        .ok_or_else(|| "ATA 파생".to_string())?;
    if *t.from_account == to_ata {
        return Err("보내는 계좌와 받는 계좌가 같음".into());
    }
    let c = |s: &str| parse_pubkey(s).expect("상수");
    Ok(UsdcKeys([
        *t.from,
        *t.from_account,
        to_ata,
        *t.to,
        *t.mint,
        c(SYSTEM_PROGRAM),
        c(t.token_program),
        c(solana::ASSOCIATED_TOKEN_PROGRAM_ID),
    ]))
}

#[cfg(test)]
pub(super) fn usdc_keys(from: &[u8; 32], to: &[u8; 32], mint: &[u8; 32]) -> Result<UsdcKeys, String> {
    let from_ata = solana::associated_token_address(&encode_pubkey(from), &encode_pubkey(mint))
        .and_then(|a| parse_pubkey(&a))
        .ok_or_else(|| "ATA 파생".to_string())?;
    token_keys(&TokenTransfer {
        from,
        from_account: &from_ata,
        to,
        mint,
        token_program: solana::TOKEN_PROGRAM_ID,
        decimals: 0,
        units: 1,
        blockhash: &[0; 32],
    })
}

fn check_token_inputs(t: &TokenTransfer<'_>) -> Result<(), String> {
    if t.from == t.to {
        return Err("받는 주소가 내 주소".into());
    }
    if t.units == 0 {
        return Err("금액이 0".into());
    }
    if !solana::is_on_curve(t.to) {
        return Err("받는 주소가 지갑 주소가 아님".into());
    }
    Ok(())
}

/// 헤더3 + 1 + 32×8 + 32 + 1 + (1+1+6+1+1) + (1+1+4+1+10) = 320
pub(super) const USDC_MSG_LEN: usize = 320;
/// 헤더3 + 1 + 32×5 + 32 + 1 + (1+1+4+1+10) = 214
pub(super) const USDC_TRANSFER_ONLY_MSG_LEN: usize = 214;

/// 레거시 메시지(계좌 생성 포함): CreateIdempotent + TransferChecked.
pub(crate) fn build_token_message(t: &TokenTransfer<'_>) -> Result<Vec<u8>, String> {
    check_token_inputs(t)?;
    let k = token_keys(t)?;
    let mut m = Vec::with_capacity(USDC_MSG_LEN);
    m.extend_from_slice(&[1, 0, 5]);
    push_compact_u16(&mut m, 8);
    for key in &k.0 {
        m.extend_from_slice(key);
    }
    m.extend_from_slice(t.blockhash);
    push_compact_u16(&mut m, 2);
    // ① ATA CreateIdempotent
    m.push(7);
    push_compact_u16(&mut m, 6);
    m.extend_from_slice(&[0, 2, 3, 4, 5, 6]);
    push_compact_u16(&mut m, 1);
    m.push(IX_ATA_CREATE_IDEMPOTENT);
    // ② Token TransferChecked
    m.push(6);
    push_compact_u16(&mut m, 4);
    m.extend_from_slice(&[1, 4, 2, 0]);
    push_compact_u16(&mut m, 10);
    m.push(IX_TRANSFER_CHECKED);
    m.extend_from_slice(&t.units.to_le_bytes());
    m.push(t.decimals);
    Ok(m)
}

pub(crate) fn verify_token_message(m: &[u8], t: &TokenTransfer<'_>) -> Result<(), String> {
    if m.len() != USDC_MSG_LEN {
        return Err("메시지 길이".into());
    }
    if m[..4] != [1, 0, 5, 8] {
        return Err("헤더".into());
    }
    let k = token_keys(t)?;
    for (i, key) in k.0.iter().enumerate() {
        if &m[4 + 32 * i..36 + 32 * i] != key {
            return Err(format!("계정 {i}"));
        }
    }
    if &m[260..292] != t.blockhash {
        return Err("블록해시".into());
    }
    if m[292..303] != [2, 7, 6, 0, 2, 3, 4, 5, 6, 1, IX_ATA_CREATE_IDEMPOTENT] {
        return Err("계좌 만들기 명령".into());
    }
    if m[303..310] != [6, 4, 1, 4, 2, 0, 10] || m[310] != IX_TRANSFER_CHECKED {
        return Err("송금 명령 모양".into());
    }
    if m[311..319] != t.units.to_le_bytes() || m[319] != t.decimals {
        return Err("송금 명령 데이터".into());
    }
    Ok(())
}

/// 레거시 메시지(계좌 생성 없음): TransferChecked 단독.
pub(crate) fn build_token_transfer_only_message(t: &TokenTransfer<'_>) -> Result<Vec<u8>, String> {
    check_token_inputs(t)?;
    let k = token_keys(t)?;
    let accounts = [k.0[0], k.0[1], k.0[2], k.0[4], k.0[6]];
    let mut m = Vec::with_capacity(USDC_TRANSFER_ONLY_MSG_LEN);
    m.extend_from_slice(&[1, 0, 2]);
    push_compact_u16(&mut m, 5);
    for key in &accounts {
        m.extend_from_slice(key);
    }
    m.extend_from_slice(t.blockhash);
    push_compact_u16(&mut m, 1);
    m.push(4);
    push_compact_u16(&mut m, 4);
    m.extend_from_slice(&[1, 3, 2, 0]);
    push_compact_u16(&mut m, 10);
    m.push(IX_TRANSFER_CHECKED);
    m.extend_from_slice(&t.units.to_le_bytes());
    m.push(t.decimals);
    Ok(m)
}

pub(crate) fn verify_token_transfer_only_message(m: &[u8], t: &TokenTransfer<'_>) -> Result<(), String> {
    if m.len() != USDC_TRANSFER_ONLY_MSG_LEN {
        return Err("메시지 길이".into());
    }
    if m[..4] != [1, 0, 2, 5] {
        return Err("헤더".into());
    }
    let k = token_keys(t)?;
    let accounts = [k.0[0], k.0[1], k.0[2], k.0[4], k.0[6]];
    for (i, key) in accounts.iter().enumerate() {
        if &m[4 + 32 * i..36 + 32 * i] != key {
            return Err(format!("계정 {i}"));
        }
    }
    if &m[164..196] != t.blockhash {
        return Err("블록해시".into());
    }
    if m[196..204] != [1, 4, 4, 1, 3, 2, 0, 10] || m[204] != IX_TRANSFER_CHECKED {
        return Err("송금 명령 모양".into());
    }
    if m[205..213] != t.units.to_le_bytes() || m[213] != t.decimals {
        return Err("송금 명령 데이터".into());
    }
    Ok(())
}

/// 조립 → 자체 검증 → 우선순위 수수료 적용 (서명 전 시뮬레이션에도 그대로 사용).
pub(crate) fn build_verified_token_message(
    t: &TokenTransfer<'_>,
    create_ata: bool,
    p: Priority,
) -> Result<Vec<u8>, String> {
    let msg = if create_ata {
        let m = build_token_message(t)?;
        verify_token_message(&m, t)?;
        m
    } else {
        let m = build_token_transfer_only_message(t)?;
        verify_token_transfer_only_message(&m, t)?;
        m
    };
    let is_2022 = t.token_program == solana::TOKEN_2022_PROGRAM_ID;
    apply(msg, token_cu(create_ata, is_2022), p)
}

/// 조립 → 자체 검증 → (우선순위 수수료) → 서명.
#[cfg(test)]
pub(crate) fn sign_token_transfer(
    kp: &SolKeypair,
    t: &TokenTransfer<'_>,
    create_ata: bool,
    p: Priority,
) -> Result<(Vec<u8>, [u8; 64]), String> {
    if kp.public_key() != *t.from {
        return Err("서명자 불일치".into());
    }
    sign_message(kp, build_verified_token_message(t, create_ata, p)?)
}

// ── USDC 래퍼 (기존 호출·테스트 호환) ─────────────────────────────────────────────────────

#[cfg(test)]
fn usdc_tx<'a>(from: &'a [u8; 32], from_ata: &'a [u8; 32], to: &'a [u8; 32], mint: &'a [u8; 32], decimals: u8, units: u64, blockhash: &'a [u8; 32]) -> TokenTransfer<'a> {
    TokenTransfer { from, from_account: from_ata, to, mint, token_program: solana::TOKEN_PROGRAM_ID, decimals, units, blockhash }
}

#[cfg(test)]
pub(crate) fn build_usdc_message(from: &[u8; 32], to: &[u8; 32], mint: &[u8; 32], decimals: u8, units: u64, blockhash: &[u8; 32]) -> Result<Vec<u8>, String> {
    let k = usdc_keys(from, to, mint)?;
    build_token_message(&usdc_tx(from, &k.0[1], to, mint, decimals, units, blockhash))
}

#[cfg(test)]
pub(crate) fn verify_usdc_message(m: &[u8], from: &[u8; 32], to: &[u8; 32], mint: &[u8; 32], decimals: u8, units: u64, blockhash: &[u8; 32]) -> Result<(), String> {
    let k = usdc_keys(from, to, mint)?;
    verify_token_message(m, &usdc_tx(from, &k.0[1], to, mint, decimals, units, blockhash))
}

#[cfg(test)]
pub(crate) fn sign_usdc_transfer(kp: &SolKeypair, to: &[u8; 32], mint: &[u8; 32], decimals: u8, units: u64, blockhash: &[u8; 32], p: Priority) -> Result<(Vec<u8>, [u8; 64]), String> {
    let from = kp.public_key();
    let k = usdc_keys(&from, to, mint)?;
    sign_token_transfer(kp, &usdc_tx(&from, &k.0[1], to, mint, decimals, units, blockhash), true, p)
}

#[cfg(test)]
pub(crate) fn build_usdc_transfer_only_message(from: &[u8; 32], to: &[u8; 32], mint: &[u8; 32], decimals: u8, units: u64, blockhash: &[u8; 32]) -> Result<Vec<u8>, String> {
    let k = usdc_keys(from, to, mint)?;
    build_token_transfer_only_message(&usdc_tx(from, &k.0[1], to, mint, decimals, units, blockhash))
}

#[cfg(test)]
pub(crate) fn verify_usdc_transfer_only_message(m: &[u8], from: &[u8; 32], to: &[u8; 32], mint: &[u8; 32], decimals: u8, units: u64, blockhash: &[u8; 32]) -> Result<(), String> {
    let k = usdc_keys(from, to, mint)?;
    verify_token_transfer_only_message(m, &usdc_tx(from, &k.0[1], to, mint, decimals, units, blockhash))
}

#[cfg(test)]
pub(crate) fn sign_usdc_transfer_only(kp: &SolKeypair, to: &[u8; 32], mint: &[u8; 32], decimals: u8, units: u64, blockhash: &[u8; 32], p: Priority) -> Result<(Vec<u8>, [u8; 64]), String> {
    let from = kp.public_key();
    let k = usdc_keys(&from, to, mint)?;
    sign_token_transfer(kp, &usdc_tx(&from, &k.0[1], to, mint, decimals, units, blockhash), false, p)
}

pub(crate) fn sign_message(kp: &SolKeypair, msg: Vec<u8>) -> Result<(Vec<u8>, [u8; 64]), String> {
    let sig = kp.sign(&msg);
    if !kp.verify(&msg, &sig) {
        return Err("서명 확인 실패".into());
    }
    let mut tx = Vec::with_capacity(1 + 64 + msg.len());
    push_compact_u16(&mut tx, 1);
    tx.extend_from_slice(&sig);
    tx.extend_from_slice(&msg);
    Ok((tx, sig))
}
