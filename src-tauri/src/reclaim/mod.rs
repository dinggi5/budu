// 빈 토큰 계정 닫기 — 잔액이 0 인 토큰 계정을 닫고 묶여 있던 SOL 예치금을 지갑으로 돌려받는다.
//
// 보내기(send/mod.rs)와 같은 «사람의 길» 이다 — AI(MCP)에는 이 명령이 없고, 언제나 사람이 비밀번호로 서명한다.
// 돈이 지갑 밖으로 나가지 않는다: 예치금이 돌아갈 곳은 서명하는 지갑 자신으로 고정이고, 드는 것은 수수료뿐이다.
//
// 순서 «비번 → 계정 다시 확인(여전히 비었나) → 수수료 확인 → 블록해시(클러스터 확인) → 조립 → 자체 검증 → 서명 → 보내기 → 확인».
// 트랜잭션은 레거시 메시지 하나 — 손으로 직렬화한다(send/mod.rs 와 같은 원칙). 계정마다 `CloseAccount` 명령 하나.
//
// 기록 파일을 따로 두지 않는다 — 같은 계정을 두 번 닫으려 해도 두 번째는 체인이 거절할 뿐 잃는 것이 없다(이중 송금이 없다).
// 닫을 수 있는 계정의 기준은 scan.rs 에 있다: 기본 토큰 USDC 계좌 · 래핑된 SOL · 동결된 계정 · 닫기 권한이 따로 있는 계정 ·
// 확인하지 못한 Token-2022 확장이 붙은 계정 · 새 계정이 동결된 채 시작하는(발행사 허가형) 토큰의 계정은 건드리지 않는다.

use serde::Serialize;
use serde_json::{json, Value};
use zeroize::Zeroizing;

use crate::chain::{active_chain, with_pinned_chain};
use crate::i18n::{tf, ts};
use crate::keys::SolKeypair;
use crate::lock::read_lock;
use crate::send::{client, fetch_rent_strict, signature_status, surely_rejected, SigStatus, FEE_LAMPORTS};
use crate::settings::{effective_rpc, redact_urls};
use crate::solana::{self, parse_pubkey, rpc_call, RpcError, TOKEN_2022_PROGRAM_ID, TOKEN_PROGRAM_ID};
use crate::wallet::{active_account_index, unlock_signer_keep, with_pinned_account};

mod build;
mod scan;
pub(crate) use build::*;
pub(crate) use scan::EmptyAccount;
use scan::*;

/// 한 번에 한 건 — 같은 계정을 닫는 서명 두 개가 동시에 나가지 않게.
static CLOSE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 화면에 내려주는 목록 — 닫을 수 있는 빈 계정과 수수료.
#[derive(Serialize)]
pub(crate) struct EmptyAccounts {
    accounts: Vec<EmptyAccount>,
    fee_lamports: u64,
    /// 한 번에 닫을 수 있는 계정 수.
    max_per_tx: usize,
}

/// 닫기 결과(화면용).
#[derive(Serialize)]
pub(crate) struct CloseResult {
    signature: String,
    /// "confirmed"(닫힘) · "failed"(안 닫힘) · "sending"(보냈지만 아직 확인 못 함)
    status: String,
    closed: usize,
    /// 돌아오는 예치금 합계(lamports, 수수료 빼기 전).
    lamports: u64,
}

fn lock_msg() -> String {
    ts!(
        "긴급 잠금이 켜져 있어 계정을 닫지 않았습니다. 해제 후 다시 시도하십시오.",
        "Emergency lock is on, so no accounts were closed. Turn it off and try again."
    )
    .into()
}

fn not_closed(e: String) -> String {
    let e = redact_urls(&e);
    tf!(
        "네트워크 확인에 실패해 계정을 닫지 않았습니다 ({e})",
        "Couldn't check the network, so no accounts were closed ({e})"
    )
}

fn changed_msg() -> String {
    ts!(
        "목록을 본 뒤 계정 상태가 바뀌었습니다(토큰이 들어왔거나 이미 닫혔습니다). 닫지 않았습니다 — 목록을 다시 확인하십시오.",
        "An account changed after you opened this list (tokens arrived or it was already closed). Nothing was closed — check the list again."
    )
    .into()
}

