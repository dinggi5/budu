// 송금 트랜잭션 조립 · 자체 검증 · 서명 (SOL 과 USDC).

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
    // 고정 길이: 헤더3 + 1 + 32*3 + 32 + 1 + 1 + 1 + 2 + 1 + 12 = 150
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

/// 조립 → 자체 검증 → (우선순위 수수료를 켰으면 붙이고 다시 검증) → 서명 → (트랜잭션 바이트, 서명).
pub(crate) fn sign_transfer(kp: &SolKeypair, to: &[u8; 32], lamports: u64, blockhash: &[u8; 32], p: Priority) -> Result<(Vec<u8>, [u8; 64]), String> {
    let from = kp.public_key();
    let msg = build_message(&from, to, lamports, blockhash)?;
    verify_message(&msg, &from, to, lamports, blockhash)?;
    sign_message(kp, apply(msg, CU_SOL, p)?)
}

// ── USDC 조립·검증·서명 ──────────────────────────────────────────────────────────────────

pub(super) fn usdc_keys(from: &[u8; 32], to: &[u8; 32], mint: &[u8; 32]) -> Result<UsdcKeys, String> {
    let from_s = encode_pubkey(from);
    let to_s = encode_pubkey(to);
    let mint_s = encode_pubkey(mint);
    let ata = |owner: &str| -> Result<[u8; 32], String> {
        solana::associated_token_address(owner, &mint_s)
            .and_then(|a| parse_pubkey(&a))
            .ok_or_else(|| "ATA 파생".to_string())
    };
    let c = |s: &str| parse_pubkey(s).expect("상수");
    Ok(UsdcKeys([
        *from,
        ata(&from_s)?,
        ata(&to_s)?,
        *to,
        *mint,
        c(SYSTEM_PROGRAM),
        c(solana::TOKEN_PROGRAM_ID),
        c(solana::ASSOCIATED_TOKEN_PROGRAM_ID),
    ]))
}

/// 레거시 메시지: 헤더 [서명 1, 읽기전용 서명 0, 읽기전용 비서명 5] · 계정 8 · 블록해시 · 명령 2개
///   ① ATA CreateIdempotent(프로그램 7, 계정 [0 내는 쪽, 2 계좌, 3 주인, 4 민트, 5 System, 6 Token], 데이터 [1])
///   ② Token TransferChecked(프로그램 6, 계정 [1 보내는 계좌, 4 민트, 2 받는 계좌, 0 권한], 데이터 [12, 금액 u64 LE, decimals])
pub(crate) fn build_usdc_message(
    from: &[u8; 32],
    to: &[u8; 32],
    mint: &[u8; 32],
    decimals: u8,
    units: u64,
    blockhash: &[u8; 32],
) -> Result<Vec<u8>, String> {
    if from == to {
        return Err("받는 주소가 내 주소".into());
    }
    if units == 0 {
        return Err("금액이 0".into());
    }
    // 받는 쪽은 개인키가 있을 수 있는 지갑 주소여야 한다 — PDA·토큰 계좌 주소를 «지갑» 으로 넣는 실수를 막는다.
    if !solana::is_on_curve(to) {
        return Err("받는 주소가 지갑 주소가 아님".into());
    }
    let k = usdc_keys(from, to, mint)?;
    let mut m = Vec::with_capacity(USDC_MSG_LEN);
    m.extend_from_slice(&[1, 0, 5]);
    push_compact_u16(&mut m, 8);
    for key in &k.0 {
        m.extend_from_slice(key);
    }
    m.extend_from_slice(blockhash);
    push_compact_u16(&mut m, 2);
    // ①
    m.push(7);
    push_compact_u16(&mut m, 6);
    m.extend_from_slice(&[0, 2, 3, 4, 5, 6]);
    push_compact_u16(&mut m, 1);
    m.push(IX_ATA_CREATE_IDEMPOTENT);
    // ②
    m.push(6);
    push_compact_u16(&mut m, 4);
    m.extend_from_slice(&[1, 4, 2, 0]);
    push_compact_u16(&mut m, 10);
    m.push(IX_TRANSFER_CHECKED);
    m.extend_from_slice(&units.to_le_bytes());
    m.push(decimals);
    Ok(m)
}

/// 헤더3 + 1 + 32×8 + 32 + 1 + (1+1+6+1+1) + (1+1+4+1+10) = 320
pub(super) const USDC_MSG_LEN: usize = 320;

/// 만든 바이트를 다시 읽어 «내가 승인한 그 USDC 송금 하나뿐» 인지 본다. 계정 표는 조립과 같은 파생 함수로 다시 만들어 대조한다
/// (조립 코드의 순서·플래그·명령 바이트 실수를 잡는다). 파생 자체의 정답은 테스트가 체인에서 읽은 실제 ATA 로 고정한다.
pub(crate) fn verify_usdc_message(
    m: &[u8],
    from: &[u8; 32],
    to: &[u8; 32],
    mint: &[u8; 32],
    decimals: u8,
    units: u64,
    blockhash: &[u8; 32],
) -> Result<(), String> {
    if m.len() != USDC_MSG_LEN {
        return Err("메시지 길이".into());
    }
    if m[..4] != [1, 0, 5, 8] {
        return Err("헤더".into());
    }
    let k = usdc_keys(from, to, mint)?;
    for (i, key) in k.0.iter().enumerate() {
        let at = 4 + 32 * i;
        if &m[at..at + 32] != key {
            return Err(format!("계정 {i}"));
        }
    }
    // 받는 쪽 계좌가 「받는 지갑 + 이 민트」 의 ATA 이고, 보내는 계좌가 「나 + 이 민트」 의 ATA 인지는 위 파생 대조가 본다.
    if &m[260..292] != blockhash {
        return Err("블록해시".into());
    }
    if m[292..303] != [2, 7, 6, 0, 2, 3, 4, 5, 6, 1, IX_ATA_CREATE_IDEMPOTENT] {
        return Err("계좌 만들기 명령".into());
    }
    if m[303..310] != [6, 4, 1, 4, 2, 0, 10] || m[310] != IX_TRANSFER_CHECKED {
        return Err("송금 명령 모양".into());
    }
    if m[311..319] != units.to_le_bytes() || m[319] != decimals {
        return Err("송금 명령 데이터".into());
    }
    Ok(())
}

