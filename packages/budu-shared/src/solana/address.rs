// 주소 — base58 ↔ 32바이트, 곡선 판정, ATA(PDA) 계산.

use super::*;
use sha2::{Digest, Sha256};

// ── 주소 ─────────────────────────────────────────────────────────────────────────────────

/// base58 문자열 → 32바이트. 길이가 정확히 32 가 아니면 None (앞뒤 공백은 허용).
/// 곡선 위 여부는 보지 않는다 — PDA(토큰 계정)도 주소다. 「지갑 주소여야 하는 자리」는 `is_on_curve` 를 따로 본다.
pub fn parse_pubkey(s: &str) -> Option<[u8; 32]> {
    let v = bs58::decode(s.trim()).into_vec().ok()?;
    v.try_into().ok()
}

/// 32바이트 → base58 문자열.
pub fn encode_pubkey(b: &[u8; 32]) -> String {
    bs58::encode(b).into_string()
}

/// ed25519 곡선 위의 점인가 (= 개인키가 있을 수 있는 주소). PDA 는 일부러 곡선 밖이다.
pub fn is_on_curve(b: &[u8; 32]) -> bool {
    curve25519_dalek::edwards::CompressedEdwardsY(*b)
        .decompress()
        .is_some()
}

/// `find_program_address` — 시드 + bump(255→0) + 프로그램 id + "ProgramDerivedAddress" 의 sha256 이
/// 곡선 밖에 떨어지는 첫 값. 솔라나 런타임과 같은 규칙.
pub fn find_program_address(seeds: &[&[u8]], program: &[u8; 32]) -> Option<([u8; 32], u8)> {
    for bump in (0u8..=255).rev() {
        let mut h = Sha256::new();
        for s in seeds {
            h.update(s);
        }
        h.update([bump]);
        h.update(program);
        h.update(b"ProgramDerivedAddress");
        let out: [u8; 32] = h.finalize().into();
        if !is_on_curve(&out) {
            return Some((out, bump));
        }
    }
    None
}

/// 지갑 `owner` 의 `mint` 연결 토큰 계정(ATA) 주소 (기존 SPL Token 프로그램).
/// 입력이 base58 32바이트가 아니면 None.
pub fn associated_token_address(owner: &str, mint: &str) -> Option<String> {
    associated_token_address_for_program(owner, mint, TOKEN_PROGRAM_ID)
}

/// 지정 토큰 프로그램(SPL Token 또는 Token-2022) 기준 ATA 주소. 시드 = [owner, 토큰 프로그램, mint].
pub fn associated_token_address_for_program(
    owner: &str,
    mint: &str,
    token_program: &str,
) -> Option<String> {
    let owner = parse_pubkey(owner)?;
    let mint = parse_pubkey(mint)?;
    let token = parse_pubkey(token_program)?;
    let ata_prog = parse_pubkey(ASSOCIATED_TOKEN_PROGRAM_ID)?;
    find_program_address(&[&owner, &token, &mint], &ata_prog).map(|(a, _)| encode_pubkey(&a))
}
