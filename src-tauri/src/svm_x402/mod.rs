// x402 솔라나 `exact` 결제 코어 — v0 메시지 조립 · 자체 검증 · 부분 서명.
// 순서 «승인 → 블록해시 → 조립 → 자체 검증 → 서명» 중 뒤 넷. Anza 크레이트 없이 손으로 직렬화하며
// 공식 클라이언트(`@x402/svm` ExactSvmScheme) 정답지(`svm_x402_golden.json`)와 바이트 단위로 대조한다.
// Path 1 v0 4명령: SetComputeUnitLimit · SetComputeUnitPrice · TransferChecked · Memo.
// 서명자는 [feePayer(0번 비움), 나(1번 서명)] 정확히 둘.

use std::cmp::Ordering;

use crate::keys::SolKeypair;
use crate::solana::{self, encode_pubkey, parse_pubkey};

pub(crate) const COMPUTE_BUDGET_PROGRAM: &str = "ComputeBudget111111111111111111111111111111";
pub(crate) const MEMO_PROGRAM: &str = "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr";

/// 기본 CU 한도(`@x402/svm` 기본값 · 32B 이하 ASCII 실측 ~13,180 CU) 및 상한(`DEFAULT_MAX_COMPUTE_UNITS`).
pub(crate) const CU_LIMIT: u32 = 20_000;
pub(crate) const MAX_CU_LIMIT: u32 = 400_000;
/// 1 마이크로램포트/CU — 페이실리테이터 상한(5,000,000)보다 한참 낮게. 수수료는 feePayer 가 낸다.
pub(crate) const CU_PRICE_MICROLAMPORTS: u64 = 1;

/// 메모 길이·UTF-8 구성에 맞춘 CU 한도(70B `budu:` 위임장 메모 실측 26,812 CU).
/// 32B 이하 ASCII는 공식 기본값(20,000) 유지, 상한(400,000) 안에서 실행 불가한 과대 UTF-8 메모는 서명 전에 거절한다.
pub(crate) fn cu_limit_for_memo(memo: &[u8]) -> Result<u32, String> {
    if memo.len() <= 32 && memo.is_ascii() {
        return Ok(CU_LIMIT);
    }
    let ascii = memo.iter().filter(|b| b.is_ascii()).count() as u32;
    let non_ascii = (memo.len() as u32).saturating_sub(ascii);
    let est = 6_000u32.saturating_add(ascii.saturating_mul(450)).saturating_add(non_ascii.saturating_mul(5_000));
    if est > MAX_CU_LIMIT {
        return Err("memo 의 온체인 실행 비용(CU)이 허용 상한을 넘음".into());
    }
    Ok(est.max(CU_LIMIT))
}
/// 레거시·v0 트랜잭션 크기 상한 (스펙 §1.5).
const MAX_TX_BYTES: usize = 1232;
/// `extra.memo` 상한 (스펙 — 256바이트).
pub(crate) const MAX_MEMO_BYTES: usize = 256;

const IX_SET_CU_LIMIT: u8 = 2;
const IX_SET_CU_PRICE: u8 = 3;
const IX_TRANSFER_CHECKED: u8 = 12;
const VERSION_0_PREFIX: u8 = 0x80;

/// 서명할 결제 한 건 — 전부 이미 해석된 바이트. 문자열 → 바이트 해석과 정책 대조는 부르는 쪽(x402/mod.rs)이 한다.
#[derive(Clone, Debug)]
pub(crate) struct PayTerms {
    pub(crate) fee_payer: [u8; 32],
    pub(crate) owner: [u8; 32],
    pub(crate) mint: [u8; 32],
    pub(crate) pay_to: [u8; 32],
    pub(crate) amount: u64,
    pub(crate) decimals: u8,
    pub(crate) memo: Vec<u8>,
    pub(crate) blockhash: [u8; 32],
}