/// 활성 체인에서 이 지갑의 닫을 수 있는 빈 토큰 계정을 찾는다. 돈을 움직이지 않는다.
#[tauri::command]
pub(crate) async fn list_empty_token_accounts(addr: String) -> Result<EmptyAccounts, String> {
    let chain = active_chain();
    with_pinned_chain(chain.chain_id, async move {
        let owner = addr.trim().to_string();
        if parse_pubkey(&owner).is_none() {
            return Err(ts!("올바른 지갑 주소가 아닙니다", "That isn't a valid wallet address").into());
        }
        let c = client()?;
        let accounts = scan(&c, &effective_rpc(), chain.genesis_hash, &owner, chain.usdc_mint)
            .await
            .map_err(|e| {
                let e = redact_urls(&e);
                tf!(
                    "빈 토큰 계정을 확인하지 못했습니다 ({e})",
                    "Couldn't check for empty token accounts ({e})"
                )
            })?;
        Ok(EmptyAccounts {
            accounts,
            fee_lamports: FEE_LAMPORTS,
            max_per_tx: MAX_CLOSE,
        })
    })
    .await
}

/// 고른 빈 토큰 계정을 닫고 예치금을 이 지갑으로 돌려받는다 — 비밀번호 승인. AI 쪽(MCP)에는 이 명령이 없다.
#[tauri::command]
pub(crate) async fn close_empty_token_accounts(
    password: String,
    accounts: Vec<String>,
    expected_chain_id: u64,
    expected_from: String,
) -> Result<CloseResult, String> {
    let password = Zeroizing::new(password);
    // 잠금 대기 전의 긴급 잠금 세대를 붙잡아 대기 중 잠금→해제가 끼어도 서명을 내보내지 않게 한다.
    let lock_gen = crate::lock::lock_generation();
    if read_lock() {
        return Err(lock_msg());
    }
    let _fin = crate::updater::try_enter_finance()?;
    let _one = CLOSE_LOCK.lock().await;
    if active_chain().chain_id != expected_chain_id {
        return Err(ts!(
            "목록을 연 뒤 네트워크 설정이 바뀌었습니다. 닫지 않았습니다 — 목록을 다시 여십시오.",
            "The network setting changed after you opened this list. Nothing was closed — reopen it."
        )
        .into());
    }
    with_pinned_chain(
        expected_chain_id,
        with_pinned_account(active_account_index(), async move {
            close_inner(&password, &accounts, &expected_from, lock_gen).await
        }),
    )
    .await
}

fn parse_accounts(accounts: &[String]) -> Result<Vec<String>, String> {
    let bad = || -> String {
        ts!(
            "닫을 계정 목록이 올바르지 않습니다. 목록을 다시 여십시오.",
            "The list of accounts to close isn't valid. Reopen the list."
        )
        .into()
    };
    if accounts.is_empty() {
        return Err(bad());
    }
    if accounts.len() > MAX_CLOSE {
        return Err(tf!(
            "한 번에 {MAX_CLOSE}개까지 닫을 수 있습니다",
            "You can close up to {MAX_CLOSE} accounts at a time"
        ));
    }
    let mut out: Vec<String> = Vec::with_capacity(accounts.len());
    for a in accounts {
        let a = a.trim();
        if parse_pubkey(a).is_none() || out.iter().any(|seen| seen == a) {
            return Err(bad());
        }
        out.push(a.to_string());
    }
    Ok(out)
}

/// 수수료를 낼 수 있나 — 수수료를 내고 남는 SOL 은 0 이거나 rent 면제 최소 이상이어야 런타임이 받는다
/// (돌아오는 예치금은 수수료를 뗀 **뒤에** 들어온다).
pub(crate) fn check_fee(balance: u64, rent_exempt_min: u64) -> Result<(), String> {
    let rest = balance.checked_sub(FEE_LAMPORTS);
    match rest {
        Some(0) => Ok(()),
        Some(r) if r >= rent_exempt_min => Ok(()),
        _ => Err(ts!(
            "수수료로 낼 SOL 이 모자랍니다. 받기로 SOL 을 조금 채운 뒤 다시 시도하십시오.",
            "Not enough SOL for the network fee. Top up a little SOL with Receive and try again."
        )
        .into()),
    }
}

