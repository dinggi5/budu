// 승인 전 점검(앱 생존·single-flight·판매자 빈도 한도·판매자 ATA)과 제출 전 블록해시 만료 확인.

use super::http::http_client_no_redirect;
use crate::payment;
use crate::{tf, ts};

/// 승인 창을 띄울 수 없을 때의 안내. **하트비트가 없는 이유는 하나가 아니다.**
///
/// GUI 는 지갑이 아직 없으면(첫 실행) 하트비트를 **일부러 안 찍는다**
/// (`src-tauri/src/ipc/watchdog.rs`: `!needs_setup()` 일 때만 찍는다 — 승인할 사람이 없는데
/// 살아 있다고 하면 MCP 가 요청을 두고 5분을 조용히 기다린다). 그래서 `app_alive()==false` 는
/// 「앱이 꺼짐」이거나 「앱은 켜져 있는데 지갑이 없음」이다. 둘을 한 문구로 뭉치면 사용자가
/// **이미 켜져 있는 앱을 다시 켜려 한다**. 지갑 파일 상태로 갈라서 안내한다.
fn app_unavailable() -> String {
    // 앱은 떠 있는데 화면만 죽은 경우 — 켜라고 하면 안 된다(이미 켜져 있다). 다시 시작해야 한다.
    if payment::ui_stalled() {
        return ts!(
            "지갑 앱 화면이 응답하지 않아요. 앱을 완전히 종료했다 다시 켠 뒤 시도하세요.",
            "The wallet app's window isn't responding. Quit the app completely, open it again, then try."
        )
        .to_string();
    }
    match crate::wallet::wallet_status().map(|s| s.state) {
        Ok(s) if s == "none" => ts!(
            "지갑을 아직 만들지 않았어요. 지갑 앱에서 지갑을 만든 뒤 다시 시도하세요.",
            "The wallet hasn't been created yet. Create one in the wallet app, then try again."
        )
        .to_string(),
        // 지갑은 있는데 하트비트가 없다 = 앱이 꺼져 있다. 상태를 못 읽는 경우도 여기로 —
        // 「앱을 켜라」가 둘 다에 맞는 안내다(지갑 파일은 앱이 만든다).
        _ => ts!(
            "지갑 앱이 실행 중이 아니에요. 앱을 켠 뒤 다시 시도하세요.",
            "The wallet app isn't running. Open it and try again."
        )
        .to_string(),
    }
}

pub(super) fn taint_record_err() -> String {
    ts!(
        "출처 추적 기록을 저장하지 못해 외부 응답을 전달하지 않았어요. 잠시 뒤 다시 시도하세요. 아무것도 결제하지 않았습니다.",
        "Couldn't persist the response origin record, so the external response wasn't delivered. Try again shortly. Nothing was paid."
    )
    .into()
}

pub(super) fn taint_or_err(ok: bool) -> Result<(), String> {
    if ok { Ok(()) } else { Err(taint_record_err()) }
}

/// 켜져 있는 지갑 앱이 x402 결제 방식과 출처 검증 서명(`taint-v1`), 그리고(첨부가 있으면) `biz-memo-v1` 을 지원하는지 확인한다.
pub(super) fn ensure_app_capabilities(has_biz_meta: bool) -> Result<(), String> {
    if !payment::app_supports(crate::policy::KIND_X402) {
        return Err(ts!(
            "켜져 있는 지갑 앱이 이 결제 방식을 몰라요. 앱을 다시 빌드·실행한 뒤 시도하세요. 아무것도 결제하지 않았습니다.",
            "The running wallet app doesn't support this payment method. Rebuild and reopen the app, then try. Nothing was paid."
        )
        .into());
    }
    if !payment::app_supports(crate::policy::CAP_TAINT_V1) {
        return Err(ts!(
            "켜져 있는 지갑 앱이 구버전이라 출처 검증 결제를 처리할 수 없어요. 지갑 앱을 최신 버전으로 다시 실행한 뒤 시도하세요. 아무것도 결제하지 않았습니다.",
            "The running wallet app is an older version that doesn't support origin-verified payments. Reopen the latest wallet app, then try again. Nothing was paid."
        )
        .into());
    }
    if has_biz_meta && !payment::app_supports(crate::policy::CAP_BIZ_MEMO_V1) {
        return Err(ts!(
            "켜져 있는 지갑 앱이 구버전이라 비즈니스 데이터 암호화 첨부를 지원하지 않아요. 지갑 앱을 최신 버전으로 다시 실행한 뒤 시도하세요. 아무것도 결제하지 않았습니다.",
            "The running wallet app doesn't support encrypted business metadata attachments yet. Reopen the latest wallet app, then try again. Nothing was paid."
        )
        .into());
    }
    Ok(())
}