/// 조립 → 자체 검증 → 서명 → (트랜잭션 바이트, 서명).
pub(crate) fn sign_usdc_transfer(
    kp: &SolKeypair,
    to: &[u8; 32],
    mint: &[u8; 32],
    decimals: u8,
    units: u64,
    blockhash: &[u8; 32],
    p: Priority,
) -> Result<(Vec<u8>, [u8; 64]), String> {
    let from = kp.public_key();
    let msg = build_usdc_message(&from, to, mint, decimals, units, blockhash)?;
    verify_usdc_message(&msg, &from, to, mint, decimals, units, blockhash)?;
    sign_message(kp, apply(msg, usdc_cu(true), p)?)
}

/// 수수료만 승인한 USDC 송금용(계좌 생성 없음): 헤더 [1, 0, 2] · 계정 5 [나, 내 ATA, 받는 ATA, 민트, Token] · 명령 1개 `TransferChecked`.
/// 받는 쪽이 견적 뒤 계좌를 닫았더라도 승인 없이 렌트를 대신 내지 않도록 CreateIdempotent 를 빼고 조립한다.
/// 헤더3 + 1 + 32×5 + 32 + 1 + (1+1+4+1+10) = 214
pub(super) const USDC_TRANSFER_ONLY_MSG_LEN: usize = 214;

pub(crate) fn build_usdc_transfer_only_message(
    from: &[u8; 32],
    to: &[u8; 32],
    mint: &[u8; 32],
    decimals: u8,
    units: u64,
    blockhash: &[u8; 32],
) -> Result<Vec<u8>, String> {
    if from == to {
        return Err("받는 주소가 내 주소".into());
    }
    if units == 0 {
        return Err("금액이 0".into());
    }
    if !solana::is_on_curve(to) {
        return Err("받는 주소가 지갑 주소가 아님".into());
    }
    let k = usdc_keys(from, to, mint)?;
    let accounts = [k.0[0], k.0[1], k.0[2], k.0[4], k.0[6]];
    let mut m = Vec::with_capacity(USDC_TRANSFER_ONLY_MSG_LEN);
    m.extend_from_slice(&[1, 0, 2]);
    push_compact_u16(&mut m, 5);
    for key in &accounts {
        m.extend_from_slice(key);
    }
    m.extend_from_slice(blockhash);
    push_compact_u16(&mut m, 1);
    m.push(4); // Token Program
    push_compact_u16(&mut m, 4);
    m.extend_from_slice(&[1, 3, 2, 0]);
    push_compact_u16(&mut m, 10);
    m.push(IX_TRANSFER_CHECKED);
    m.extend_from_slice(&units.to_le_bytes());
    m.push(decimals);
    Ok(m)
}

pub(crate) fn verify_usdc_transfer_only_message(
    m: &[u8],
    from: &[u8; 32],
    to: &[u8; 32],
    mint: &[u8; 32],
    decimals: u8,
    units: u64,
    blockhash: &[u8; 32],
) -> Result<(), String> {
    if m.len() != USDC_TRANSFER_ONLY_MSG_LEN {
        return Err("메시지 길이".into());
    }
    if m[..4] != [1, 0, 2, 5] {
        return Err("헤더".into());
    }
    let k = usdc_keys(from, to, mint)?;
    let accounts = [k.0[0], k.0[1], k.0[2], k.0[4], k.0[6]];
    for (i, key) in accounts.iter().enumerate() {
        let at = 4 + 32 * i;
        if &m[at..at + 32] != key {
            return Err(format!("계정 {i}"));
        }
    }
    if &m[164..196] != blockhash {
        return Err("블록해시".into());
    }
    if m[196..204] != [1, 4, 4, 1, 3, 2, 0, 10] || m[204] != IX_TRANSFER_CHECKED {
        return Err("송금 명령 모양".into());
    }
    if m[205..213] != units.to_le_bytes() || m[213] != decimals {
        return Err("송금 명령 데이터".into());
    }
    Ok(())
}

pub(crate) fn sign_usdc_transfer_only(
    kp: &SolKeypair,
    to: &[u8; 32],
    mint: &[u8; 32],
    decimals: u8,
    units: u64,
    blockhash: &[u8; 32],
    p: Priority,
) -> Result<(Vec<u8>, [u8; 64]), String> {
    let from = kp.public_key();
    let msg = build_usdc_transfer_only_message(&from, to, mint, decimals, units, blockhash)?;
    verify_usdc_transfer_only_message(&msg, &from, to, mint, decimals, units, blockhash)?;
    sign_message(kp, apply(msg, usdc_cu(false), p)?)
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