/// 16바이트 난수 → 32자 hex (공식 클라이언트와 같은 모양 — 스펙 «at least 16 bytes, hex-encoded»).
pub(crate) fn random_memo() -> Vec<u8> {
    use aes_gcm::aead::rand_core::RngCore;
    let mut b = [0u8; 16];
    aes_gcm::aead::OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect::<String>().into_bytes()
}

// ── 인코딩 ───────────────────────────────────────────────────────────────────────────────

/// compact-u16 (shortvec): 7비트씩, 최상위 비트 = 다음 바이트 있음.
fn push_compact_u16(out: &mut Vec<u8>, mut n: usize) {
    debug_assert!(n <= u16::MAX as usize);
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

/// compact-u16 읽기 → (값, 읽은 바이트 수). 3바이트 넘는 값·끝에서 잘린 값·비정규(불필요한 0 바이트) 인코딩은 None.
fn read_compact_u16(b: &[u8]) -> Option<(usize, usize)> {
    let mut val: usize = 0;
    for i in 0..3 {
        let byte = *b.get(i)?;
        val |= ((byte & 0x7f) as usize) << (7 * i);
        if byte & 0x80 == 0 {
            if i > 0 && byte == 0 {
                return None; // 비정규 인코딩
            }
            if val > u16::MAX as usize {
                return None;
            }
            return Some((val, i + 1));
        }
    }
    None
}

/// `@solana/kit` 의 주소 정렬(`Intl.Collator("en", {caseFirst:"lower", sensitivity:"variant"})`)을 base58 글자에 한해 재현한다.
/// 1차: 대소문자를 무시한 비교(숫자 < 글자), 같으면 3차: 처음 갈리는 자리에서 소문자가 앞.
/// 정렬은 트랜잭션의 **유효성**과는 무관하다(어느 순서든 런타임은 받는다) — 정답지와 바이트를 맞추려고 같은 순서를 쓴다.
fn addr_cmp(a: &str, b: &str) -> Ordering {
    let la = a.to_ascii_lowercase();
    let lb = b.to_ascii_lowercase();
    la.cmp(&lb).then_with(|| {
        let ua: Vec<bool> = a.chars().map(|c| c.is_ascii_uppercase()).collect();
        let ub: Vec<bool> = b.chars().map(|c| c.is_ascii_uppercase()).collect();
        ua.cmp(&ub)
    })
}

fn sort_keys(keys: &mut [[u8; 32]]) {
    keys.sort_by(|x, y| addr_cmp(&encode_pubkey(x), &encode_pubkey(y)));
}

fn ata(owner: &[u8; 32], mint: &[u8; 32]) -> Result<[u8; 32], String> {
    solana::associated_token_address(&encode_pubkey(owner), &encode_pubkey(mint))
        .and_then(|s| parse_pubkey(&s))
        .ok_or_else(|| "ATA 파생 실패".to_string())
}

fn program(id: &str) -> [u8; 32] {
    parse_pubkey(id).expect("상수 프로그램 id 는 언제나 32바이트")
}

// ── 조립 ─────────────────────────────────────────────────────────────────────────────────

/// v0 메시지 바이트를 만든다. 계정이 겹치면(나에게 결제·feePayer 가 나·민트 = 받는 쪽 등) **만들지 않는다** —
/// 공식 클라이언트는 겹친 계정을 합쳐 버리지만, 그건 자체 검증 규칙(«서명자 정확히 둘 · feePayer 는 어떤 명령에도 없음»)을
/// 흐리게 하고 데모 범위의 정상 결제엔 일어나지 않는다(닫힌 쪽).
pub(crate) fn build_message(t: &PayTerms) -> Result<Vec<u8>, String> {
    build_message_with_cu(t, cu_limit_for_memo(&t.memo)?)
}

fn build_message_with_cu(t: &PayTerms, cu_limit: u32) -> Result<Vec<u8>, String> {
    if t.amount == 0 {
        return Err("금액이 0".into());
    }
    if t.memo.is_empty() || t.memo.len() > MAX_MEMO_BYTES {
        return Err("memo 길이".into());
    }
    if std::str::from_utf8(&t.memo).is_err() {
        return Err("memo 가 UTF-8 이 아님".into());
    }
    let src = ata(&t.owner, &t.mint)?;
    let dst = ata(&t.pay_to, &t.mint)?;
    let cb = program(COMPUTE_BUDGET_PROGRAM);
    let tok = program(solana::TOKEN_PROGRAM_ID);
    let memo = program(MEMO_PROGRAM);

    let mut writable = [src, dst];
    sort_keys(&mut writable);
    let mut readonly = [t.mint, cb, tok, memo];
    sort_keys(&mut readonly);
    let mut keys: Vec<[u8; 32]> = vec![t.fee_payer, t.owner];
    keys.extend_from_slice(&writable);
    keys.extend_from_slice(&readonly);
    for i in 0..keys.len() {
        for j in i + 1..keys.len() {
            if keys[i] == keys[j] {
                return Err("트랜잭션 계정이 겹친다(자기 자신에게 결제·수수료 지불자 = 나 등)".into());
            }
        }
    }
    let idx = |k: &[u8; 32]| keys.iter().position(|x| x == k).expect("넣은 키") as u8;

    let mut m = vec![VERSION_0_PREFIX, 2, 1, 4];
    push_compact_u16(&mut m, keys.len());
    for k in &keys {
        m.extend_from_slice(k);
    }
    m.extend_from_slice(&t.blockhash);

    let mut ixs: Vec<(u8, Vec<u8>, Vec<u8>)> = Vec::with_capacity(4);
    let mut d = vec![IX_SET_CU_LIMIT];
    d.extend_from_slice(&cu_limit.to_le_bytes());
    ixs.push((idx(&cb), vec![], d));
    let mut d = vec![IX_SET_CU_PRICE];
    d.extend_from_slice(&CU_PRICE_MICROLAMPORTS.to_le_bytes());
    ixs.push((idx(&cb), vec![], d));
    let mut d = vec![IX_TRANSFER_CHECKED];
    d.extend_from_slice(&t.amount.to_le_bytes());
    d.push(t.decimals);
    ixs.push((idx(&tok), vec![idx(&src), idx(&t.mint), idx(&dst), idx(&t.owner)], d));
    ixs.push((idx(&memo), vec![], t.memo.clone()));

    push_compact_u16(&mut m, ixs.len());
    for (p, accts, data) in ixs {
        m.push(p);
        push_compact_u16(&mut m, accts.len());
        m.extend_from_slice(&accts);
        push_compact_u16(&mut m, data.len());
        m.extend_from_slice(&data);
    }
    push_compact_u16(&mut m, 0); // 주소 조회 테이블 0개
    Ok(m)
}

// ── 풀기 · 자체 검증 ───────────────────────────────────────────────────────────────────────

struct Ix {
    program: usize,
    accounts: Vec<usize>,
    data: Vec<u8>,
}

struct Message {
    header: [u8; 3],
    keys: Vec<[u8; 32]>,
    blockhash: [u8; 32],
    ixs: Vec<Ix>,
}

struct Cursor<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).ok_or("길이 넘침")?;
        let s = self.b.get(self.at..end).ok_or("메시지가 중간에 끝남")?;
        self.at = end;
        Ok(s)
    }
    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn compact(&mut self) -> Result<usize, String> {
        let (v, n) = read_compact_u16(&self.b[self.at.min(self.b.len())..]).ok_or("compact-u16 이상")?;
        self.at += n;
        Ok(v)
    }
    fn key(&mut self) -> Result<[u8; 32], String> {
        Ok(self.take(32)?.try_into().expect("32"))
    }
}

