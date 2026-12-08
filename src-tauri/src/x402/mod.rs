// x402 솔라나 결제 — 정책 껍데기(긴급 잠금 · 단일/일일 한도 예약 · 실패 시 환불 · 내역) + 서명 코어 호출.
//
// 순서: 이 함수에 들어왔다는 건 사람이 이미 승인했거나
// (비번) 자율 승인 세션이 통과시켰다는 뜻이다. 그 **뒤에** 블록해시를 받는다 — 402 를 받자마자 조립하면 사람이 1분
// 고민한 결제는 블록해시(60~90초)가 죽어 정산이 실패한다.
//
//   조건 대조(MCP 를 믿지 않는다) → 잠금 → 한도 예약 → 잠금 재확인 → 블록해시 → 조립·자체 검증·서명(svm_x402) → 먼저 적기 → 반환
//
// 보안: 부분 서명된 트랜잭션도 «내 USDC 를 빼갈 권한» 이다(페이실리테이터가 자기 서명만 더해 낸다) → 서명 시점에
// 누적 사용액에 기록한다(보수적: 서명 = 인출 권한 부여). 정산 확정·만료 환불은 `confirm/mod.rs`.

use crate::i18n::ts;
use zeroize::Zeroizing;

use crate::balance::parse_to_addr;
use crate::chain::{active_chain, with_pinned_chain};
use crate::history::log_attempt;
use crate::keys::SolKeypair;
use crate::limits::{
    bind_reservation, parse_limit_usdc, parse_usdc_nonneg, release_reservation, reserve_spend,
};
use crate::lock::read_lock;
use crate::policy::{SvmSigned, SvmTerms};
use crate::settings::{effective_rpc, redact_urls};
use crate::solana::{self, encode_pubkey, parse_pubkey};
use crate::svm_x402::{self, PayTerms, MAX_MEMO_BYTES};
use crate::trusted::record_trusted;
use crate::wallet::{active_account_index, unlock_signer_keep, with_pinned_account};

mod terms;
#[cfg(test)]
pub(crate) use terms::{caip2_of, commit_mandate};
pub(crate) use terms::{commit_wallet_memo, resolve_terms, seal_seller_biz_cipher};
use terms::{commit_signed_row, lock_blocked, revalidate_mandate_before_sign, session_locked, CommitOutcome};

/// x402 결제를 서명한다 — 비번 승인 경로. 서명 성공 + 자동 학습 켬 = 신뢰 주소 학습.
/// **`#[tauri::command]` 가 아니다** — 시작점은 승인(`approve_payment`) 하나뿐이다.
/// `keep_key` = 사람이 작업 예산을 열었다 → 서명에 쓴 12단어를 돌려준다(호출자가 `job/mod.rs` 에 메모리로만 든다).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn sign_x402_payment(
    password: String,
    to: String,
    amount_usdc: String,
    terms: SvmTerms,
    resource: String,
    job: String,
    biz_meta: String,
    keep_key: bool,
    allow_auto_learn: bool,
    who: crate::agents::Who,
) -> Result<(SvmSigned, Option<Zeroizing<String>>), String> {
    let password = Zeroizing::new(password);
    // 진입 시 체인·계정을 한 번 고정 — 비번 복호화 사이에 설정이 바뀌어도 조건 대조·내역이 진입 때 것.
    with_pinned_chain(
        active_chain().chain_id,
        with_pinned_account(active_account_index(), async move {
            let (signer, phrase) = match unlock_signer_keep(&password) {
                Ok(s) => s,
                Err(e) => {
                    log_attempt("USDC", to.trim(), amount_usdc.trim(), "failed", &e);
                    return Err(e);
                }
            };
            let to_addr = to.clone();
            let signed = do_sign_x402(&signer, to, amount_usdc, terms, resource, job, biz_meta, &who, None).await?;
            // 자동 학습은 사용자가 켰고 출처 검증을 통과한 일반 결제일 때만 — 외부 응답 연쇄 결제 주소는
            // 한 번 승인해도 화이트리스트에 자동으로 굳히지 않는다.
            if allow_auto_learn && crate::settings::read_settings().auto_learn_trusted {
                record_trusted(&to_addr, phrase.clone());
            }
            Ok((signed, keep_key.then_some(phrase)))
        }),
    )
    .await
}

