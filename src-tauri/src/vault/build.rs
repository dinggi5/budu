// Squads v4 트랜잭션 조립 · 자체 검증 · 서명.
//
// 결제·송금 코어와 같은 원칙: «조립 → 만든 바이트를 독립 파서로 다시 읽어 자체 검증 → 서명».
//   1. `sign_spending_limit_use`: 금고 → 부두 지갑 USDC 충전 (`spending_limit_use`, 필요 시 `ATA::CreateIdempotent` 선행)
//   2. `sign_create_devnet_vault`: 데브넷 테스트 금고 생성 (`multisig_create_v2` + `multisig_add_spending_limit` + 금고 USDC ATA 생성)

use super::msg::*;
use super::protocol::*;
use crate::keys::SolKeypair;
use crate::send::SYSTEM_PROGRAM;
use crate::solana::{self, parse_pubkey};

// ── 1. 금고 충전: spending_limit_use ─────────────────────────────────────────────────────

pub(crate) struct TopupTxParams {
    pub(crate) multisig: [u8; 32],
    pub(crate) spending_limit: [u8; 32],
    pub(crate) vault: [u8; 32],
    pub(crate) member_and_dest: [u8; 32],
    pub(crate) mint: [u8; 32],
    pub(crate) decimals: u8,
    pub(crate) units: u64,
    pub(crate) create_dest_ata: bool,
    pub(crate) blockhash: [u8; 32],
}

pub(crate) fn build_spending_limit_use_message(p: &TopupTxParams) -> Result<Vec<u8>, String> {
    if p.units == 0 {
        return Err("금액이 0".into());
    }
    if !solana::is_on_curve(&p.member_and_dest) {
        return Err("받는 지갑 주소가 곡선 위 키가 아님".into());
    }
    let squads = squads_program_id();
    let token = parse_pubkey(solana::TOKEN_PROGRAM_ID).expect("상수");
    let vault_ata = derive_usdc_ata(&p.vault, &p.mint)?;
    let dest_ata = derive_usdc_ata(&p.member_and_dest, &p.mint)?;

    let mut data = Vec::with_capacity(18);
    data.extend_from_slice(&DISC_IX_SPENDING_LIMIT_USE);
    data.extend_from_slice(&p.units.to_le_bytes());
    data.push(p.decimals);
    data.push(0u8); // memo: None

    let use_ix = RawIx {
        program: squads,
        accounts: vec![
            AccountMeta { pubkey: p.multisig, signer: false, writable: false },
            AccountMeta { pubkey: p.member_and_dest, signer: true, writable: true },
            AccountMeta { pubkey: p.spending_limit, signer: false, writable: true },
            AccountMeta { pubkey: p.vault, signer: false, writable: true },
            AccountMeta { pubkey: p.member_and_dest, signer: false, writable: true },
            AccountMeta { pubkey: squads, signer: false, writable: false }, // system_program = None
            AccountMeta { pubkey: p.mint, signer: false, writable: false },
            AccountMeta { pubkey: vault_ata, signer: false, writable: true },
            AccountMeta { pubkey: dest_ata, signer: false, writable: true },
            AccountMeta { pubkey: token, signer: false, writable: false },
        ],
        data,
    };

    let mut ixs = Vec::with_capacity(2);
    if p.create_dest_ata {
        ixs.push(ata_create_idempotent_ix(p.member_and_dest, p.member_and_dest, p.mint)?);
    }
    ixs.push(use_ix);
    compile_legacy_message(&p.member_and_dest, &p.blockhash, &ixs)
}

