// 송금 실행 본체 — 멱등·중복 송금 가드, 잔액·계좌 확인, 블록해시, 서명, 선기록, 전송, 단기 폴링.

use super::*;

pub(super) static SEND_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) fn has_pending() -> bool {
    get_sends().iter().any(|r| r.status == "sending")
}

pub(super) fn lock_msg() -> String {
    ts!(
        "긴급 잠금이 켜져 있어 보내지 않았습니다. 해제 후 다시 시도하십시오.",
        "Emergency lock is on, so nothing was sent. Turn it off and try again."
    )
    .into()
}

fn not_sent(e: String) -> String {
    let e = redact_urls(&e);
    tf!(
        "네트워크 확인에 실패해 보내지 않았습니다 ({e})",
        "Couldn't check the network, so nothing was sent ({e})"
    )
}

fn self_check_failed(e: String) -> String {
    tf!(
        "송금 트랜잭션 자체 검증에 실패해 서명하지 않았습니다 ({e})",
        "The transfer failed its self-check, so nothing was signed ({e})"
    )
}

pub(crate) fn not_wallet_msg() -> String {
    ts!(
        "받는 주소가 지갑 주소가 아닙니다(프로그램이 만든 주소). 지갑 주소로만 보냅니다.",
        "That isn't a wallet address (it's program-derived). Send to wallet addresses only."
    )
    .into()
}