/// x402 서명 코어 — 서명자가 이미 있는 상태에서 실행한다(비번 래퍼와 자율 승인 경로가 공유).
/// `session_gen` 이 Some 이면(자율 결제·작업 예산) 서명 직전과 커밋 시점에 세션 잠금 세대를 다시 확인한다.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn do_sign_x402(
    signer: &SolKeypair,
    to: String,
    amount_usdc: String,
    terms: SvmTerms,
    resource: String,
    job: String,
    biz_meta: String,
    who: &crate::agents::Who,
    session_gen: Option<u64>,
) -> Result<SvmSigned, String> {
    with_pinned_chain(
        active_chain().chain_id,
        with_pinned_account(
            active_account_index(),
            Box::pin(do_sign_x402_inner(signer, to, amount_usdc, terms, resource, job, biz_meta, who, session_gen)),
        ),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn do_sign_x402_inner(
    signer: &SolKeypair,
    to: String,
    amount_usdc: String,
    terms: SvmTerms,
    resource: String,
    job: String,
    biz_meta: String,
    who: &crate::agents::Who,
    session_gen: Option<u64>,
) -> Result<SvmSigned, String> {
    let chain = active_chain();
    let dec = chain.usdc_decimals;
    let amt = amount_usdc.trim();
    let value: u128 = parse_usdc_nonneg(amt, dec)?;
    if value == 0 {
        return Err(ts!("0보다 큰 금액이어야 합니다", "The amount must be greater than 0").into());
    }
    let to_owned = parse_to_addr(&to)?;
    let to = to_owned.as_str();
    let mut pay = match resolve_terms(&terms, to, amt, signer.public_key()) {
        Ok(p) => p,
        Err(e) => {
            log_attempt("USDC", to, amt, "failed", &e);
            return Err(e);
        }
    };

    let biz_cfg = crate::biz_privacy::active_biz_privacy_for_payment(&biz_meta)?;
    let mut biz_cipher = commit_wallet_memo(&mut pay, &terms, who.mandate.as_ref().map(|c| &c.note), &biz_meta, &biz_cfg)?;

    // 긴급 잠금: 켜져 있으면 결제를 가장 먼저 차단하고, 이 시점의 잠금 세대를 붙잡는다(도중 잠금→해제 시 진행 중 서명 무효화).
    let lock_gen = crate::lock::lock_generation();
    if read_lock() {
        return Err(lock_blocked(to, amt));
    }

    // 🔴 위임장 울타리 — 위임장이 있는 에이전트의 결제가 그 밖이면 서명하지 않는다. 창 전 검사(`refuse_over_limit`)가
    // 이미 막지만, 창이 뜬 뒤 다른 결제로 예산이 줄 수 있어 서명 직전에 한 번 더(돈의 경계는 여기다).
    // 결제는 한 번에 한 건(`begin_approval`)이라 내역에서 센 사용액과 이 결제 사이에 다른 결제가 끼지 않는다.
    if let Err(deny) = who.check_reason(to, pay.amount) {
        let why = deny.message();
        crate::history::log_attempt_for_agent(
            "USDC",
            to,
            amt,
            "blocked",
            &deny.code(),
            &resource,
            &job,
            &who.agent,
            who.mandate_id(),
        );
        crate::agents::notify_blocked(&who.agent, &why, amt);
        return Err(crate::agents::outside_message(&why));
    }

    // 한도 검사 + 예약. 락은 빠른 파일 I/O 구간만 잡는다. 한도 초과면 여기서 거부.
    let settings = crate::settings::read_settings_for_active_chain();
    // 자율 결제 도중이면 검사 때 읽은 서명 값과 엄격한 쪽 — 그 사이 파일로 한도를 풀어도 안 먹힌다(`seal_store`).
    let (single_s, daily_s) = crate::seal_store::autopay_caps(&settings.single_usdc, &settings.daily_usdc);
    let single: u128 = parse_limit_usdc(&single_s, dec)?;
    let daily: u128 = parse_limit_usdc(&daily_s, dec)?;
    let (reserved_day, res_id) = match reserve_spend("USDC", value, single, daily, dec).await {
        Ok(r) => r,
        Err(e) => {
            log_attempt("USDC", to, amt, "blocked", e.history_detail());
            return Err(e.message);
        }
    };
    // 예약까지 오는 사이(한도 잠금 대기) 긴급 잠금이 켜졌으면 서명하지 않는다.
    if read_lock() {
        release_reservation(reserved_day, &res_id).await;
        return Err(lock_blocked(to, amt));
    }

    // 블록해시 — 승인 **뒤**. 판매자 힌트(`extra.recentBlockhash`)는 쓰지 않고 우리가 직접 받는다:
    // 승인 대기가 힌트의 수명을 넘기기 쉽고, 정산 확정에 쓸 lastValidBlockHeight 를 우리 손으로 가져야 한다.
    let rpc = effective_rpc();
    let http = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .referer(false)
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            release_reservation(reserved_day, &res_id).await;
            let msg = format!(
                "{} ({})",
                ts!(
                    "블록해시를 받지 못해 서명하지 않았습니다. 아무것도 결제하지 않았습니다 — 네트워크를 확인하고 다시 시도하십시오",
                    "Couldn't get a recent blockhash, so nothing was signed or paid — check the network and try again"
                ),
                redact_urls(&e.to_string())
            );
            log_attempt("USDC", to, amt, "failed", &msg);
            return Err(msg);
        }
    };
    let latest = solana::fetch_latest_blockhash(&http, &rpc, chain.genesis_hash).await;
    let latest = match latest {
        Ok(l) if l.slot > 0 && l.last_valid_block_height > 0 => l,
        Ok(_) => {
            release_reservation(reserved_day, &res_id).await;
            let msg = ts!(
                "블록해시 응답에 슬롯 또는 만료 높이가 없어 서명하지 않았습니다. 아무것도 결제하지 않았습니다 — 다른 RPC 서버로 다시 시도하십시오.",
                "The blockhash response was missing slot or expiry height, so nothing was signed or paid — try another RPC server."
            )
            .to_string();
            log_attempt("USDC", to, amt, "failed", &msg);
            return Err(msg);
        }
        Err(e) => {
            release_reservation(reserved_day, &res_id).await;
            let msg = format!(
                "{} ({})",
                ts!(
                    "블록해시를 받지 못해 서명하지 않았습니다. 아무것도 결제하지 않았습니다 — 네트워크를 확인하고 다시 시도하십시오",
                    "Couldn't get a recent blockhash, so nothing was signed or paid — check the network and try again"
                ),
                redact_urls(&e)
            );
            log_attempt("USDC", to, amt, "failed", &msg);
            return Err(msg);
        }
    };
    pay.blockhash = latest.blockhash;
    // 블록해시를 기다리는 사이(최대 15초) 긴급 잠금이 한 번이라도 켜졌으면 서명하지 않는다.
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        release_reservation(reserved_day, &res_id).await;
        return Err(lock_blocked(to, amt));
    }
    if session_locked(session_gen) {
        release_reservation(reserved_day, &res_id).await;
        return Err(crate::session::NEEDS_PASSWORD.into());
    }

    // 조립 → 자체 검증 → RPC 시뮬레이션 검증 → (잠금·위임장 최종 재확인) → 서명.
    if signer.public_key() != pay.owner {
        release_reservation(reserved_day, &res_id).await;
        let msg = "서명 키가 결제 계정과 다름".to_string();
        log_attempt("USDC", to, amt, "failed", &msg);
        return Err(msg);
    }
    let msg_bytes = match svm_x402::build_message(&pay)
        .and_then(|m| svm_x402::verify_message(&m, &pay).map(|()| m))
    {
        Ok(m) => m,
        Err(e) => {
            release_reservation(reserved_day, &res_id).await;
            let msg = format!(
                "{} ({e})",
                ts!(
                    "결제 트랜잭션 자체 검증에 실패해 서명하지 않았습니다. 아무것도 결제하지 않았습니다",
                    "The payment transaction failed its self-check, so nothing was signed or paid"
                )
            );
            log_attempt("USDC", to, amt, "failed", &msg);
            return Err(msg);
        }
    };
    if let Err(e) = crate::simulate::verify_x402_before_sign(&http, &rpc, chain, &msg_bytes, &pay).await {
        release_reservation(reserved_day, &res_id).await;
        log_attempt("USDC", to, amt, "failed", &e);
        return Err(e);
    }
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        release_reservation(reserved_day, &res_id).await;
        return Err(lock_blocked(to, amt));
    }
    if session_locked(session_gen) {
        release_reservation(reserved_day, &res_id).await;
        return Err(crate::session::NEEDS_PASSWORD.into());
    }

    let signer_addr = encode_pubkey(&signer.public_key());
    // 블록해시·시뮬레이션 대기 중 위임장이 만료·축소·회수·신규 발급됐을 수 있다 — 서명 직전에 다시 확인하고
    // 최신 위임장 id 를 그대로 내역에 기록한다(승인 시점과 커밋 시점의 위임장·키 불일치 차단).
    let verified_mandate_id =
        match revalidate_mandate_before_sign(who, chain.chain_id, &signer_addr, to, pay.amount) {
            Ok(m_id) if m_id == who.mandate_id() => m_id,
            Ok(_) => {
                // 블록해시·시뮬레이션 대기 중 위임장 판이 바뀌면 옛 메모 해시로 서명하지 않고 중단한다.
                release_reservation(reserved_day, &res_id).await;
                let msg = ts!(
                    "결제 처리 중 AI 예산(위임장)이 변경되어 서명하지 않았습니다. 아무것도 결제하지 않았습니다 — 다시 시도하십시오.",
                    "The AI budget (mandate) changed while preparing the payment, so nothing was signed — please try again."
                )
                .to_string();
                log_attempt("USDC", to, amt, "failed", &msg);
                return Err(msg);
            }
            Err((code, why)) => {
                release_reservation(reserved_day, &res_id).await;
                crate::history::log_attempt_for_agent(
                    "USDC",
                    to,
                    amt,
                    "blocked",
                    &code,
                    &resource,
                    &job,
                    &who.agent,
                    who.mandate_id(),
                );
                crate::agents::notify_blocked(&who.agent, &why, amt);
                return Err(crate::agents::outside_message(&why));
            }
        };

    let (tx, sig) = match svm_x402::finish_signed_tx(signer, &msg_bytes) {
        Ok(v) => v,
        Err(e) => {
            release_reservation(reserved_day, &res_id).await;
            let msg = format!("{} ({e})", ts!("결제 트랜잭션 자체 검증에 실패해 서명하지 않았습니다. 아무것도 결제하지 않았습니다", "The payment transaction failed its self-check, so nothing was signed or paid"));
            log_attempt("USDC", to, amt, "failed", &msg);
            return Err(msg);
        }
    };
    let signature = bs58::encode(sig).into_string();

    // 같은 조건·같은 판매자 메모·같은 블록해시로 이미 같은 서명이 기록돼 있으면 이중 예약을 막는다.
    if crate::history::signature_exists(&signature) {
        release_reservation(reserved_day, &res_id).await;
        let msg = ts!(
            "같은 트랜잭션 서명이 이미 기록돼 있어 중복 예약을 막았습니다. 잠시 뒤 다시 시도하십시오.",
            "That exact transaction signature is already recorded, so the duplicate reservation was cancelled. Try again in a moment."
        )
        .to_string();
        log_attempt("USDC", to, amt, "failed", &msg);
        return Err(msg);
    }

    // 체인 환불 시 신뢰 금액 검증을 위해 예약과 서명을 묶는다.
    if !bind_reservation(reserved_day, &res_id, &signature).await {
        release_reservation(reserved_day, &res_id).await;
        return Err(ts!(
            "결제 예약 기록을 갱신하지 못해 서명을 보내지 않았습니다. 아무것도 결제하지 않았습니다 — 디스크 공간을 확인하고 다시 시도하십시오.",
            "Couldn't update the spending reservation, so the signature wasn't sent. Nothing was paid — check disk space and try again."
        )
        .into());
    }

    if biz_cipher.is_none() {
        biz_cipher = match seal_seller_biz_cipher(&terms, &biz_meta, &biz_cfg, &signature) {
            Ok(c) => c,
            Err(e) => {
                release_reservation(reserved_day, &res_id).await;
                return Err(e);
            }
        };
    }
    let extra = crate::history::RowExtra {
        reserved_day,
        resource: &resource,
        job: &job,
        valid_until: latest.last_valid_block_height,
        sign_slot: latest.slot,
        agent: &who.agent,
        mandate: &verified_mandate_id,
        from: &signer_addr,
        biz_cipher: biz_cipher.as_deref().unwrap_or(""),
    };
    match commit_signed_row(lock_gen, session_gen, to, amt, &signature, extra) {
        CommitOutcome::Ok => {}
        CommitOutcome::Locked => {
            release_reservation(reserved_day, &res_id).await;
            return Err(lock_blocked(to, amt));
        }
        CommitOutcome::SessionLocked => {
            release_reservation(reserved_day, &res_id).await;
            return Err(crate::session::NEEDS_PASSWORD.into());
        }
        CommitOutcome::LogFailed(row) => {
            if row.is_none() {
                release_reservation(reserved_day, &res_id).await;
            }
            return Err(ts!(
                "결제 기록을 저장하지 못해 서명을 보내지 않았습니다. 아무것도 결제하지 않았습니다 — 디스크 공간을 확인하고 다시 시도하십시오.",
                "Couldn't save the payment record, so the signature wasn't sent. Nothing was paid — check disk space and try again."
            )
            .into());
        }
    }

    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    Ok(SvmSigned {
        transaction: B64.encode(&tx),
        signature,
        blockhash: encode_pubkey(&latest.blockhash),
        last_valid_block_height: latest.last_valid_block_height,
    })
}

#[cfg(test)]
mod tests;