/// 만든 바이트를 다시 읽어 «내가 승인한 Squads 금고 → 내 부두 지갑 USDC 충전뿐» 인지 검증한다.
pub(crate) fn verify_spending_limit_use_message(m: &[u8], p: &TopupTxParams) -> Result<(), String> {
    let pm = parse_legacy_message(m)?;
    if pm.num_req_sigs != 1 || pm.num_ro_signed != 0 {
        return Err("서명자 수".into());
    }
    if pm.keys.first() != Some(&p.member_and_dest) {
        return Err("수수료 지불자".into());
    }
    if pm.blockhash != p.blockhash {
        return Err("블록해시".into());
    }
    let expected_ixs = if p.create_dest_ata { 2 } else { 1 };
    if pm.ixs.len() != expected_ixs {
        return Err("명령 개수".into());
    }
    let squads = squads_program_id();
    let system = parse_pubkey(SYSTEM_PROGRAM).expect("상수");
    let token = parse_pubkey(solana::TOKEN_PROGRAM_ID).expect("상수");
    let ata_prog = parse_pubkey(solana::ASSOCIATED_TOKEN_PROGRAM_ID).expect("상수");
    let vault_ata = derive_usdc_ata(&p.vault, &p.mint)?;
    let dest_ata = derive_usdc_ata(&p.member_and_dest, &p.mint)?;

    // 전체 계정 표와 쓰기 권한 집합을 정확히 대조 — 미등록 계정·예상 밖 쓰기 권한을 차단한다.
    let expected_w = [p.member_and_dest, p.spending_limit, p.vault, vault_ata, dest_ata];
    let mut expected_ro = vec![p.multisig, p.mint, squads, token];
    if p.create_dest_ata {
        expected_ro.push(system);
        expected_ro.push(ata_prog);
    }
    if pm.keys.len() != expected_w.len() + expected_ro.len() {
        return Err("계정 목록 크기".into());
    }
    for k in &pm.keys {
        if expected_w.contains(k) {
            if !pm.is_writable(k) {
                return Err("쓰기 권한 누락".into());
            }
        } else if expected_ro.contains(k) {
            if pm.is_writable(k) {
                return Err("읽기 전용 계정이 쓰기 가능".into());
            }
        } else {
            return Err("허용되지 않은 계정 포함".into());
        }
    }

    if p.create_dest_ata {
        let ix0 = &pm.ixs[0];
        if ix0.program != ata_prog
            || ix0.accounts != [p.member_and_dest, dest_ata, p.member_and_dest, p.mint, system, token]
            || ix0.data != [IX_ATA_CREATE_IDEMPOTENT]
        {
            return Err("ATA 생성 명령".into());
        }
    }
    let use_ix = pm.ixs.last().ok_or("충전 명령 없음")?;
    let expected_accounts = [
        p.multisig,
        p.member_and_dest,
        p.spending_limit,
        p.vault,
        p.member_and_dest,
        squads,
        p.mint,
        vault_ata,
        dest_ata,
        token,
    ];
    if use_ix.program != squads || use_ix.accounts != expected_accounts {
        return Err("충전 명령 계정".into());
    }
    if use_ix.data.len() != 18
        || use_ix.data[0..8] != DISC_IX_SPENDING_LIMIT_USE
        || use_ix.data[8..16] != p.units.to_le_bytes()
        || use_ix.data[16] != p.decimals
        || use_ix.data[17] != 0
    {
        return Err("충전 명령 데이터".into());
    }
    Ok(())
}

