// 전송 전 부분 서명 솔라나 v0 트랜잭션 검증.

use crate::tf;

/// GUI 가 돌려준 부분 서명 v0 트랜잭션이 이번 요청의 계정·조건·서명과 일치하는지 전송 전에 검증한다.
/// 다른 요청의 서명이나 변조된 페이로드가 엉뚱한 판매자에게 전달되는 것을 막는다.
pub(super) fn verify_signed_x402_tx(
    signed: &crate::policy::SvmSigned,
    expected_payer: &str,
    terms: &crate::policy::SvmTerms,
    decimals: u8,
) -> Result<(), String> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    use ed25519_dalek::{Signature, VerifyingKey};

    let bad = |why: &str| {
        tf!(
            "지갑에서 받은 서명 트랜잭션이 이번 결제 조건과 맞지 않아 전송하지 않았습니다({why}). 아무것도 전송하지 않았습니다.",
            "The signed transaction from the wallet doesn't match this payment's terms ({why}), so nothing was sent."
        )
    };
    let tx = B64.decode(signed.transaction.trim()).map_err(|_| bad("base64"))?;
    // 솔라나 패킷 크기 상한(1232바이트) 및 v0 부분 서명 최소 길이 검사.
    if tx.len() > 1232 || tx.len() < 1 + 128 + 1 + 3 + 1 + 8 * 32 + 32 + 1 {
        return Err(bad("len"));
    }
    if tx[0] != 2 {
        return Err(bad("sig_count"));
    }
    // 수수료 지불자(페이실리테이터) 서명 슬롯은 반드시 비어(0×64) 있어야 한다.
    if tx[1..65] != [0u8; 64] {
        return Err(bad("fee_payer_sig"));
    }
    let owner_sig_bytes: [u8; 64] = tx[65..129].try_into().map_err(|_| bad("sig"))?;
    if bs58::encode(owner_sig_bytes).into_string() != signed.signature.trim() {
        return Err(bad("sig_mismatch"));
    }
    let msg = &tx[129..];
    if msg[0] != 0x80 || msg[1..4] != [2, 1, 4] || msg[4] != 8 {
        return Err(bad("header"));
    }
    let mut accounts = [[0u8; 32]; 8];
    for (i, slot) in accounts.iter_mut().enumerate() {
        let start = 5 + i * 32;
        slot.copy_from_slice(&msg[start..start + 32]);
    }
    let fee_payer = crate::solana::parse_pubkey(&terms.fee_payer).ok_or_else(|| bad("feePayer"))?;
    let owner = crate::solana::parse_pubkey(expected_payer).ok_or_else(|| bad("payer"))?;
    let mint = crate::solana::parse_pubkey(&terms.asset).ok_or_else(|| bad("asset"))?;
    let src_ata = crate::solana::associated_token_address(expected_payer, &terms.asset)
        .and_then(|a| crate::solana::parse_pubkey(&a))
        .ok_or_else(|| bad("src_ata"))?;
    let dst_ata = crate::solana::associated_token_address(&terms.pay_to, &terms.asset)
        .and_then(|a| crate::solana::parse_pubkey(&a))
        .ok_or_else(|| bad("dst_ata"))?;
    let tok_prog = crate::solana::parse_pubkey(crate::solana::TOKEN_PROGRAM_ID).ok_or_else(|| bad("token_prog"))?;
    let cb_prog = crate::solana::parse_pubkey("ComputeBudget111111111111111111111111111111").ok_or_else(|| bad("cb_prog"))?;
    let memo_prog = crate::solana::parse_pubkey("MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr").ok_or_else(|| bad("memo_prog"))?;
    if accounts[0] != fee_payer || accounts[1] != owner {
        return Err(bad("signers"));
    }
    let vk = VerifyingKey::from_bytes(&owner).map_err(|_| bad("verifying_key"))?;
    let sig = Signature::from_bytes(&owner_sig_bytes);
    vk.verify_strict(msg, &sig).map_err(|_| bad("sig_verify"))?;
    let bh_start = 5 + 8 * 32;
    let bh: [u8; 32] = msg[bh_start..bh_start + 32].try_into().map_err(|_| bad("blockhash"))?;
    if !signed.blockhash.trim().is_empty()
        && crate::solana::parse_pubkey(signed.blockhash.trim()) != Some(bh)
    {
        return Err(bad("blockhash_mismatch"));
    }
    let want_amount: u64 = terms.amount.trim().parse().map_err(|_| bad("amount"))?;
    let mut pos = bh_start + 32;
    let (ix_count, used) = read_shortvec(&msg[pos..]).ok_or_else(|| bad("ix_count"))?;
    pos += used;
    let mut transfer_count = 0usize;
    let mut memo_count = 0usize;
    let mut memo_ok = terms.memo.is_none();
    for _ in 0..ix_count {
        let prog_idx = *msg.get(pos).ok_or_else(|| bad("ix_prog"))? as usize;
        pos += 1;
        let (acc_len, u1) = read_shortvec(&msg[pos..]).ok_or_else(|| bad("ix_accs"))?;
        pos += u1;
        let accs = msg.get(pos..pos + acc_len).ok_or_else(|| bad("ix_accs_slice"))?;
        pos += acc_len;
        let (data_len, u2) = read_shortvec(&msg[pos..]).ok_or_else(|| bad("ix_data"))?;
        pos += u2;
        let data = msg.get(pos..pos + data_len).ok_or_else(|| bad("ix_data_slice"))?;
        pos += data_len;
        let Some(prog) = accounts.get(prog_idx) else {
            return Err(bad("prog_oob"));
        };
        if *prog == tok_prog {
            if accs.len() == 4
                && accounts.get(accs[0] as usize) == Some(&src_ata)
                && accounts.get(accs[1] as usize) == Some(&mint)
                && accounts.get(accs[2] as usize) == Some(&dst_ata)
                && accounts.get(accs[3] as usize) == Some(&owner)
                && data.len() == 10
                && data[0] == 12
                && data[1..9] == want_amount.to_le_bytes()
                && data[9] == decimals
            {
                transfer_count += 1;
            } else {
                return Err(bad("transfer_terms"));
            }
        } else if *prog == cb_prog {
            if !accs.is_empty() || data.is_empty() || data.len() > 9 {
                return Err(bad("compute_budget"));
            }
        } else if *prog == memo_prog {
            memo_count += 1;
            if let Some(want_memo) = terms.memo.as_deref() {
                if data == want_memo.as_bytes() {
                    memo_ok = true;
                } else {
                    return Err(bad("memo_mismatch"));
                }
            }
        } else {
            return Err(bad("unexpected_program"));
        }
    }
    if transfer_count != 1 {
        return Err(bad("transfer_count"));
    }
    if !memo_ok || memo_count > 1 {
        return Err(bad("memo_mismatch"));
    }
    // v0 주소 조회표(ALT)는 반드시 0개이고 뒤에 남은 바이트가 없어야 한다.
    if msg.get(pos) != Some(&0) || pos + 1 != msg.len() {
        return Err(bad("alt_or_trailing"));
    }
    Ok(())
}

fn read_shortvec(b: &[u8]) -> Option<(usize, usize)> {
    let mut val: usize = 0;
    for i in 0..3 {
        let byte = *b.get(i)?;
        val |= ((byte & 0x7f) as usize) << (7 * i);
        if byte & 0x80 == 0 {
            if (i > 0 && byte == 0) || val > u16::MAX as usize {
                return None;
            }
            return Some((val, i + 1));
        }
    }
    None
}
