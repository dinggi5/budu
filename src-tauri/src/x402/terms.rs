// x402 결제 조건 대조, 위임장 메모 약속, 서명 직전 위임장 재검증.

use super::*;

pub(super) fn lock_blocked(to: &str, amt: &str) -> String {
    log_attempt("USDC", to, amt, "blocked", "reason:lock.emergency");
    ts!(
        "긴급 잠금이 켜져 있어 결제가 차단됐습니다. 해제 후 다시 시도하십시오.",
        "Emergency lock is on, so the payment was blocked. Turn it off and try again."
    )
    .into()
}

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

/// 판매자가 메모를 정하지 않았을 때 온체인 메모에 위임장 약속과(있으면) 비즈니스 기밀 메타데이터를 싣는다.
/// - `biz_meta` 가 비면 기존 `commit_mandate` 와 동일(`budu:<m32>:<nonce32>` 또는 `<nonce32>`).
/// - `biz_meta` 가 있고 `x25519` 모드면 X25519 공개키로 암호화해 온체인(`:x:`) 또는 온체인 해시+번들(`:xh:`)로 기록한다.
/// - `biz_meta` 가 있고 `sha256` 모드면 난수 솔트 SHA-256 해시(`:h:`)를 온체인에 기록한다.
/// - 판매자가 `terms.memo` 를 지정했으면 손대지 않는다(X25519 번들은 서명 뒤 `seal_seller_biz_cipher` 로 생성).
pub(crate) fn commit_wallet_memo(
    pay: &mut PayTerms,
    terms: &SvmTerms,
    mandate: Option<&crate::agent_shared::SignedNote>,
    biz_meta: &str,
    cfg: &crate::biz_privacy::BizPrivacyConfig,
) -> Result<Option<String>, String> {
    let clean = budu_shared::biz_memo::validate_biz_meta(biz_meta).map_err(|_| {
        ts!(
            "비즈니스 데이터 첨부가 2,048바이트를 넘거나 허용되지 않은 제어 문자를 포함해 결제를 중단했습니다.",
            "Business metadata exceeds 2,048 bytes or contains disallowed control characters, so nothing was paid."
        )
        .to_string()
    })?;
    if terms.memo.is_some() {
        if clean.is_empty() {
            return Ok(None);
        }
        // 판매자 메모가 우선 — SHA-256 해시는 온체인에 기록할 자리가 없으므로 닫힌 쪽으로 거부한다.
        if cfg.mode != crate::biz_privacy::MODE_X25519 {
            return Err(ts!(
                "판매자가 온체인 메모를 지정해 SHA-256 해시를 기록할 수 없습니다. X25519 암호화 모드를 켜거나 기밀 첨부를 비우고 다시 시도하십시오.",
                "This seller sets its own on-chain memo, so a SHA-256 hash can't be recorded. Switch to X25519 encryption or omit the attachment."
            )
            .into());
        }
        if budu_shared::biz_memo::parse_public_key(&cfg.pubkey).is_none() {
            return Err(ts!(
                "비즈니스 데이터 X25519 암호화 공개키가 올바르지 않습니다. 설정에서 공개키를 확인하십시오.",
                "The X25519 audit public key isn't valid. Check Business Privacy in Settings."
            )
            .into());
        }
        return Ok(None);
    }
    if clean.is_empty() {
        commit_mandate(pay, terms, mandate);
        return Ok(None);
    }
    let nonce = std::str::from_utf8(&pay.memo).map_err(|_| {
        ts!("결제 메모 난수가 올바르지 않습니다", "Invalid payment memo nonce").to_string()
    })?;
    let m_msg = mandate.map(|n| n.message.as_str());
    if cfg.mode == crate::biz_privacy::MODE_X25519 {
        let pk = budu_shared::biz_memo::parse_public_key(&cfg.pubkey).ok_or_else(|| {
            ts!(
                "비즈니스 데이터 X25519 암호화 공개키가 올바르지 않습니다. 설정에서 공개키를 확인하십시오.",
                "The X25519 audit public key isn't valid. Check Business Privacy in Settings."
            )
            .to_string()
        })?;
        let (memo, overflow) = budu_shared::biz_memo::build_x25519_memo(m_msg, nonce, &pk, clean)
            .map_err(|_| {
                ts!(
                    "비즈니스 데이터 암호화에 실패해 결제를 중단했습니다.",
                    "Couldn't encrypt the business metadata, so nothing was paid."
                )
                .to_string()
            })?;
        pay.memo = memo.into_bytes();
        Ok(overflow)
    } else if cfg.mode == crate::biz_privacy::MODE_SHA256 {
        let memo = budu_shared::biz_memo::build_hash_memo(m_msg, nonce, clean).ok_or_else(|| {
            ts!(
                "비즈니스 데이터 해시 생성에 실패해 결제를 중단했습니다.",
                "Couldn't hash the business metadata, so nothing was paid."
            )
            .to_string()
        })?;
        pay.memo = memo.into_bytes();
        Ok(None)
    } else {
        Err(ts!(
            "알 수 없는 비즈니스 데이터 보호 모드가 설정돼 있어 결제를 중단했습니다.",
            "Unknown business data protection mode, so nothing was paid."
        )
        .into())
    }
}