/// 송금 기록과 요청 토큰이 같은 자산인지 비교한다.
/// 임의 SPL 토큰은 심볼(표시명)이 바뀌어도 중복·멱등 가드가 뚫리지 않도록 민트 주소로 식별한다.
fn same_asset(rec: &SolSend, token: &Token) -> bool {
    if token.mint_str().is_empty() {
        rec.mint.is_empty() && rec.token == token.name()
    } else {
        rec.mint == token.mint_str()
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn send_inner(
    password: &str,
    token: Token,
    to: &str,
    amount: &str,
    expected_from: &str,
    intent_id: &str,
    allow_create_ata: bool,
    max_sol_need: Option<u64>,
    lock_gen: u64,
) -> Result<SolSendResult, String> {
    // 같은 지갑 폴더를 쓰는 앱이 하나뿐임을 쥐지 못했으면 직접 송금도 막는다.
    if !crate::store::app_lock_held() {
        return Err(ts!(
            "다른 Budu 가 같은 지갑을 쓰고 있지 않은지 확인하지 못해 송금을 막았습니다. ~/.budu/app.lock 권한을 확인하고 앱을 다시 시작해 주십시오.",
            "Transfers are blocked because Budu couldn't confirm it's the only copy using this wallet. Check ~/.budu/app.lock permissions, then restart the app."
        )
        .into());
    }
    let chain = active_chain();
    let rpc = effective_rpc();
    let c = client()?;
    let to = parse_to_addr(to)?;
    let to_key = parse_pubkey(&to).ok_or("bad address")?;
    if !solana::is_on_curve(&to_key) {
        return Err(not_wallet_msg());
    }
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        return Err(lock_msg());
    }
    // 멱등 송금 식별자 확인을 민트 재조회보다 먼저 수행해, 첫 송금 뒤 민트가 일시정지되거나 RPC 가 흔들려도 기존 결과를 돌려준다.
    if !intent_id.is_empty() {
        if let Some(prev) = get_sends().into_iter().find(|r| r.intent_id == intent_id) {
            let expected_units = match &token {
                Token::Sol => parse_sol(amount)?,
                Token::Usdc => parse_usdc(amount, chain.usdc_decimals)?,
                Token::Spl { symbol, .. } => parse_token_amount(amount, prev.decimals, symbol)?,
            };
            let same_tuple = same_asset(&prev, &token)
                && prev.to == to
                && prev.units == expected_units
                && (prev.from.is_empty() || prev.from == expected_from.trim());
            if !same_tuple {
                return Err(ts!(
                    "송금 식별자가 다른 송금 조건과 충돌했습니다. 시트를 닫고 다시 열어 주십시오.",
                    "That transfer ID conflicts with different transfer details. Close and reopen the sheet."
                )
                .into());
            }
            if needs_reconcile(&prev) {
                check_inner().await;
            }
            if let Some(latest_row) = get_sends().into_iter().find(|r| r.intent_id == intent_id) {
                if matches!(latest_row.status.as_str(), "confirmed" | "sending" | "unknown") {
                    return Ok(SolSendResult {
                        signature: latest_row.signature,
                        status: latest_row.status,
                    });
                }
            }
        }
    }
    let (units, spl_mint_info) = match &token {
        Token::Sol => (parse_sol(amount)?, None),
        Token::Usdc => (parse_usdc(amount, chain.usdc_decimals)?, None),
        Token::Spl { mint, symbol } => {
            let info = solana::fetch_mint_info(&c, &rpc, chain.genesis_hash, mint)
                .await
                .map_err(|e| crate::balance::describe(e, chain.genesis_hash))?;
            spl::ensure_mint_sendable(&info)?;
            (parse_token_amount(amount, info.decimals, symbol)?, Some(info))
        }
    };
    // 🔴 결말을 모르는 앞 송금이 있으면 새로 보내지 않는다 — 사람이 «안 갔나?» 하고 같은 걸 다시 보내면 이중 송금이다.
    //    먼저 체인에 물어 끝낼 수 있는 건 끝낸다. 그 사이 앞 송금이 방금 확정(confirmed)됐거나 결말 모름(unknown)으로
    //    바뀌었으면 같은 호출에서 바로 두 번째 송금을 내지 않고 멈춘다.
    if has_pending() {
        let pending_before: Vec<String> = get_sends()
            .into_iter()
            .filter(|r| r.status == "sending")
            .map(|r| r.signature)
            .collect();
        check_inner().await;
        if has_pending() {
            return Err(ts!(
                "앞서 보낸 송금의 결과를 아직 모릅니다. 나갔을 수 있으니 1~2분 뒤 다시 시도하십시오. 계속 이러면 지정한 RPC 가 결과 조회를 못 하는 것일 수 있습니다 — 설정의 RPC 서버를 확인하십시오.",
                "An earlier transfer's outcome isn't known yet. It may have gone through — try again in a minute or two. If this keeps happening, your RPC may not support looking up results — check the RPC server in Settings."
            )
            .into());
        }
        let rows_after = get_sends();
        let became_confirmed = rows_after
            .iter()
            .any(|r| pending_before.contains(&r.signature) && r.status == "confirmed");
        if became_confirmed {
            return Err(ts!(
                "앞서 보낸 송금이 방금 체인에서 확인됐습니다. 중복 송금을 막으려 새로 보내지 않았습니다 — 잔액과 내역을 확인하십시오.",
                "Your earlier transfer was just confirmed on-chain, so nothing new was sent to prevent a duplicate. Check your balance and history."
            )
            .into());
        }
        let became_unknown = rows_after
            .iter()
            .any(|r| pending_before.contains(&r.signature) && r.status == "unknown");
        if became_unknown {
            return Err(ts!(
                "앞서 보낸 송금의 체인 결과를 RPC 기록 범위 때문에 확인하지 못했습니다(결말 모름). 중복 송금을 막으려 새로 보내지 않았습니다 — 탐색기에서 확인하십시오.",
                "Your earlier transfer moved to unknown because the RPC didn't retain history for that slot. Nothing new was sent to prevent a duplicate — check the explorer first."
            )
            .into());
        }
    }
    // 같은 조건(토큰·받는 주소·금액·계정)의 최근 미해결 `unknown` 송금이 남아 있으면 시트를 다시 열어도 중복 송금하지 않는다.
    if let Some(unk) = get_sends().into_iter().find(|r| {
        r.status == "unknown"
            && same_asset(r, &token)
            && r.to == to
            && r.units == units
            && (r.from.is_empty() || r.from == expected_from.trim())
            && now_secs().saturating_sub(r.ts) < 3600
    }) {
        return Err(tf!(
            "같은 주소·금액의 이전 송금({})이 아직 «결말 모름» 상태입니다. 중복 송금을 막으려 보내지 않았습니다 — 탐색기에서 확인하거나 RPC 를 바꾼 뒤 다시 확인하십시오.",
            "An identical recent transfer ({}) still has an unknown outcome, so nothing was sent to avoid a duplicate. Check the explorer or verify with another RPC first.",
            unk.signature
        ));
    }
    // 12단어는 바로 버린다(Zeroizing) — 보내기는 작업 예산처럼 키를 들고 있지 않는다.
    let (signer, _phrase) = unlock_signer_keep(password)?;
    // 사람이 시트에서 본 «보내는 계정» 과 지금 서명할 계정이 같아야 한다(x402 의 ensure_request_account 와 같은 뜻).
    if signer.address() != expected_from.trim() {
        return Err(ts!(
            "시트를 연 뒤 계정이 바뀌었습니다. 보내지 않았습니다 — 시트를 다시 여십시오.",
            "The account changed after you opened this sheet. Nothing was sent — reopen it."
        )
        .into());
    }
    if to == signer.address() {
        return Err(ts!("받는 주소가 이 지갑 주소입니다", "That's this wallet's own address").into());
    }
    if to == SYSTEM_PROGRAM {
        return Err(ts!(
            "받는 주소가 올바른 솔라나 주소가 아닙니다",
            "That recipient isn't a valid Solana address"
        )
        .into());
    }
    let owner = signer.address();
    let (info, rent) = tokio::join!(
        rpc_call(&c, &rpc, "getAccountInfo", json!([to, {"commitment": "confirmed", "encoding": "base64"}])),
        fetch_rent_strict(&c, &rpc),
    );
    let to_exists = wallet_account_exists(&info.map_err(|e| not_sent(e.to_string()))?)?;
    let rent = rent.map_err(not_sent)?;
    let prio = Priority::current();

    let mut spl_plan: Option<spl::SplSendPlan> = None;
    match &token {
        Token::Sol => {
            let balance = rpc_call(&c, &rpc, "getBalance", json!([owner, {"commitment": "confirmed"}]))
                .await
                .map_err(|e| not_sent(e.to_string()))?
                .pointer("/value")
                .and_then(Value::as_u64)
                .ok_or_else(|| not_sent("getBalance".into()))?;
            check_quoted(sol_fee(prio), max_sol_need)?;
            check_amounts(balance, units, to_exists, &rent, sol_fee(prio))?;
        }
        Token::Usdc => {
            let usdc_info = solana::MintInfo {
                decimals: chain.usdc_decimals,
                program: solana::TOKEN_PROGRAM_ID.to_string(),
                ata_space: 165,
                unsupported_send_reason: None,
            };
            spl_plan = Some(
                spl::verify_spl_send(
                    &c, &rpc, chain.genesis_hash, &owner, &to, chain.usdc_mint, "USDC",
                    &usdc_info, units, allow_create_ata, max_sol_need, prio, rent,
                )
                .await?,
            );
        }
        Token::Spl { mint, symbol } => {
            let info = spl_mint_info.as_ref().ok_or("mint info missing")?;
            spl_plan = Some(
                spl::verify_spl_send(&c, &rpc, chain.genesis_hash, &owner, &to, mint, symbol, info, units, allow_create_ata, max_sol_need, prio, rent).await?,
            );
        }
    }

    let latest = solana::fetch_latest_blockhash(&c, &rpc, chain.genesis_hash).await.map_err(not_sent)?;
    if latest.slot == 0 || latest.last_valid_block_height == 0 {
        return Err(not_sent(ts!("블록해시 슬롯·만료 높이 누락", "missing blockhash slot or expiry height").into()));
    }
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        return Err(lock_msg());
    }
    let from_key = signer.public_key();
    let msg = match &token {
        Token::Sol => {
            let m = build_verified_transfer_message(&from_key, &to_key, units, &latest.blockhash, prio)
                .map_err(self_check_failed)?;
            crate::simulate::verify_sol_send_before_sign(&c, &rpc, chain, &m, &from_key, &to_key, units, sol_fee(prio))
                .await?;
            m
        }
        Token::Usdc | Token::Spl { .. } => {
            let plan = spl_plan.as_ref().ok_or("spl plan missing")?;
            let tt = TokenTransfer {
                from: &from_key, from_account: &plan.source_key, to: &to_key,
                mint: &plan.mint_key, token_program: &plan.program,
                decimals: plan.decimals, units, blockhash: &latest.blockhash,
            };
            let m = build_verified_token_message(&tt, allow_create_ata, prio).map_err(self_check_failed)?;
            crate::simulate::verify_token_send_before_sign(&c, &rpc, chain, &m, &tt, token.name(), allow_create_ata, plan.max_sol_debit)
                .await?;
            m
        }
    };
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        return Err(lock_msg());
    }
    let (tx, sig) = sign_message(&signer, msg).map_err(self_check_failed)?;
    let signature = bs58::encode(sig).into_string();
    let rec_decimals = match &token {
        Token::Spl { .. } => spl_plan.as_ref().map(|p| p.decimals).unwrap_or(0),
        _ => 0,
    };

    // 🔴 긴급 잠금 활성화와 선기록을 한 줄로 세운다 — 못 적거나 잠겼으면 보내지 않는다.
    let pre_err: Option<String> = {
        let _gate = crate::lock::lock_gate();
        if read_lock() || crate::lock::lock_generation() != lock_gen {
            Some(lock_msg())
        } else {
            match prepend(SolSend {
                ts: now_secs(),
                to: to.clone(),
                token: token.name().into(),
                units,
                signature: signature.clone(),
                status: "sending".into(),
                detail: String::new(),
                valid_until: latest.last_valid_block_height,
                slot: Some(latest.slot),
                intent_id: intent_id.to_string(),
                finalized: false,
                from: owner.clone(),
                chain_id: chain.chain_id,
                units_str: units.to_string(),
                mint: token.mint_str().into(),
                decimals: rec_decimals,
            }) {
                Ok(()) => None,
                Err(in_place) => {
                    let msg = String::from(ts!(
                        "보낸 기록을 저장하지 못해 보내지 않았습니다 — 디스크 공간을 확인하십시오.",
                        "Couldn't save the record, so nothing was sent — check disk space."
                    ));
                    if in_place {
                        let _ = update(&signature, "failed", &msg, true);
                    }
                    Some(msg)
                }
            }
        }
    };
    if let Some(msg) = pre_err {
        return Err(msg);
    }

    // 전송 직전 긴급 잠금 세대 최종 확인 — 잠금이 끼었으면 RPC 에 내보내지 않고 기록을 failed 로 닫는다.
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        let _ = update(&signature, "failed", &lock_msg(), true);
        return Err(lock_msg());
    }

    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    let sent = rpc_call(
        &c,
        &rpc,
        "sendTransaction",
        json!([B64.encode(&tx), {"encoding": "base64", "preflightCommitment": "confirmed"}]),
    )
    .await;
    match sent {
        Ok(_) => {}
        Err(RpcError::Rpc { code, message }) if surely_rejected(code, &message) => {
            let why = redact_urls(&message);
            let _ = update(&signature, "failed", &why, true);
            return Err(tf!(
                "네트워크가 송금을 받지 않았습니다. 아무것도 나가지 않았습니다 ({why})",
                "The network refused the transfer. Nothing was sent ({why})"
            ));
        }
        Err(_) => {}
    }
    // 25초까지 기다려 본다(RPC 가 느려도 전체 상한). 못 보면 «보내는 중» 으로 두고 화면이 나중에 다시 확인한다.
    let poll = async {
        for _ in 0..14 {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            if let Ok((
                s @ (SigStatus::ConfirmedOk | SigStatus::FinalizedOk | SigStatus::FinalizedFailed),
                _,
            )) = signature_status(&c, &rpc, &signature).await
            {
                return Some(s);
            }
        }
        None
    };
    if let Ok(Some(st)) = tokio::time::timeout(std::time::Duration::from_secs(25), poll).await {
        let (status, fin) = match st {
            SigStatus::FinalizedOk => ("confirmed", true),
            SigStatus::ConfirmedOk => ("confirmed", false),
            SigStatus::FinalizedFailed => ("failed", true),
            _ => ("sending", false),
        };
        if update(&signature, status, "", fin).is_ok() {
            return Ok(SolSendResult {
                signature,
                status: status.into(),
            });
        }
    }
    Ok(SolSendResult {
        signature,
        status: "sending".into(),
    })
}