async fn close_inner(
    password: &str,
    accounts: &[String],
    expected_from: &str,
    lock_gen: u64,
) -> Result<CloseResult, String> {
    if !crate::store::app_lock_held() {
        return Err(ts!(
            "다른 Budu 가 같은 지갑을 쓰고 있지 않은지 확인하지 못해 계정 닫기를 막았습니다. ~/.budu/app.lock 권한을 확인하고 앱을 다시 시작해 주십시오.",
            "Closing accounts is blocked because Budu couldn't confirm it's the only copy using this wallet. Check ~/.budu/app.lock permissions, then restart the app."
        )
        .into());
    }
    let accounts = parse_accounts(accounts)?;
    let chain = active_chain();
    // 12단어는 바로 버린다(Zeroizing) — 키를 들고 있지 않는다.
    let (signer, _phrase) = unlock_signer_keep(password)?;
    let owner = signer.address();
    // 사람이 목록에서 본 계정과 지금 서명할 계정이 같아야 한다.
    if owner != expected_from.trim() {
        return Err(ts!(
            "목록을 연 뒤 계정이 바뀌었습니다. 닫지 않았습니다 — 목록을 다시 여십시오.",
            "The account changed after you opened this list. Nothing was closed — reopen it."
        )
        .into());
    }
    let rpc = effective_rpc();
    let c = client()?;
    let (fresh, balance, rent) = tokio::join!(
        recheck(&c, &rpc, &accounts, &owner, chain.usdc_mint),
        rpc_call(&c, &rpc, "getBalance", json!([owner, {"commitment": "confirmed"}])),
        fetch_rent_strict(&c, &rpc),
    );
    let Some(fresh) = fresh.map_err(not_closed)? else {
        return Err(changed_msg());
    };
    let balance = balance
        .map_err(|e| not_closed(e.to_string()))?
        .pointer("/value")
        .and_then(Value::as_u64)
        .ok_or_else(|| not_closed("getBalance".into()))?;
    check_fee(balance, rent.map_err(not_closed)?.sys)?;
    let lamports = fresh.iter().fold(0u64, |sum, a| sum.saturating_add(a.lamports));
    let targets: Vec<Target> = fresh
        .iter()
        .map(|a| -> Option<Target> {
            Some(Target {
                account: parse_pubkey(&a.account)?,
                program: parse_pubkey(&a.program)?,
            })
        })
        .collect::<Option<_>>()
        .ok_or_else(changed_msg)?;

    // 블록해시는 클러스터 확인(genesis)과 같이 서명 직전에 받는다.
    let latest = solana::fetch_latest_blockhash(&c, &rpc, chain.genesis_hash)
        .await
        .map_err(not_closed)?;
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        return Err(lock_msg());
    }
    let (tx, sig) = sign_close(&signer, &targets, &latest.blockhash).map_err(|e| {
        tf!(
            "계정 닫기 트랜잭션 자체 검증에 실패해 서명하지 않았습니다 ({e})",
            "The close transaction failed its self-check, so nothing was signed ({e})"
        )
    })?;
    let signature = bs58::encode(sig).into_string();
    // 긴급 잠금과 한 줄로 세운다 — 잠겼으면 내보내지 않는다.
    {
        let _gate = crate::lock::lock_gate();
        if read_lock() || crate::lock::lock_generation() != lock_gen {
            return Err(lock_msg());
        }
    }

    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    let sent = rpc_call(
        &c,
        &rpc,
        "sendTransaction",
        json!([B64.encode(&tx), {"encoding": "base64", "preflightCommitment": "confirmed"}]),
    )
    .await;
    if let Err(RpcError::Rpc { code, message }) = &sent {
        if surely_rejected(*code, message) {
            let why = redact_urls(message);
            return Err(tf!(
                "네트워크가 요청을 받지 않았습니다. 아무 계정도 닫히지 않았습니다 ({why})",
                "The network refused the request. No accounts were closed ({why})"
            ));
        }
    }
    // 25초까지 기다려 본다. 못 보면 «확인 중» 으로 돌려주고 화면이 탐색기 확인을 안내한다.
    let poll = async {
        for _ in 0..14 {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            if let Ok((s @ (SigStatus::ConfirmedOk | SigStatus::FinalizedOk | SigStatus::FinalizedFailed), _)) =
                signature_status(&c, &rpc, &signature).await
            {
                return Some(s);
            }
        }
        None
    };
    let status = match tokio::time::timeout(std::time::Duration::from_secs(25), poll).await {
        Ok(Some(SigStatus::ConfirmedOk | SigStatus::FinalizedOk)) => "confirmed",
        Ok(Some(SigStatus::FinalizedFailed)) => "failed",
        _ => "sending",
    };
    Ok(CloseResult {
        signature,
        status: status.into(),
        closed: targets.len(),
        lamports,
    })
}

#[cfg(test)]
mod tests;
