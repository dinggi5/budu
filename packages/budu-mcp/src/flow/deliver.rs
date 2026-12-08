// 결제 뒤 — 요구 재확인 · 판매자 정산 링크 · 영수증 · 콘텐츠 받아 넘기기.

use super::*;

pub(super) enum ReconfirmOutcome {
    Challenge(x402::PaymentRequired, serde_json::Value, std::time::Instant),
    Free { http_status: u16, body: fetch::FetchedBody },
}

/// 유효 시간이 지난 요구를 다시 확인한다 — 인자 없는 GET 만 다시 보내 402 조건 일치를 확인하고,
/// 그사이 판매자가 결제 없이 2xx 를 주면 본문을 버리지 않고 그대로 돌려준다.
pub(super) async fn reconfirm_offer(
    request: &FetchRequest,
    final_url: &reqwest::Url,
    picked: &serde_json::Value,
) -> Result<ReconfirmOutcome, String> {
    let client = http_client_no_redirect()?;
    let resp = request
        .apply(&client, final_url.as_str())
        .send()
        .await
        .map_err(|_| ts!("판매자에게 다시 연결하지 못했어요", "the seller couldn't be reached").to_string())?;
    let received_at = std::time::Instant::now();
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        let body = fetch::read_response(resp).await;
        return Ok(ReconfirmOutcome::Free { http_status: status, body });
    }
    if status != 402 {
        return Err(tf!(
            "판매자가 결제 요구 대신 HTTP {} 로 답했어요",
            "the seller answered HTTP {} instead of a payment challenge",
            status
        ));
    }
    let header = resp
        .headers()
        .get("payment-required")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let (body, truncated) = fetch::read_limited(resp, MAX_BODY_BYTES as usize).await?;
    if truncated {
        return Err(ts!("402 응답이 너무 커요", "the 402 response was too large").into());
    }
    let pr = x402::parse_required(header.as_deref(), &String::from_utf8_lossy(&body))?;
    let offer = x402::find_same_offer(&pr, picked).ok_or_else(|| {
        ts!(
            "결제 조건(금액·받는 곳·메모 등)이 바뀌었어요",
            "the payment terms (amount, recipient, memo…) had changed"
        )
        .to_string()
    })?;
    Ok(ReconfirmOutcome::Challenge(pr, offer, received_at))
}

/// 서명 갈래에서 판매자가 정산 증빙에 적은 tx 와 탐색기 링크 — 명시적 `success:true` · 네트워크/결제자 일치 ·
/// 솔라나 서명 꼴일 때만 링크를 만든다.
pub(super) fn seller_settlement_link(
    http_ok: bool,
    settlement: &str,
    explorer: (&str, &str),
    expected_network: Option<&str>,
    expected_payer: Option<&str>,
) -> (String, String) {
    match x402::parse_settlement_response(settlement) {
        Some(r) if http_ok && x402::settlement_matches_success(&r, expected_network, expected_payer) => {
            let link = format!("{}{}{}", explorer.0, r.transaction, explorer.1);
            (r.transaction, link)
        }
        _ => (String::new(), String::new()),
    }
}

/// 판매자 설명을 기본 메모로 쓸 때의 상한(글자). 판매자가 쓴 글이라 길이를 믿지 않는다 — 길면 승인 창을 덮고,
/// 요청 전체가 에이전트 키 서명 형식 한도를 넘어 «메모를 줄이라» 는 엉뚱한 거절이 났다(AI 는 메모를 준 적이 없다).
pub(super) const SELLER_MEMO_CHARS: usize = 200;

pub(super) fn clip_seller_memo(d: &str) -> String {
    let d = d.trim();
    if d.chars().count() <= SELLER_MEMO_CHARS {
        return d.to_string();
    }
    let mut out: String = d.chars().take(SELLER_MEMO_CHARS).collect();
    out.push('…');
    out
}

