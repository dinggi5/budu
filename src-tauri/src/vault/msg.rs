// 솔라나 레거시 메시지 컴파일러 · 독립 역파서 · ATA CreateIdempotent 헬퍼.

use crate::send::SYSTEM_PROGRAM;
use crate::solana::{self, encode_pubkey, parse_pubkey};

pub(super) const IX_ATA_CREATE_IDEMPOTENT: u8 = 1;

pub(super) fn push_compact_u16(out: &mut Vec<u8>, mut n: usize) {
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

fn read_compact_u16(data: &[u8], pos: &mut usize) -> Result<usize, String> {
    let mut val = 0usize;
    let mut shift = 0u32;
    for i in 0..3 {
        let b = *data.get(*pos).ok_or("truncated compact-u16")?;
        *pos += 1;
        val |= ((b & 0x7f) as usize) << shift;
        if b & 0x80 == 0 {
            if i > 0 && b == 0 {
                return Err("non-canonical compact-u16".into());
            }
            return Ok(val);
        }
        shift += 7;
    }
    Err("invalid compact-u16".into())
}

pub(super) struct AccountMeta {
    pub(super) pubkey: [u8; 32],
    pub(super) signer: bool,
    pub(super) writable: bool,
}

pub(super) struct RawIx {
    pub(super) program: [u8; 32],
    pub(super) accounts: Vec<AccountMeta>,
    pub(super) data: Vec<u8>,
}

/// 레거시 메시지 컴파일러 — 계정 중복을 합치고 권한을 승격한 뒤 솔라나 4구간 규칙
/// `[쓰기 서명자(0=수수료 지불자), 읽기 서명자, 쓰기 비서명자, 읽기 비서명자]` 로 정렬한다.
pub(super) fn compile_legacy_message(
    payer: &[u8; 32],
    blockhash: &[u8; 32],
    ixs: &[RawIx],
) -> Result<Vec<u8>, String> {
    let mut table: Vec<AccountMeta> = vec![AccountMeta {
        pubkey: *payer,
        signer: true,
        writable: true,
    }];
    let mut add = |pk: [u8; 32], signer: bool, writable: bool| {
        if let Some(e) = table.iter_mut().find(|a| a.pubkey == pk) {
            e.signer |= signer;
            e.writable |= writable;
        } else {
            table.push(AccountMeta {
                pubkey: pk,
                signer,
                writable,
            });
        }
    };
    for ix in ixs {
        for a in &ix.accounts {
            add(a.pubkey, a.signer, a.writable);
        }
        add(ix.program, false, false);
    }
    let bucket = |a: &AccountMeta| -> u8 {
        match (a.signer, a.writable) {
            (true, true) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (false, false) => 3,
        }
    };
    table[1..].sort_by_key(bucket);

    let num_req_sigs = table.iter().filter(|a| a.signer).count();
    let num_ro_signed = table.iter().filter(|a| a.signer && !a.writable).count();
    let num_ro_unsigned = table.iter().filter(|a| !a.signer && !a.writable).count();
    if table.len() > 255 || num_req_sigs > 255 {
        return Err("too many accounts".into());
    }
    let idx_of = |pk: &[u8; 32]| -> Result<u8, String> {
        table
            .iter()
            .position(|a| &a.pubkey == pk)
            .map(|i| i as u8)
            .ok_or_else(|| "account missing from table".to_string())
    };

    let mut out = Vec::with_capacity(512);
    out.push(num_req_sigs as u8);
    out.push(num_ro_signed as u8);
    out.push(num_ro_unsigned as u8);
    push_compact_u16(&mut out, table.len());
    for a in &table {
        out.extend_from_slice(&a.pubkey);
    }
    out.extend_from_slice(blockhash);
    push_compact_u16(&mut out, ixs.len());
    for ix in ixs {
        out.push(idx_of(&ix.program)?);
        push_compact_u16(&mut out, ix.accounts.len());
        for a in &ix.accounts {
            out.push(idx_of(&a.pubkey)?);
        }
        push_compact_u16(&mut out, ix.data.len());
        out.extend_from_slice(&ix.data);
    }
    Ok(out)
}

pub(super) struct ParsedIx {
    pub(super) program: [u8; 32],
    pub(super) accounts: Vec<[u8; 32]>,
    pub(super) data: Vec<u8>,
}

pub(super) struct ParsedMessage {
    pub(super) num_req_sigs: u8,
    pub(super) num_ro_signed: u8,
    pub(super) num_ro_unsigned: u8,
    pub(super) keys: Vec<[u8; 32]>,
    pub(super) blockhash: [u8; 32],
    pub(super) ixs: Vec<ParsedIx>,
}

impl ParsedMessage {
    /// 특정 계정이 메시지 헤더상 쓰기 가능(writable)인지 판별한다.
    pub(super) fn is_writable(&self, pk: &[u8; 32]) -> bool {
        let Some(idx) = self.keys.iter().position(|k| k == pk) else {
            return false;
        };
        let req = self.num_req_sigs as usize;
        let ro_s = self.num_ro_signed as usize;
        let ro_u = self.num_ro_unsigned as usize;
        if idx < req {
            idx < req.saturating_sub(ro_s)
        } else {
            idx < self.keys.len().saturating_sub(ro_u)
        }
    }
}

/// 독립 역파서 — 조립한 메시지 바이트를 처음부터 다시 풀어 자체 검증에 쓴다.
pub(super) fn parse_legacy_message(m: &[u8]) -> Result<ParsedMessage, String> {
    if m.len() < 3 {
        return Err("메시지 길이".into());
    }
    let (num_req_sigs, num_ro_signed, num_ro_unsigned) = (m[0], m[1], m[2]);
    let mut pos = 3;
    let n_keys = read_compact_u16(m, &mut pos)?;
    if n_keys == 0 || (num_req_sigs as usize) > n_keys || num_ro_signed > num_req_sigs {
        return Err("헤더".into());
    }
    let n_unsigned = n_keys - num_req_sigs as usize;
    if (num_ro_unsigned as usize) > n_unsigned {
        return Err("읽기 전용 계정 수".into());
    }
    let mut keys = Vec::with_capacity(n_keys);
    for _ in 0..n_keys {
        if pos + 32 > m.len() {
            return Err("계정 목록 잘림".into());
        }
        keys.push(m[pos..pos + 32].try_into().unwrap());
        pos += 32;
    }
    if pos + 32 > m.len() {
        return Err("블록해시 잘림".into());
    }
    let blockhash: [u8; 32] = m[pos..pos + 32].try_into().unwrap();
    pos += 32;
    let n_ixs = read_compact_u16(m, &mut pos)?;
    let mut ixs = Vec::with_capacity(n_ixs);
    for _ in 0..n_ixs {
        let p_idx = *m.get(pos).ok_or("프로그램 인덱스")? as usize;
        pos += 1;
        let program = *keys.get(p_idx).ok_or("프로그램 키 범위")?;
        let n_acc = read_compact_u16(m, &mut pos)?;
        let mut accounts = Vec::with_capacity(n_acc);
        for _ in 0..n_acc {
            let a_idx = *m.get(pos).ok_or("계정 인덱스")? as usize;
            pos += 1;
            accounts.push(*keys.get(a_idx).ok_or("계정 키 범위")?);
        }
        let d_len = read_compact_u16(m, &mut pos)?;
        if pos + d_len > m.len() {
            return Err("명령 데이터 잘림".into());
        }
        let data = m[pos..pos + d_len].to_vec();
        pos += d_len;
        ixs.push(ParsedIx {
            program,
            accounts,
            data,
        });
    }
    if pos != m.len() {
        return Err("메시지 뒤쪽 여분 바이트".into());
    }
    Ok(ParsedMessage {
        num_req_sigs,
        num_ro_signed,
        num_ro_unsigned,
        keys,
        blockhash,
        ixs,
    })
}

pub(super) fn ata_create_idempotent_ix(
    payer: [u8; 32],
    owner: [u8; 32],
    mint: [u8; 32],
) -> Result<RawIx, String> {
    let ata = derive_usdc_ata(&owner, &mint)?;
    let system = parse_pubkey(SYSTEM_PROGRAM).expect("상수");
    let token = parse_pubkey(solana::TOKEN_PROGRAM_ID).expect("상수");
    let ata_prog = parse_pubkey(solana::ASSOCIATED_TOKEN_PROGRAM_ID).expect("상수");
    Ok(RawIx {
        program: ata_prog,
        accounts: vec![
            AccountMeta { pubkey: payer, signer: true, writable: true },
            AccountMeta { pubkey: ata, signer: false, writable: true },
            AccountMeta { pubkey: owner, signer: false, writable: false },
            AccountMeta { pubkey: mint, signer: false, writable: false },
            AccountMeta { pubkey: system, signer: false, writable: false },
            AccountMeta { pubkey: token, signer: false, writable: false },
        ],
        data: vec![IX_ATA_CREATE_IDEMPOTENT],
    })
}

pub(crate) fn derive_usdc_ata(owner: &[u8; 32], mint: &[u8; 32]) -> Result<[u8; 32], String> {
    solana::associated_token_address(&encode_pubkey(owner), &encode_pubkey(mint))
        .and_then(|s| parse_pubkey(&s))
        .ok_or_else(|| "USDC ATA 파생 실패".to_string())
}