/// 조립 → 자체 검증 → 서명 → (트랜잭션 바이트, 서명).
#[cfg(test)]
pub(crate) fn sign_spending_limit_use(
    kp: &SolKeypair,
    p: &TopupTxParams,
) -> Result<(Vec<u8>, [u8; 64]), String> {
    if kp.public_key() != p.member_and_dest {
        return Err("서명자 키 불일치".into());
    }
    let msg = build_spending_limit_use_message(p)?;
    verify_spending_limit_use_message(&msg, p)?;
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

// ── 2. 데브넷 테스트 금고 생성: multisig_create_v2 + multisig_add_spending_limit + 금고 ATA ──

pub(crate) struct CreateDevnetVaultParams {
    pub(crate) creator: [u8; 32],
    pub(crate) create_key: [u8; 32],
    pub(crate) sl_create_key: [u8; 32],
    pub(crate) treasury: [u8; 32],
    pub(crate) usdc_mint: [u8; 32],
    pub(crate) daily_limit_units: u64,
    pub(crate) period: Period,
    pub(crate) blockhash: [u8; 32],
}

pub(crate) fn build_create_devnet_vault_message(p: &CreateDevnetVaultParams) -> Result<Vec<u8>, String> {
    if p.daily_limit_units == 0 {
        return Err("한도가 0".into());
    }
    let squads = squads_program_id();
    let system = parse_pubkey(SYSTEM_PROGRAM).expect("상수");
    let (program_config, _) = program_config_pda();
    let (multisig, _) = multisig_pda(&p.create_key).ok_or("multisig PDA")?;
    let (vault, _) = vault_pda(&multisig, 0).ok_or("vault PDA")?;
    let (spending_limit, _) = spending_limit_pda(&multisig, &p.sl_create_key).ok_or("spending_limit PDA")?;

    let mut create_data = Vec::with_capacity(120);
    create_data.extend_from_slice(&DISC_IX_MULTISIG_CREATE_V2);
    create_data.push(1u8); // config_authority: Some(creator)
    create_data.extend_from_slice(&p.creator);
    create_data.extend_from_slice(&1u16.to_le_bytes());
    create_data.extend_from_slice(&1u32.to_le_bytes());
    create_data.extend_from_slice(&p.creator);
    create_data.push(PERM_ALL);
    create_data.extend_from_slice(&0u32.to_le_bytes());
    create_data.push(1u8); // rent_collector: Some(creator)
    create_data.extend_from_slice(&p.creator);
    create_data.push(0u8); // memo: None

    let ix1 = RawIx {
        program: squads,
        accounts: vec![
            AccountMeta { pubkey: program_config, signer: false, writable: false },
            AccountMeta { pubkey: p.treasury, signer: false, writable: true },
            AccountMeta { pubkey: multisig, signer: false, writable: true },
            AccountMeta { pubkey: p.create_key, signer: true, writable: false },
            AccountMeta { pubkey: p.creator, signer: true, writable: true },
            AccountMeta { pubkey: system, signer: false, writable: false },
        ],
        data: create_data,
    };

    let mut sl_data = Vec::with_capacity(160);
    sl_data.extend_from_slice(&DISC_IX_MULTISIG_ADD_SPENDING_LIMIT);
    sl_data.extend_from_slice(&p.sl_create_key);
    sl_data.push(0u8); // vault_index = 0
    sl_data.extend_from_slice(&p.usdc_mint);
    sl_data.extend_from_slice(&p.daily_limit_units.to_le_bytes());
    sl_data.push(p.period.as_u8());
    sl_data.extend_from_slice(&1u32.to_le_bytes());
    sl_data.extend_from_slice(&p.creator);
    sl_data.extend_from_slice(&1u32.to_le_bytes());
    sl_data.extend_from_slice(&p.creator);
    sl_data.push(0u8); // memo: None

    let ix2 = RawIx {
        program: squads,
        accounts: vec![
            AccountMeta { pubkey: multisig, signer: false, writable: false },
            AccountMeta { pubkey: p.creator, signer: true, writable: true },
            AccountMeta { pubkey: spending_limit, signer: false, writable: true },
            AccountMeta { pubkey: p.creator, signer: true, writable: true },
            AccountMeta { pubkey: system, signer: false, writable: false },
        ],
        data: sl_data,
    };

    let ix3 = ata_create_idempotent_ix(p.creator, vault, p.usdc_mint)?;
    compile_legacy_message(&p.creator, &p.blockhash, &[ix1, ix2, ix3])
}

pub(crate) fn verify_create_devnet_vault_message(m: &[u8], p: &CreateDevnetVaultParams) -> Result<(), String> {
    let pm = parse_legacy_message(m)?;
    if pm.num_req_sigs != 2 || pm.num_ro_signed != 1 {
        return Err("서명자 구성".into());
    }
    if pm.keys.first() != Some(&p.creator) || pm.keys.get(1) != Some(&p.create_key) {
        return Err("서명자 키 순서".into());
    }
    if pm.blockhash != p.blockhash || pm.ixs.len() != 3 {
        return Err("블록해시 또는 명령 수".into());
    }
    let squads = squads_program_id();
    let system = parse_pubkey(SYSTEM_PROGRAM).expect("상수");
    let token = parse_pubkey(solana::TOKEN_PROGRAM_ID).expect("상수");
    let ata_prog = parse_pubkey(solana::ASSOCIATED_TOKEN_PROGRAM_ID).expect("상수");
    let (program_config, _) = program_config_pda();
    let (multisig, _) = multisig_pda(&p.create_key).ok_or("multisig PDA")?;
    let (vault, _) = vault_pda(&multisig, 0).ok_or("vault PDA")?;
    let (spending_limit, _) = spending_limit_pda(&multisig, &p.sl_create_key).ok_or("spending_limit PDA")?;
    let vault_ata = derive_usdc_ata(&vault, &p.usdc_mint)?;

    // 전체 계정 표와 쓰기 권한 집합을 정확히 대조한다.
    let expected_w = [p.creator, p.treasury, multisig, spending_limit, vault_ata];
    let expected_ro = [p.create_key, program_config, vault, p.usdc_mint, squads, system, token, ata_prog];
    let mut unique_expected: Vec<[u8; 32]> = expected_w.to_vec();
    for k in expected_ro {
        if !unique_expected.contains(&k) {
            unique_expected.push(k);
        }
    }
    if pm.keys.len() != unique_expected.len() {
        return Err("계정 목록 크기".into());
    }
    for k in &pm.keys {
        if expected_w.contains(k) {
            if !pm.is_writable(k) {
                return Err("쓰기 권한 누락".into());
            }
        } else if expected_ro.contains(k) {
            if pm.is_writable(k) {
                return Err("읽기 전용 계정이 쓰기 가능".into());
            }
        } else {
            return Err("허용되지 않은 계정 포함".into());
        }
    }

    // Ix 0: multisig_create_v2 전체 인자 대조
    let d0 = &pm.ixs[0].data;
    if pm.ixs[0].program != squads
        || pm.ixs[0].accounts != [program_config, p.treasury, multisig, p.create_key, p.creator, system]
        || d0.len() != 118
        || d0[0..8] != DISC_IX_MULTISIG_CREATE_V2
        || d0[8] != 1
        || d0[9..41] != p.creator
        || d0[41..43] != 1u16.to_le_bytes()
        || d0[43..47] != 1u32.to_le_bytes()
        || d0[47..79] != p.creator
        || d0[79] != PERM_ALL
        || d0[80..84] != 0u32.to_le_bytes()
        || d0[84] != 1
        || d0[85..117] != p.creator
        || d0[117] != 0
    {
        return Err("멀티시그 생성 명령".into());
    }
    // Ix 1: multisig_add_spending_limit 전체 인자 대조
    let d1 = &pm.ixs[1].data;
    if pm.ixs[1].program != squads
        || pm.ixs[1].accounts != [multisig, p.creator, spending_limit, p.creator, system]
        || d1.len() != 155
        || d1[0..8] != DISC_IX_MULTISIG_ADD_SPENDING_LIMIT
        || d1[8..40] != p.sl_create_key
        || d1[40] != 0
        || d1[41..73] != p.usdc_mint
        || d1[73..81] != p.daily_limit_units.to_le_bytes()
        || d1[81] != p.period.as_u8()
        || d1[82..86] != 1u32.to_le_bytes()
        || d1[86..118] != p.creator
        || d1[118..122] != 1u32.to_le_bytes()
        || d1[122..154] != p.creator
        || d1[154] != 0
    {
        return Err("지출 한도 생성 명령".into());
    }
    if pm.ixs[2].program != ata_prog
        || pm.ixs[2].accounts != [p.creator, vault_ata, vault, p.usdc_mint, system, token]
        || pm.ixs[2].data != [IX_ATA_CREATE_IDEMPOTENT]
    {
        return Err("금고 ATA 생성 명령".into());
    }
    Ok(())
}

/// 조립 → 자체 검증 → 2서명자(creator, create_key) 서명 → (트랜잭션 바이트, creator 서명 = tx id).
pub(crate) fn sign_create_devnet_vault(
    creator: &SolKeypair,
    create_key: &SolKeypair,
    p: &CreateDevnetVaultParams,
) -> Result<(Vec<u8>, [u8; 64]), String> {
    if creator.public_key() != p.creator || create_key.public_key() != p.create_key {
        return Err("서명자 키 불일치".into());
    }
    let msg = build_create_devnet_vault_message(p)?;
    verify_create_devnet_vault_message(&msg, p)?;
    let sig_creator = creator.sign(&msg);
    let sig_create = create_key.sign(&msg);
    if !creator.verify(&msg, &sig_creator) || !create_key.verify(&msg, &sig_create) {
        return Err("서명 확인 실패".into());
    }
    let mut tx = Vec::with_capacity(1 + 128 + msg.len());
    push_compact_u16(&mut tx, 2);
    tx.extend_from_slice(&sig_creator);
    tx.extend_from_slice(&sig_create);
    tx.extend_from_slice(&msg);
    Ok((tx, sig_creator))
}
