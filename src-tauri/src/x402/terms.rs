// x402 결제 조건 대조, 위임장 메모 약속, 서명 직전 위임장 재검증.

use super::*;

/// 활성 클러스터의 CAIP-2 (`solana:` + genesis 앞 32자).
pub(crate) fn caip2_of(genesis: &str) -> String {
    format!("solana:{}", &genesis[..32.min(genesis.len())])
}

/// 조건을 블록해시 없이 해석·대조한다 (순수 — 테스트가 직접 부른다).
///
/// 🔴 MCP 가 고른 조건을 그대로 믿지 않는다 — 요청 파일은 같은 사용자 권한의 아무 프로세스나 쓸 수 있다.
/// 사람이 승인 창에서 본 것은 `to`·`amount`(십진) 이므로 서명할 조건이 그 둘과 **정확히** 같아야 하고,
/// 네트워크·민트는 활성 클러스터의 것이어야 한다.
pub(crate) fn resolve_terms(
    terms: &SvmTerms,
    to: &str,
    amount_usdc: &str,
    owner: [u8; 32],
) -> Result<PayTerms, String> {
    let chain = active_chain();
    let bad = |what: &str| -> String {
        format!(
            "{} ({what})",
            ts!(
                "결제 조건이 이 지갑과 맞지 않아 서명하지 않았습니다. 아무것도 결제하지 않았습니다",
                "The payment terms don't match this wallet, so nothing was signed or paid"
            )
        )
    };
    if terms.network != caip2_of(chain.genesis_hash) {
        return Err(bad("network"));
    }
    if terms.asset != chain.usdc_mint {
        return Err(bad("asset"));
    }
    // base58 은 대소문자를 가린다 — 정확히 같아야 같은 주소.
    if terms.pay_to != to.trim() {
        return Err(bad("payTo"));
    }
    let pay_to = parse_pubkey(&terms.pay_to).ok_or_else(|| bad("payTo"))?;
    let fee_payer = parse_pubkey(&terms.fee_payer).ok_or_else(|| bad("feePayer"))?;
    if fee_payer == owner {
        return Err(bad("feePayer"));
    }
    let amount: u64 = terms
        .amount
        .trim()
        .parse()
        .ok()
        .filter(|&a| a > 0 && terms.amount.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| bad("amount"))?;
    let shown: u128 = parse_usdc_nonneg(amount_usdc.trim(), chain.usdc_decimals)?;
    if shown != u128::from(amount) {
        return Err(bad("amount"));
    }
    let memo = match &terms.memo {
        Some(m) => {
            // 숨은 문자(제어·방향) 검사는 MCP 도 하지만 요청 파일은 아무나 쓴다 — 자율·작업 예산 경로엔 사람 눈이 없다.
            // `budu:` 는 지갑이 쓰는 위임장 약속 자리 — 판매자가 그 글자를 고르면 다른 위임장 아래 결제로 보이게 꾸밀 수 있다.
            if m.is_empty()
                || m.len() > MAX_MEMO_BYTES
                || m.chars().any(crate::policy::is_hidden_char)
                || m.starts_with(crate::agent_shared::MEMO_PREFIX)
            {
                return Err(bad("memo"));
            }
            m.as_bytes().to_vec()
        }
        None => svm_x402::random_memo(),
    };
    Ok(PayTerms {
        fee_payer,
        owner,
        mint: parse_pubkey(chain.usdc_mint).ok_or_else(|| bad("asset"))?,
        pay_to,
        amount,
        decimals: chain.usdc_decimals,
        memo,
        blockhash: [0u8; 32], // 한도 예약 뒤에 받는다
    })
}

/// 판매자가 메모를 정하지 않았고 위임장 아래 결제면 메모에 위임장 약속을 싣는다 — `budu:<위임장 해시>:<난수>`
/// (`budu-shared/agent_shared.rs` 결제 메모 절). 난수는 `resolve_terms` 가 이미 넣은 16바이트 hex 를 그대로 쓴다.
/// 판매자 메모가 있으면 손대지 않는다 — 판매자가 그 글자를 대조한다(그때 끈은 조달 영수증이 대신한다).
pub(crate) fn commit_mandate(
    pay: &mut PayTerms,
    terms: &SvmTerms,
    mandate: Option<&crate::agent_shared::SignedNote>,
) {
    let (None, Some(note)) = (&terms.memo, mandate) else {
        return;
    };
    let Ok(nonce) = std::str::from_utf8(&pay.memo) else {
        return;
    };
    if let Some(memo) = crate::agent_shared::mandate_memo(&note.message, nonce) {
        pay.memo = memo.into_bytes();
    }
}

/// 서명 직전 위임장 재검증 — 블록해시 대기 중 만료·축소·키 교체/회수·위임장 변경이 일어났으면 서명을 막고,
/// 통과 시 실제 커밋할 위임장 id 를 돌려준다.
pub(super) fn revalidate_mandate_before_sign(
    who: &crate::agents::Who,
    chain_id: u64,
    from: &str,
    to: &str,
    amount_units: u64,
) -> Result<String, (String, String)> {
    if let Err(deny) = who.check_reason(to, amount_units) {
        return Err((deny.code(), deny.message()));
    }
    if who.agent.is_empty() {
        return Ok(String::new());
    }
    let reg = crate::agents::registry();
    let Some(pk) = reg.key_of(&who.agent) else {
        let why = ts!(
            "이 AI의 등록 키가 회수되어 결제를 막았습니다",
            "this AI's registered key was revoked, so the payment was blocked"
        )
        .to_string();
        return Err(("reason:mandate.stale".into(), why));
    };
    // 원래 승인에 쓰인 위임장의 에이전트 키와 지금 등록된 키가 다르면 키 교체가 일어난 것 → 중단.
    if let Some(orig) = &who.mandate {
        if orig.body.agent_key != pk {
            let why = ts!(
                "결제 도중 이 AI의 등록 키가 바뀌어 결제를 막았습니다",
                "this AI's registered key changed during approval, so the payment was blocked"
            )
            .to_string();
            return Err(("reason:mandate.stale".into(), why));
        }
    }
    let fresh = crate::agents::current_mandate(&who.agent, pk, chain_id, from)
        .map_err(|e| ("reason:mandate.unreadable".to_string(), e))?;
    if let Some(c) = &fresh {
        if let Err(deny) = crate::agents::check_reason(c, to, amount_units) {
            return Err((deny.code(), deny.message()));
        }
        // 승인 시점에 없던 위임장이 도중에 새로 생겼거나 판이 바뀌었으면 최신 위임장 id 를 커밋에 반영한다.
        return Ok(c.body.id.clone());
    }
    if !who.mandate_id().is_empty() {
        let why = ts!(
            "결제 도중 AI 예산이 종료되어 결제를 막았습니다",
            "the AI budget was revoked during approval, so the payment was blocked"
        )
        .to_string();
        return Err(("reason:mandate.revoked".into(), why));
    }
    Ok(String::new())
}