/// v0 메시지를 푼다. 빌더와 **독립된** 코드다 — 자체 검증이 빌더의 실수를 빌더 자신의 눈으로 보지 않게.
fn decode_message(b: &[u8]) -> Result<Message, String> {
    let mut c = Cursor { b, at: 0 };
    if c.byte()? != VERSION_0_PREFIX {
        return Err("버전 0 메시지가 아님".into());
    }
    let header = [c.byte()?, c.byte()?, c.byte()?];
    let n = c.compact()?;
    let mut keys = Vec::with_capacity(n);
    for _ in 0..n {
        keys.push(c.key()?);
    }
    let blockhash = c.key()?;
    let ni = c.compact()?;
    let mut ixs = Vec::with_capacity(ni);
    for _ in 0..ni {
        let program = c.byte()? as usize;
        let na = c.compact()?;
        let accounts = c.take(na)?.iter().map(|&x| x as usize).collect();
        let nd = c.compact()?;
        let data = c.take(nd)?.to_vec();
        ixs.push(Ix { program, accounts, data });
    }
    if c.compact()? != 0 {
        return Err("주소 조회 테이블이 있음".into());
    }
    if c.at != b.len() {
        return Err("메시지 뒤에 남는 바이트".into());
    }
    Ok(Message { header, keys, blockhash, ixs })
}