/// 판매자가 `terms.memo` 를 지정해 온체인 메모를 덮을 수 없을 때, 서명 직후 tx 서명(`payment_sig`)에 묶은
/// X25519 암호문을 만들어 로컬 내역·검증 링크 번들(`b`)에만 첨부한다. 실패 시 조용히 버리지 않고 Err 를 반환한다.
pub(crate) fn seal_seller_biz_cipher(
    terms: &SvmTerms,
    biz_meta: &str,
    cfg: &crate::biz_privacy::BizPrivacyConfig,
    payment_sig: &str,
) -> Result<Option<String>, String> {
    if terms.memo.is_none() {
        return Ok(None);
    }
    let clean = budu_shared::biz_memo::validate_biz_meta(biz_meta).map_err(|_| {
        ts!(
            "비즈니스 데이터 첨부가 올바르지 않아 결제를 중단했습니다.",
            "Invalid business metadata, so nothing was paid."
        )
        .to_string()
    })?;
    if clean.is_empty() {
        return Ok(None);
    }
    if cfg.mode != crate::biz_privacy::MODE_X25519 {
        return Err(ts!(
            "판매자 메모 결제에는 X25519 암호화 모드만 사용할 수 있습니다.",
            "Seller-memo payments require X25519 encryption mode for confidential metadata."
        )
        .into());
    }
    let pk = budu_shared::biz_memo::parse_public_key(&cfg.pubkey).ok_or_else(|| {
        ts!(
            "비즈니스 데이터 X25519 암호화 공개키가 올바르지 않습니다.",
            "The X25519 audit public key isn't valid."
        )
        .to_string()
    })?;
    budu_shared::biz_memo::seal_x25519(&pk, "-", payment_sig, clean)
        .map(Some)
        .map_err(|_| {
            ts!(
                "비즈니스 데이터 암호화에 실패해 서명을 보내지 않았습니다.",
                "Couldn't encrypt the business metadata, so the signature wasn't sent."
            )
            .to_string()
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
    // 원래 요청을 검증한 키(또는 위임장의 에이전트 키)와 지금 등록된 키가 다르면 키 교체가 일어난 것 → 중단.
    let key_changed = (!who.agent_key.is_empty() && who.agent_key != pk)
        || who.mandate.as_ref().is_some_and(|orig| orig.body.agent_key != pk);
    if key_changed {
        let why = ts!(
            "결제 도중 이 AI의 등록 키가 바뀌어 결제를 막았습니다",
            "this AI's registered key changed during approval, so the payment was blocked"
        )
        .to_string();
        return Err(("reason:mandate.stale".into(), why));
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

pub(super) fn session_locked(expected: Option<u64>) -> bool {
    expected.is_some_and(|g| crate::session::lock_gen() != g)
}

pub(super) enum CommitOutcome {
    Ok,
    Locked,
    SessionLocked,
    LogFailed(Option<String>),
}

/// 긴급 잠금·세션 잠금 세대를 잠금 게이트 안에서 최종 대조하고 서명 완료 내역을 기록한다.
pub(super) fn commit_signed_row(
    lock_gen: u64,
    session_gen: Option<u64>,
    to: &str,
    amt: &str,
    signature: &str,
    extra: crate::history::RowExtra<'_>,
) -> CommitOutcome {
    let _gate = crate::lock::lock_gate();
    if crate::lock::read_lock() || crate::lock::lock_generation() != lock_gen {
        return CommitOutcome::Locked;
    }
    if session_locked(session_gen) {
        return CommitOutcome::SessionLocked;
    }
    match crate::history::log_signed("USDC", to, amt, signature, extra) {
        Ok(_) => CommitOutcome::Ok,
        Err(row) => CommitOutcome::LogFailed(row),
    }
}