/// 승인 창을 띄우기 전의 사전 점검 — 앱 생존 · single-flight · 판매자 빈도 한도 · 판매자 USDC ATA 존재 여부.
pub(super) async fn preflight_before_approval(
    picked: &crate::chain::ChainConfig,
    pay_to: &str,
    has_biz_meta: bool,
) -> Result<(), String> {
    // 3) 승인할 앱이 켜져 있는지 + 능력 확인 + single-flight. **조회보다 먼저** 본다 — 어차피 못 띄울
    // 요청이면 레지스트리를 4번 읽어 봐야 결과를 버릴 뿐이고, 느린 RPC 만큼 즉시 줘야 할
    // 안내가 늦어진다. 꺼져 있으면 먼저 깨운다.
    if !payment::ensure_app_alive().await {
        return Err(app_unavailable());
    }
    ensure_app_capabilities(has_biz_meta)?;
    if payment::has_pending() {
        return Err(ts!(
            "이미 승인 대기 중인 결제가 있어요. 먼저 처리한 뒤 다시 요청하세요.",
            "A payment is already waiting for approval. Let the user handle it, then ask again."
        )
        .into());
    }

    // 3-0) 같은 판매자에게 1분 동안 너무 많이 내려 하면 창을 띄우기 전에 멈춘다(saving.rs — 되풀이 구매 고리 끊기).
    if crate::saving::seller_rate_exceeded(pay_to) {
        return Err(tf!(
            "이 판매자에게 1분 안에 {}건을 이미 결제했어요. 같은 데이터를 되풀이 사고 있지 않은지 확인하고 잠시 뒤 다시 시도하세요. 아무것도 결제하지 않았습니다.",
            "Already {} payments to this seller within a minute. Check you aren't buying the same data in a loop, then try again shortly. Nothing was paid.",
            crate::saving::SELLER_PER_MIN
        ));
    }

    // 3-1) 판매자 토큰 계정(ATA)이 있는지 — 승인 창 **전에**. 없으면 사람이 비번을 넣어 봐야 정산이 실패한다.
    // 못 확인하면(RPC 오류) 결제하지 않는다(닫힌 쪽). «있음» 은 잠시 기억한다(saving.rs) — «없음»·오류는 매번 다시 본다.
    if !crate::saving::ata_known(picked.chain_id, pay_to, picked.usdc_mint) {
        let client = http_client_no_redirect()?;
        let rpc = crate::wallet::effective_rpc_for(picked);
        match crate::solana::token_account_exists(
            &client,
            &rpc,
            picked.genesis_hash,
            pay_to,
            picked.usdc_mint,
            picked.usdc_decimals,
        )
        .await
        {
            Ok(true) => crate::saving::remember_ata(picked.chain_id, pay_to, picked.usdc_mint),
            Ok(false) => {
                return Err(ts!(
                    "판매자의 USDC 계정이 아직 체인에 없어 결제할 수 없어요. 아무것도 결제하지 않았습니다 — 판매자에게 알려 주세요.",
                    "The seller's USDC account doesn't exist on-chain yet, so this can't be paid. Nothing was paid — let the seller know."
                )
                .into());
            }
            Err(e) => {
                return Err(tf!(
                    "판매자 계정을 확인하지 못해 결제하지 않았어요({}). 아무것도 결제하지 않았습니다 — 잠시 뒤 다시 시도하세요.",
                    "Couldn't check the seller's account, so nothing was paid ({}). Try again shortly.",
                    crate::wallet::redact_urls(&e)
                ));
            }
        }
    }
    Ok(())
}

/// 모든 대기·재확인이 끝난 직후 제출 전에 서명 체인의 블록해시가 이미 만료됐는지 확인한다(리다이렉트 금지).
pub(super) async fn blockhash_expired(
    chain: &crate::chain::ChainConfig,
    last_valid_block_height: u64,
) -> bool {
    if last_valid_block_height == 0 {
        return false;
    }
    let Ok(c) = http_client_no_redirect() else {
        return false;
    };
    let rpc = crate::wallet::effective_rpc_for(chain);
    let Ok(g) = crate::solana::rpc_call(&c, &rpc, "getGenesisHash", serde_json::json!([])).await else {
        return false;
    };
    if g.as_str() != Some(chain.genesis_hash) {
        return false;
    }
    let Ok(h) = crate::solana::rpc_call(
        &c,
        &rpc,
        "getBlockHeight",
        serde_json::json!([{"commitment": "confirmed"}]),
    )
    .await
    else {
        return false;
    };
    h.as_u64().is_some_and(|cur| cur > last_valid_block_height)
}
