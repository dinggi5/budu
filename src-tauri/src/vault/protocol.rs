// Squads v4 온체인 프로토콜 — 프로그램 ID, PDA 파생, Anchor 계정 역직렬화, 기간별 한도 계산.
// 출처: Squads-Protocol/v4 (programs/squads_multisig_program/src/state/, instructions/).

use crate::solana::{encode_pubkey, find_program_address, parse_pubkey};

/// Squads Protocol v4 프로그램 ID (메인넷·데브넷 공통).
pub(crate) const SQUADS_V4_PROGRAM_ID: &str = "SQDS4ep65T869zMMBKyuUq6aD6EgTu8psMjkvj52pCf";

const SEED_PREFIX: &[u8] = b"multisig";
const SEED_PROGRAM_CONFIG: &[u8] = b"program_config";
const SEED_MULTISIG: &[u8] = b"multisig";
const SEED_VAULT: &[u8] = b"vault";
const SEED_SPENDING_LIMIT: &[u8] = b"spending_limit";

/// Anchor 계정 식별자(`sha256("account:<Name>")[..8]`).
pub(crate) const DISC_ACCOUNT_PROGRAM_CONFIG: [u8; 8] = [196, 210, 90, 231, 144, 149, 140, 63];
pub(crate) const DISC_ACCOUNT_MULTISIG: [u8; 8] = [224, 116, 121, 186, 68, 161, 79, 236];
pub(crate) const DISC_ACCOUNT_SPENDING_LIMIT: [u8; 8] = [10, 201, 27, 160, 218, 195, 222, 152];

/// Anchor 명령 식별자(`sha256("global:<fn_name>")[..8]`).
pub(crate) const DISC_IX_MULTISIG_CREATE_V2: [u8; 8] = [50, 221, 199, 93, 40, 245, 139, 233];
pub(crate) const DISC_IX_MULTISIG_ADD_SPENDING_LIMIT: [u8; 8] = [11, 242, 159, 42, 86, 197, 89, 115];
pub(crate) const DISC_IX_SPENDING_LIMIT_USE: [u8; 8] = [16, 57, 130, 127, 193, 20, 155, 134];

/// `getProgramAccounts` 필터용 `SpendingLimit` 식별자(base58).
pub(crate) const SPENDING_LIMIT_DISC_B58: &str = "2odkUytTTsV";

/// Squads v4 멤버 전체 권한(Initiate=1 | Vote=2 | Execute=4).
pub(crate) const PERM_ALL: u8 = 7;

/// 악의적·비정상 계정 데이터에 의한 과다 할당을 막는 상한.
const MAX_VEC_LEN: usize = 1024;

pub(crate) fn squads_program_id() -> [u8; 32] {
    parse_pubkey(SQUADS_V4_PROGRAM_ID).expect("Squads v4 프로그램 ID 상수")
}

/// 전역 `ProgramConfig` PDA: `["multisig", "program_config"]`.
pub(crate) fn program_config_pda() -> ([u8; 32], u8) {
    find_program_address(&[SEED_PREFIX, SEED_PROGRAM_CONFIG], &squads_program_id())
        .expect("ProgramConfig PDA")
}

/// `Multisig` PDA: `["multisig", "multisig", create_key]`.
pub(crate) fn multisig_pda(create_key: &[u8; 32]) -> Option<([u8; 32], u8)> {
    find_program_address(&[SEED_PREFIX, SEED_MULTISIG, create_key], &squads_program_id())
}

/// `Vault` PDA: `["multisig", multisig, "vault", &[vault_index]]`.
pub(crate) fn vault_pda(multisig: &[u8; 32], vault_index: u8) -> Option<([u8; 32], u8)> {
    find_program_address(
        &[SEED_PREFIX, multisig, SEED_VAULT, &[vault_index]],
        &squads_program_id(),
    )
}

/// `SpendingLimit` PDA: `["multisig", multisig, "spending_limit", create_key]`.
pub(crate) fn spending_limit_pda(multisig: &[u8; 32], create_key: &[u8; 32]) -> Option<([u8; 32], u8)> {
    find_program_address(
        &[SEED_PREFIX, multisig, SEED_SPENDING_LIMIT, create_key],
        &squads_program_id(),
    )
}