/// 조달 영수증 본문 — 내용을 끝까지 받은 결제만. 서명은 에이전트 키(`agent::sign_note`).
#[allow(clippy::too_many_arguments)]
pub(super) fn receipt_body(
    chain_id: u64,
    signed: &crate::policy::SvmSigned,
    settle_tx: &str,
    pay_to: &str,
    units: &str,
    method: &str,
    url: &str,
    body: &fetch::FetchedBody,
    job: &str,
    mandate_id: &str,
    agent: &str,
) -> String {
    let raw_meta = body.meta_receipt_raw.as_deref().unwrap_or(&body.text);
    let source_evidence = (!settle_tx.is_empty() && body.content_type == "application/json")
        .then(|| crate::agent_shared::extract_source_evidence(raw_meta, settle_tx, chain_id))
        .flatten();
    let r = crate::agent_shared::ReceiptBody {
        v: 1,
        kind: crate::agent_shared::RECEIPT_KIND.into(),
        chain_id,
        payment_sig: signed.signature.clone(),
        settle_tx: settle_tx.into(),
        pay_to: pay_to.into(),
        amount: units.into(),
        method: method.into(),
        url: url.into(),
        received_at: payment::now_secs(),
        sha256: body.sha256.clone(),
        bytes: body.bytes as u64,
        content_type: body.content_type.clone(),
        job: job.into(),
        mandate: mandate_id.into(),
        agent: agent.into(),
        source_evidence,
    };
    serde_json::to_string(&r).unwrap_or_default()
}