/// 🔴 **자체 검증** — 서명할 바이트가 사람이 승인한 조건(`t`)과 같은 결제인지, 서명 직전에 바이트를 다시 풀어 본다.
/// 승인 창에 보인 조건과 서명할 결제를 대조하는 자리. 하나라도 어긋나면 서명하지 않는다.
pub(crate) fn verify_message(msg: &[u8], t: &PayTerms) -> Result<(), String> {
    verify_message_with_cu(msg, t, cu_limit_for_memo(&t.memo)?)
}

fn verify_message_with_cu(msg: &[u8], t: &PayTerms, cu_limit: u32) -> Result<(), String> {
    let m = decode_message(msg)?;
    let [n_sig, ro_signed, ro_unsigned] = m.header.map(|x| x as usize);
    let n = m.keys.len();
    // 서명자 = [feePayer, 나] 정확히 둘. 나는 읽기 전용 서명자, feePayer 는 쓰기 서명자(수수료 인출).
    if n_sig != 2 || ro_signed != 1 {
        return Err("서명자 구성이 [수수료 지불자, 나] 가 아님".into());
    }
    if n != 8 || ro_unsigned != 4 {
        return Err("계정 수가 예상과 다름".into());
    }
    if m.keys[0] != t.fee_payer || m.keys[1] != t.owner {
        return Err("서명자 주소가 승인한 것과 다름".into());
    }
    for i in 0..n {
        for j in i + 1..n {
            if m.keys[i] == m.keys[j] {
                return Err("계정 중복".into());
            }
        }
    }
    let writable = |i: usize| (i < n_sig && i < n_sig - ro_signed) || (i >= n_sig && i < n - ro_unsigned);
    if m.blockhash != t.blockhash {
        return Err("블록해시가 다름".into());
    }
    if m.ixs.len() != 4 {
        return Err("명령이 4개가 아님".into());
    }
    let key = |i: usize| m.keys.get(i).copied().ok_or_else(|| "계정 색인 범위 밖".to_string());
    // feePayer(0번)는 어떤 명령의 계정·프로그램에도 나오면 안 된다(스펙 §2.1.1).
    for ix in &m.ixs {
        if ix.program == 0 || ix.accounts.contains(&0) {
            return Err("수수료 지불자가 명령에 들어 있음".into());
        }
    }
    let cb = program(COMPUTE_BUDGET_PROGRAM);
    // 0: SetComputeUnitLimit
    let ix = &m.ixs[0];
    if key(ix.program)? != cb || !ix.accounts.is_empty() || ix.data.len() != 5 || ix.data[0] != IX_SET_CU_LIMIT {
        return Err("1번 명령이 SetComputeUnitLimit 이 아님".into());
    }
    let limit = u32::from_le_bytes(ix.data[1..5].try_into().expect("4"));
    if limit != cu_limit {
        return Err("CU 한도가 지갑이 정한 값과 다름".into());
    }
    // 1: SetComputeUnitPrice
    let ix = &m.ixs[1];
    if key(ix.program)? != cb || !ix.accounts.is_empty() || ix.data.len() != 9 || ix.data[0] != IX_SET_CU_PRICE {
        return Err("2번 명령이 SetComputeUnitPrice 가 아님".into());
    }
    if u64::from_le_bytes(ix.data[1..9].try_into().expect("8")) != CU_PRICE_MICROLAMPORTS {
        return Err("CU 가격이 지갑이 정한 값과 다름".into());
    }
    // 2: TransferChecked — 내 ATA → ATA(payTo), 권한자 = 나, 금액·decimals 일치, 기존 SPL Token 프로그램.
    let ix = &m.ixs[2];
    if key(ix.program)? != program(solana::TOKEN_PROGRAM_ID) {
        return Err("3번 명령이 SPL Token 프로그램이 아님".into());
    }
    if ix.data.len() != 10 || ix.data[0] != IX_TRANSFER_CHECKED {
        return Err("3번 명령이 TransferChecked 가 아님".into());
    }
    if u64::from_le_bytes(ix.data[1..9].try_into().expect("8")) != t.amount || ix.data[9] != t.decimals {
        return Err("송금 금액·소수 자릿수가 승인한 것과 다름".into());
    }
    if ix.accounts.len() != 4 {
        return Err("TransferChecked 계정 수".into());
    }
    let (s, mi, d, a) = (ix.accounts[0], ix.accounts[1], ix.accounts[2], ix.accounts[3]);
    if key(s)? != ata(&t.owner, &t.mint)? || !writable(s) {
        return Err("보내는 계정이 내 토큰 계정이 아님".into());
    }
    if key(mi)? != t.mint {
        return Err("민트가 다름".into());
    }
    if key(d)? != ata(&t.pay_to, &t.mint)? || !writable(d) {
        return Err("받는 계정이 판매자 토큰 계정이 아님".into());
    }
    if a != 1 {
        return Err("송금 권한자가 내가 아님".into());
    }
    // 3: Memo — 계정 없음, 데이터 = 정한 memo.
    let ix = &m.ixs[3];
    if key(ix.program)? != program(MEMO_PROGRAM) || !ix.accounts.is_empty() || ix.data != t.memo {
        return Err("4번 명령이 정한 Memo 가 아님".into());
    }
    Ok(())
}