/// Squads v4 지출 한도 초기화 주기.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Period {
    OneTime = 0,
    Day = 1,
    Week = 2,
    Month = 3,
}

impl Period {
    pub(crate) fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::OneTime),
            1 => Some(Self::Day),
            2 => Some(Self::Week),
            3 => Some(Self::Month),
            _ => None,
        }
    }

    pub(crate) fn as_u8(self) -> u8 {
        self as u8
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::OneTime => "one_time",
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    pub(crate) fn to_seconds(self) -> Option<i64> {
        match self {
            Self::OneTime => None,
            Self::Day => Some(24 * 60 * 60),
            Self::Week => Some(7 * 24 * 60 * 60),
            Self::Month => Some(30 * 24 * 60 * 60),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProgramConfigAccount {
    pub(crate) authority: [u8; 32],
    pub(crate) multisig_creation_fee: u64,
    pub(crate) treasury: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MultisigMember {
    pub(crate) key: [u8; 32],
    pub(crate) permissions: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MultisigAccount {
    pub(crate) create_key: [u8; 32],
    pub(crate) config_authority: [u8; 32],
    pub(crate) threshold: u16,
    pub(crate) time_lock: u32,
    pub(crate) transaction_index: u64,
    pub(crate) stale_transaction_index: u64,
    pub(crate) rent_collector: Option<[u8; 32]>,
    pub(crate) bump: u8,
    pub(crate) members: Vec<MultisigMember>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpendingLimitAccount {
    pub(crate) multisig: [u8; 32],
    pub(crate) create_key: [u8; 32],
    pub(crate) vault_index: u8,
    pub(crate) mint: [u8; 32],
    pub(crate) amount: u64,
    pub(crate) period: Period,
    pub(crate) remaining_amount: u64,
    pub(crate) last_reset: i64,
    pub(crate) bump: u8,
    pub(crate) members: Vec<[u8; 32]>,
    pub(crate) destinations: Vec<[u8; 32]>,
}

impl SpendingLimitAccount {
    /// Squads v4 온체인 규칙(`passed_since_last_reset > reset_period`)과 동일한 실효 잔여 한도.
    /// 클러스터 시각을 못 읽었거나 시계 오차(`now < last_reset`)면 보수적으로 저장된 `remaining_amount` 를 유지한다.
    pub(crate) fn effective_remaining(&self, cluster_now: Option<i64>) -> u64 {
        let Some(now_unix) = cluster_now else {
            return self.remaining_amount;
        };
        if let Some(reset_period) = self.period.to_seconds() {
            if let Some(passed) = now_unix.checked_sub(self.last_reset) {
                if passed > reset_period {
                    return self.amount;
                }
            }
        }
        self.remaining_amount
    }

    pub(crate) fn allows_member(&self, member: &[u8; 32]) -> bool {
        self.members.contains(member)
    }

    pub(crate) fn allows_destination(&self, dest: &[u8; 32]) -> bool {
        self.destinations.is_empty() || self.destinations.contains(dest)
    }

    pub(crate) fn mint_str(&self) -> String {
        encode_pubkey(&self.mint)
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).ok_or("overflow")?;
        if end > self.data.len() {
            return Err("truncated account data".into());
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn i64(&mut self) -> Result<i64, String> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn pubkey(&mut self) -> Result<[u8; 32], String> {
        Ok(self.take(32)?.try_into().unwrap())
    }
}

pub(crate) fn decode_program_config(raw: &[u8]) -> Result<ProgramConfigAccount, String> {
    let mut r = Reader::new(raw);
    if r.take(8)? != DISC_ACCOUNT_PROGRAM_CONFIG {
        return Err("ProgramConfig discriminator mismatch".into());
    }
    let authority = r.pubkey()?;
    let multisig_creation_fee = r.u64()?;
    let treasury = r.pubkey()?;
    let _reserved = r.take(64)?;
    if authority == [0u8; 32] || treasury == [0u8; 32] {
        return Err("ProgramConfig invalid zero pubkey".into());
    }
    Ok(ProgramConfigAccount {
        authority,
        multisig_creation_fee,
        treasury,
    })
}

/// `Multisig` 역직렬화 — `realloc_if_needed` 가 10멤버 단위로 미리 확보한 뒤쪽 패딩은 Anchor 와 같이 허용한다.
pub(crate) fn decode_multisig(raw: &[u8]) -> Result<MultisigAccount, String> {
    let mut r = Reader::new(raw);
    if r.take(8)? != DISC_ACCOUNT_MULTISIG {
        return Err("Multisig discriminator mismatch".into());
    }
    let create_key = r.pubkey()?;
    let config_authority = r.pubkey()?;
    let threshold = r.u16()?;
    let time_lock = r.u32()?;
    let transaction_index = r.u64()?;
    let stale_transaction_index = r.u64()?;
    let rent_collector = match r.u8()? {
        0 => None,
        1 => Some(r.pubkey()?),
        _ => return Err("Multisig invalid Option tag".into()),
    };
    let bump = r.u8()?;
    let len = r.u32()? as usize;
    if len > MAX_VEC_LEN {
        return Err("Multisig members length out of bounds".into());
    }
    let mut members = Vec::with_capacity(len);
    for _ in 0..len {
        members.push(MultisigMember {
            key: r.pubkey()?,
            permissions: r.u8()?,
        });
    }
    Ok(MultisigAccount {
        create_key,
        config_authority,
        threshold,
        time_lock,
        transaction_index,
        stale_transaction_index,
        rent_collector,
        bump,
        members,
    })
}

pub(crate) fn decode_spending_limit(raw: &[u8]) -> Result<SpendingLimitAccount, String> {
    let mut r = Reader::new(raw);
    if r.take(8)? != DISC_ACCOUNT_SPENDING_LIMIT {
        return Err("SpendingLimit discriminator mismatch".into());
    }
    let multisig = r.pubkey()?;
    let create_key = r.pubkey()?;
    let vault_index = r.u8()?;
    let mint = r.pubkey()?;
    let amount = r.u64()?;
    let period = Period::from_u8(r.u8()?).ok_or("SpendingLimit invalid Period")?;
    let remaining_amount = r.u64()?;
    let last_reset = r.i64()?;
    let bump = r.u8()?;
    let mlen = r.u32()? as usize;
    if mlen > MAX_VEC_LEN {
        return Err("SpendingLimit members length out of bounds".into());
    }
    let mut members = Vec::with_capacity(mlen);
    for _ in 0..mlen {
        members.push(r.pubkey()?);
    }
    let dlen = r.u32()? as usize;
    if dlen > MAX_VEC_LEN {
        return Err("SpendingLimit destinations length out of bounds".into());
    }
    let mut destinations = Vec::with_capacity(dlen);
    for _ in 0..dlen {
        destinations.push(r.pubkey()?);
    }
    Ok(SpendingLimitAccount {
        multisig,
        create_key,
        vault_index,
        mint,
        amount,
        period,
        remaining_amount,
        last_reset,
        bump,
        members,
        destinations,
    })
}

/// `Multisig` 계정 크기 (Anchor `Multisig::size`) — 데브넷 생성 시 렌트 계산용.
pub(crate) fn multisig_account_space(members_len: usize) -> u64 {
    (8 + 32 + 32 + 2 + 4 + 8 + 8 + 1 + 32 + 1 + 4 + members_len * 33) as u64
}

/// `SpendingLimit` 계정 크기 (Anchor `SpendingLimit::size`) — 데브넷 생성 시 렌트 계산용.
pub(crate) fn spending_limit_account_space(members_len: usize, destinations_len: usize) -> u64 {
    (8 + 32 + 32 + 1 + 32 + 8 + 1 + 8 + 8 + 1 + 4 + members_len * 32 + 4 + destinations_len * 32) as u64
}