/// 결제 제출물을 보내고 응답을 결과로 만든다. 「돈이 나갔을 수 있는데 서버가 거절·무응답」을 가르는 판정이 여기 있다.
pub(super) async fn deliver(d: Delivery<'_>) -> Result<X402Outcome, String> {
    let Delivery {
        sub,
        url,
        request,
        signed,
        explorer,
        chain_id,
        network_caip2,
        payer,
        account_index,
        amount,
        pay_to,
        resource,
        mandate_id,
        agent_pubkey,
        job,
        units,
        cache_key,
    } = d;
    // 결제 헤더(서명된 인가)는 리다이렉트를 따라가지 않는 클라이언트로 최종 URL 에만 보낸다.
    let pay_client = http_client_no_redirect_for(PAID_SIGNED_TIMEOUT)?;
    // 첫 요청과 **같은 조립 함수**로 만들고 결제 헤더만 얹는다.
    let mut builder = request
        .apply(&pay_client, url)
        .header(sub.header_name, &sub.value);
    if let Some(alt) = sub.alt_header {
        builder = builder.header(alt, &sub.value); // 같은 값 — 헤더 이름만 다르게 읽는 서버 대비
    }
    // 위임장 원문은 판매자 HTTP 헤더로 보내지 않는다 — 총 예산·하루 한도·다른 허용 판매자 목록 노출을 막는다.
    // 사후 감사는 온체인 SPL Memo(budu:<해시>:<난수>)와 로컬 조달 영수증·검증 링크로 연결한다.
    let paid_resp = match builder.send().await {
        Ok(r) => r,
        Err(e) => {
            let msg = tf!("결제 재요청 실패: {e}", "The paid re-request failed: {e}");
            if !e.is_connect() {
                let _ = payment::record_settlement(
                    chain_id,
                    &signed.signature,
                    "",
                    false,
                    true,
                    false,
                    None,
                    account_index,
                );
                return Ok(X402Outcome::PaidNoContent {
                    notice: x402::signed_unknown_notice(&msg),
                    tx: String::new(),
                    explorer: String::new(),
                    reason: "unknown".into(),
                });
            }
            return Err(msg);
        }
    };
    let paid_status = paid_resp.status().as_u16();
    let mut response_names = vec![sub.response_header];
    if sub.alt_header.is_some() {
        response_names.push("X-PAYMENT-RESPONSE");
    }
    let settlement = response_names
        .iter()
        .filter_map(|name| paid_resp.headers().get(*name))
        .find_map(|v| v.to_str().ok())
        .map(String::from)
        .unwrap_or_default();
    let cache_ttl = crate::saving::ttl_from_headers(paid_resp.headers());
    let body = fetch::read_response(paid_resp).await;

    let http_ok = (200..300).contains(&paid_status);
    let parsed_settlement = x402::parse_settlement_response(&settlement);
    let expected_net = (!network_caip2.is_empty()).then_some(network_caip2);
    let expected_payer = (!payer.is_empty()).then_some(payer.as_str());
    let safe_url = display_safe_url(url);

    let mut recorded = false;
    let mut record_failed = false;
    if http_ok {
        if let Some(sr) = &parsed_settlement {
            if sr.success == Some(false) {
                // 명시적 실패는 tx 가 비어 있어도 GUI 내역에 전달해 `signed` 상태로 남지 않게 한다.
                let res = record_settlement_retry(
                    chain_id,
                    &signed.signature,
                    &sr.transaction,
                    false,
                    body.incomplete || body.save_failed,
                    false,
                    None,
                    account_index,
                );
                if res.is_ok() {
                    recorded = true;
                } else {
                    record_failed = true;
                }
            } else if x402::settlement_matches_success(sr, expected_net, expected_payer) {
                let full = !body.incomplete && !body.save_failed;
                let receipt = if full {
                    agent_pubkey.as_deref().and_then(|pk| {
                        crate::agent::agent_id().and_then(|agent| {
                            crate::agent::sign_note_for_pubkey(
                                &receipt_body(
                                    chain_id,
                                    &signed,
                                    &sr.transaction,
                                    &pay_to,
                                    &units,
                                    request.method.as_str(),
                                    &safe_url,
                                    &body,
                                    &job,
                                    &mandate_id,
                                    &agent,
                                ),
                                pk,
                            )
                        })
                    })
                } else {
                    None
                };
                let res = record_settlement_retry(
                    chain_id,
                    &signed.signature,
                    &sr.transaction,
                    true,
                    body.incomplete || body.save_failed,
                    !body.incomplete && !body.save_failed && !body.save_pending,
                    receipt,
                    account_index,
                );
                if res.is_ok() {
                    recorded = true;
                } else {
                    record_failed = true;
                }
            }
        }
    }
    if !recorded
        && (!http_ok || body.incomplete || body.save_failed)
        && record_settlement_retry(
            chain_id,
            &signed.signature,
            "",
            false,
            true,
            false,
            None,
            account_index,
        )
        .is_err()
    {
        record_failed = true;
    }
    let (settlement_tx, settlement_explorer) =
        seller_settlement_link(http_ok, &settlement, explorer, expected_net, expected_payer);

    let ok = http_ok && !x402::settlement_says_failed(&settlement);
    // 캐시는 승인된 계정과 같은 계정·정산 증빙이 확인된 성공 응답만 보관한다.
    if let (Some(key), Some(ttl)) = (&cache_key, cache_ttl) {
        let same_account = payer.is_empty() || key.account == payer;
        if key.url == url && same_account && !settlement_tx.is_empty() && crate::saving::storable(ok, &body) {
            crate::saving::store(chain_id, key, ttl, &body, &amount, &pay_to);
        }
    }

    let mut notice = if body.save_failed {
        ts!(
            "결제한 응답을 파일로 저장하지 못했어요(저장 폴더 권한이나 디스크 공간). 다시 요청하면 또 결제돼요 — 사용자에게 알리고, 저장 문제를 고친 뒤에 다시 할지 물어보세요.",
            "The paid response couldn't be saved to a file (folder permission or disk space). Asking again pays again — tell the user and ask before retrying once saving is fixed."
        )
        .to_string()
    } else if body.incomplete {
        ts!(
            "결제 뒤 응답을 끝까지 받지 못했어요(끊겼거나 크기 상한을 넘음). 다시 요청하면 또 결제될 수 있어요 — 남긴 부분이 있으면 body·saved_file 에 있어요. 사용자에게 알리세요.",
            "The response after payment didn't arrive in full (cut off, or over the size limit). Asking again may pay again — whatever was kept is in body / saved_file. Tell the user."
        )
        .to_string()
    } else {
        String::new()
    };
    if record_failed {
        let warn = ts!(
            "정산·영수증 기록을 로컬 장부에 남기지 못했습니다(디스크 공간이나 권한을 확인하십시오).",
            "Couldn't save the settlement/receipt handoff locally (check disk space or permissions)."
        );
        if notice.is_empty() {
            notice = warn.to_string();
        } else {
            notice.push(' ');
            notice.push_str(warn);
        }
    }

    Ok(X402Outcome::Paid {
        notice,
        chain_id,
        tx: String::new(),
        explorer: String::new(),
        http_status: paid_status,
        ok,
        amount,
        pay_to,
        resource,
        settlement,
        settlement_tx,
        settlement_explorer,
        body,
    })
}

#[allow(clippy::too_many_arguments)]
fn record_settlement_retry(
    chain_id: u64,
    nonce: &str,
    tx: &str,
    success: bool,
    undelivered: bool,
    delivered: bool,
    receipt: Option<crate::agent_shared::SignedNote>,
    account: Option<u32>,
) -> Result<(), String> {
    match payment::record_settlement(chain_id, nonce, tx, success, undelivered, delivered, receipt.clone(), account) {
        Ok(()) => Ok(()),
        Err(_) => payment::record_settlement(chain_id, nonce, tx, success, undelivered, delivered, receipt, account),
    }
}
