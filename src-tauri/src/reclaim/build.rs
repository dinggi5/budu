// 계정 닫기 트랜잭션 조립 · 자체 검증 · 서명.

use super::*;

/// 한 트랜잭션에 닫는 계정 수의 상한 — 넘으면 나눠서 닫는다(트랜잭션 크기 1232바이트 안에 넉넉히 든다).
pub(crate) const MAX_CLOSE: usize = 20;
/// SPL Token · Token-2022 공통 `CloseAccount` 명령 번호.
const IX_CLOSE_ACCOUNT: u8 = 9;

/// 닫을 계정 하나 — 계정 주소와 그 계정을 가진 토큰 프로그램.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Target {
    pub(crate) account: [u8; 32],
    pub(crate) program: [u8; 32],
}

fn token_programs() -> [[u8; 32]; 2] {
    [
        parse_pubkey(TOKEN_PROGRAM_ID).expect("상수"),
        parse_pubkey(TOKEN_2022_PROGRAM_ID).expect("상수"),
    ]
}

/// 이 묶음이 쓰는 토큰 프로그램(고정 순서: SPL Token → Token-2022).
fn programs_used(targets: &[Target]) -> Vec<[u8; 32]> {
    token_programs()
        .into_iter()
        .filter(|p| targets.iter().any(|t| t.program == *p))
        .collect()
}

fn check_targets(me: &[u8; 32], targets: &[Target]) -> Result<(), String> {
    if targets.is_empty() {
        return Err("닫을 계정이 없음".into());
    }
    if targets.len() > MAX_CLOSE {
        return Err("닫을 계정이 너무 많음".into());
    }
    let programs = token_programs();
    for (i, t) in targets.iter().enumerate() {
        if !programs.contains(&t.program) {
            return Err("토큰 프로그램이 아님".into());
        }
        if t.account == *me || programs.contains(&t.account) {
            return Err("닫을 수 없는 주소".into());
        }
        if targets[..i].iter().any(|prev| prev.account == t.account) {
            return Err("같은 계정이 두 번".into());
        }
    }
    Ok(())
}

/// 메시지 길이: 헤더3 + 계정 수1 + 32×(나 + 계정 K + 프로그램 P) + 블록해시32 + 명령 수1 + 명령 7×K.
fn message_len(k: usize, p: usize) -> usize {
    3 + 1 + 32 * (1 + k + p) + 32 + 1 + 7 * k
}

/// 레거시 메시지: 헤더 [서명 1, 읽기전용 서명 0, 읽기전용 비서명 P] · 계정 [나, 닫을 계정…, 토큰 프로그램…] · 블록해시 ·
/// 계정마다 명령 1개 = `CloseAccount`(계정 [닫을 계정, 예치금 받는 곳 = 나, 권한 = 나], 데이터 [9]).
/// 예치금이 돌아갈 곳은 언제나 서명하는 지갑 자신이다 — 다른 주소를 받는 인자가 없다.
pub(crate) fn build_close_message(
    me: &[u8; 32],
    targets: &[Target],
    blockhash: &[u8; 32],
) -> Result<Vec<u8>, String> {
    check_targets(me, targets)?;
    let programs = programs_used(targets);
    let k = targets.len();
    let mut m = Vec::with_capacity(message_len(k, programs.len()));
    m.extend_from_slice(&[1, 0, programs.len() as u8]);
    crate::send::push_compact_u16(&mut m, 1 + k + programs.len());
    m.extend_from_slice(me);
    for t in targets {
        m.extend_from_slice(&t.account);
    }
    for p in &programs {
        m.extend_from_slice(p);
    }
    m.extend_from_slice(blockhash);
    crate::send::push_compact_u16(&mut m, k);
    for (i, t) in targets.iter().enumerate() {
        let program_at = programs.iter().position(|p| *p == t.program).expect("위에서 모음");
        m.push((1 + k + program_at) as u8);
        crate::send::push_compact_u16(&mut m, 3);
        m.extend_from_slice(&[(1 + i) as u8, 0, 0]);
        crate::send::push_compact_u16(&mut m, 1);
        m.push(IX_CLOSE_ACCOUNT);
    }
    Ok(m)
}

/// 만든 바이트를 처음부터 다시 읽어 «내가 고른 계정을 닫고 예치금을 나에게 돌려주는 명령뿐» 인지 본다 —
/// 조립 코드가 틀려도 서명 전에 멈추게. 조립 함수의 중간값을 쓰지 않고 바이트만 읽는다.
pub(crate) fn verify_close_message(
    m: &[u8],
    me: &[u8; 32],
    targets: &[Target],
    blockhash: &[u8; 32],
) -> Result<(), String> {
    check_targets(me, targets)?;
    let k = targets.len();
    if m.len() < 4 {
        return Err("메시지 길이".into());
    }
    let p = m[2] as usize;
    if m[0] != 1 || m[1] != 0 || !(1..=2).contains(&p) {
        return Err("헤더".into());
    }
    if m.len() != message_len(k, p) || m[3] as usize != 1 + k + p {
        return Err("메시지 길이".into());
    }
    let key = |i: usize| &m[4 + 32 * i..4 + 32 * (i + 1)];
    if key(0) != me {
        return Err("서명 계정".into());
    }
    for (i, t) in targets.iter().enumerate() {
        if key(1 + i) != t.account {
            return Err(format!("계정 {i}"));
        }
    }
    let allowed = token_programs();
    for j in 0..p {
        if !allowed.iter().any(|a| key(1 + k + j) == a) {
            return Err("프로그램".into());
        }
    }
    if p == 2 && key(1 + k) == key(2 + k) {
        return Err("프로그램 중복".into());
    }
    let mut at = 4 + 32 * (1 + k + p);
    if &m[at..at + 32] != blockhash {
        return Err("블록해시".into());
    }
    at += 32;
    if m[at] as usize != k {
        return Err("명령 수".into());
    }
    at += 1;
    for (i, t) in targets.iter().enumerate() {
        let ix = &m[at..at + 7];
        let program_at = ix[0] as usize;
        if !(1 + k..1 + k + p).contains(&program_at) || key(program_at) != t.program {
            return Err(format!("명령 {i} 프로그램"));
        }
        // 계정 3개 [닫을 계정, 받는 곳 0 = 나, 권한 0 = 나] · 데이터 1바이트 [CloseAccount]
        if ix[1..] != [3, (1 + i) as u8, 0, 0, 1, IX_CLOSE_ACCOUNT] {
            return Err(format!("명령 {i} 모양"));
        }
        at += 7;
    }
    Ok(())
}

/// 조립 → 자체 검증 → 서명 → (트랜잭션 바이트, 서명).
pub(crate) fn sign_close(
    kp: &SolKeypair,
    targets: &[Target],
    blockhash: &[u8; 32],
) -> Result<(Vec<u8>, [u8; 64]), String> {
    let me = kp.public_key();
    let msg = build_close_message(&me, targets, blockhash)?;
    verify_close_message(&msg, &me, targets, blockhash)?;
    crate::send::sign_message(kp, msg)
}