// ── 서명 ─────────────────────────────────────────────────────────────────────────────────

/// 조립 → 자체 검증 → 서명 → 트랜잭션 바이트. 반환 = (트랜잭션 전체, 우리 서명 64바이트).
#[cfg(test)]
pub(crate) fn sign_payment(kp: &SolKeypair, t: &PayTerms) -> Result<(Vec<u8>, [u8; 64]), String> {
    if kp.public_key() != t.owner {
        return Err("서명 키가 결제 계정과 다름".into());
    }
    let msg = build_message(t)?;
    verify_message(&msg, t)?;
    finish_signed_tx(kp, &msg)
}

pub(crate) fn finish_signed_tx(kp: &SolKeypair, msg: &[u8]) -> Result<(Vec<u8>, [u8; 64]), String> {
    let sig = kp.sign(msg);
    if !kp.verify(msg, &sig) {
        return Err("서명 확인 실패".into());
    }
    let mut tx = Vec::with_capacity(1 + 128 + msg.len());
    push_compact_u16(&mut tx, 2);
    tx.extend_from_slice(&[0u8; 64]); // feePayer 자리 — 페이실리테이터가 채운다
    tx.extend_from_slice(&sig);
    tx.extend_from_slice(msg);
    if tx.len() > MAX_TX_BYTES {
        return Err("트랜잭션이 1232바이트를 넘음(memo 가 너무 김)".into());
    }
    Ok((tx, sig))
}

#[cfg(test)]
mod tests;
