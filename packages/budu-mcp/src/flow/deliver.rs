// 결제 뒤 — 요구 재확인 · 판매자 정산 링크 · 영수증 · 콘텐츠 받아 넘기기.

use super::*;

/// 유효 시간이 지난 요구를 다시 확인한다 — 같은 요청을 결제 헤더 없이 다시 보내 402 를 받고, 우리가 서명한 것과
/// 같은 요구(힌트 제외)가 아직 있으면 그 새 원본을 돌려준다. 아니면 이유(사람·AI 용 짧은 문장).
/// 리다이렉트는 따라가지 않는다 — 결제 재요청이 갈 곳(`final_url`)과 같은 곳이어야 의미가 있다.
pub(super) async fn reconfirm_offer(
    request: &FetchRequest,
    final_url: &reqwest::Url,
    picked: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let client = http_client_no_redirect()?;
    let resp = request
        .apply(&client, final_url.as_str())
        .send()
        .await
        .map_err(|_| ts!("판매자에게 다시 연결하지 못했어요", "the seller couldn't be reached").to_string())?;
    if resp.status().as_u16() != 402 {
        return Err(tf!(
            "판매자가 결제 요구 대신 HTTP {} 로 답했어요",
            "the seller answered HTTP {} instead of a payment challenge",
            resp.status().as_u16()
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
    x402::find_same_offer(&pr, picked).ok_or_else(|| {
        ts!(
            "결제 조건(금액·받는 곳·메모 등)이 바뀌었어요",
            "the payment terms (amount, recipient, memo…) had changed"
        )
        .to_string()
    })
}

/// 서명 갈래에서 판매자가 정산 증빙에 적은 tx 와 탐색기 링크(78 실결제에서 확인한 빈칸 — AI 가 결제 링크를
/// 바로 못 보여 줬다). 지갑이 체인에서 확인한 값이 아니라 **판매자 주장**이다. 2xx·`success` 가 거짓이 아님·tx 해시 꼴일
/// 때만 — 아무 문자열이나 링크로 만들면 판매자가 고른 주소로 사람을 보내게 된다. 직접 제출은 `tx` 가 이미 우리 것이라 빈 값.
pub(super) fn seller_settlement_link(
    http_ok: bool,
    settlement: &str,
    explorer: (&str, &str),
) -> (String, String) {
    match x402::parse_settlement(settlement) {
        Some((tx, true)) if http_ok && x402::is_tx_hash(&tx) => {
            let link = format!("{}{tx}{}", explorer.0, explorer.1);
            (tx, link)
        }
        _ => (String::new(), String::new()),
    }
}

/// 위임장을 판매자에게 실어 보내는 헤더 — base64(JSON). 판매자는 무시해도 되고, 원하면 «사람이 서명한 범위 안의
/// 결제» 를 RPC 없이 검증한다(`agent_shared::parse_mandate`). 결제 프로토콜 헤더는 건드리지 않는다.
pub const MANDATE_HEADER: &str = "X-Budu-Mandate";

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
fn receipt_body(
    chain_id: u64,
    signed: &crate::policy::SvmSigned,
    settle_tx: &str,
    pay_to: &str,
    units: &str,
    method: &str,
    url: &str,
    body: &fetch::FetchedBody,
    job: &str,
    mandate: Option<&crate::agent_shared::SignedNote>,
    agent: &str,
) -> String {
    let mandate_id = mandate
        .and_then(crate::agent_shared::parse_mandate)
        .map(|m| m.id)
        .unwrap_or_default();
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
        mandate: mandate_id,
        agent: agent.into(),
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
        amount,
        pay_to,
        resource,
        mandate,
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
    if let Some(m) = &mandate {
        use base64::{engine::general_purpose::STANDARD as B64, Engine};
        if let Ok(json) = serde_json::to_string(m) {
            builder = builder.header(MANDATE_HEADER, B64.encode(json));
        }
    }
    let paid_resp = match builder.send().await {
        Ok(r) => r,
        Err(e) => {
            let msg = tf!("결제 재요청 실패: {e}", "The paid re-request failed: {e}");
            // 🔴 **서명 갈래도 연결이 한 번 붙었으면 「안 냈다」가 아니다**.
            // 서명된 인가는 헤더에 실려 **이미 서버에 닿았을 수 있고**, 서버·페이실리테이터는 응답을 보내기 전에
            // 정산할 수 있다. 여기서 평범한 `Err` 를 돌리면 AI 는 다시 부르고 **새 트랜잭션(새 memo)으로 두 번째 결제**를
            // 받는다 — 둘 다 정산될 수 있다. 연결 자체가 안 됐을 때(`is_connect`)만 확실히 아무것도 안 갔다.
            if !e.is_connect() {
                // 내역에 「내용 못 받음」 표시 — 결말(정산·만료)은 GUI 체인 확인이 우리 서명으로 정한다.
                let _ = payment::record_settlement(chain_id, &signed.signature, "", false, true, false, None);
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
    // 정산 증빙 헤더도 이름이 갈린다 — V2 는 PAYMENT-RESPONSE, 옛 어댑터는 X-PAYMENT-RESPONSE. 둘 다 본다(우선순위는 버전이 정한 이름).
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
    // 판매자가 허락한 보관 시간 — 본문을 읽기 전에 헤더에서.
    let cache_ttl = crate::saving::ttl_from_headers(paid_resp.headers());
    let body = fetch::read_response(paid_resp).await;

    // 정산 tx 해시를 뽑아 GUI 내역에 반영되도록 기록(우리 서명으로 "signed" 항목과 매칭).
    // **2xx(실제 정산 성공) 응답일 때만** 기록한다 — 비-2xx 응답에 위조 PAYMENT-RESPONSE 헤더를
    // 실어 보내 GUI 내역을 가짜 "정산됨"으로 오염시키는 걸 막는다.
    // 여긴 **서명만 한 결제**를 정산 tx 로 잇는 자리다.
    let http_ok = (200..300).contains(&paid_status);
    let mut recorded = false;
    if http_ok && !settlement.is_empty() {
        // 정산 tx 는 판매자 말이다 — 솔라나 서명 꼴(64바이트 base58)이 아니면 내역에 잇지 않는다.
        // 체인에서 signatures[1] 을 대조하는 건 GUI 의 체인 확인(confirm.rs).
        // 실패 보고는 tx 없이도 잇는다 — 엉터리 tx 칸 때문에 내역이 「signed」 로 남지 않게.
        if let Some((tx, success)) = x402::parse_settlement(&settlement)
            .map(|(tx, ok)| (if x402::is_tx_hash(&tx) { tx } else { String::new() }, ok))
            .filter(|(tx, ok)| !ok || !tx.is_empty())
        {
            let full = success && !body.incomplete && !body.save_failed;
            // 내용을 끝까지 받은 결제만 영수증을 만든다 — 끊긴 응답의 해시를 «받은 내용» 이라 서명하지 않는다.
            let receipt = if full {
                crate::agent::agent_id().and_then(|agent| {
                    crate::agent::sign_note(&receipt_body(
                        chain_id,
                        &signed,
                        &tx,
                        &pay_to,
                        &units,
                        request.method.as_str(),
                        url,
                        &body,
                        &job,
                        mandate.as_ref(),
                        &agent,
                    ))
                })
            } else {
                None
            };
            let _ = payment::record_settlement(
                chain_id,
                &signed.signature,
                &tx,
                success,
                body.incomplete || body.save_failed,
                // 내용을 끝까지 받아 남겼다는 긍정 신호 — 정산 성공 + 본문 완전 + 저장 성공일 때만.
                // 저장이 늦어 아직 모르면(save_pending) 붙이지 않는다 — 작업 예산의 «같은 결제 10분» 예외가 열리지 않게.
                success && !body.incomplete && !body.save_failed && !body.save_pending,
                receipt,
            );
            recorded = true;
        }
    }
    // 서명은 서버 손에 갔는데 내용을 끝까지 못 받았다(거절·끊김·저장 실패) — 내역에 「내용 못 받음」 표시만 남긴다.
    // 상태는 바꾸지 않는다: 돈이 나갔는지는 GUI 의 체인 확인이 우리 서명으로 정한다.
    if !recorded && (!http_ok || body.incomplete || body.save_failed) {
        let _ = payment::record_settlement(chain_id, &signed.signature, "", false, true, false, None);
    }
    let (settlement_tx, settlement_explorer) =
        seller_settlement_link(http_ok, &settlement, explorer);

    // 🔴 서명 갈래에서 2xx 인데 정산 증빙이 `success:false` 라고 말하면 「정산 성공」이 아니다 —
    // HTTP 2xx 만 보고 «확인됨» 이라 하면 GUI 내역(「정산 실패」)과 어긋난다. 서명은 서버 손에
    // 있으니 나중에 정산될 수도 있다 → `ok=false` 로 두면 `payment_state` 가 「모름」으로 말한다.
    let ok = http_ok && !x402::settlement_says_failed(&settlement);
    // 리다이렉트를 따라 다른 주소가 판 내용이면 보관하지 않는다 — 처음 부른 주소의 이름으로 남의 데이터를 내지 않게.
    if let (Some(key), Some(ttl)) = (&cache_key, cache_ttl) {
        // 승인 창이 떠 있는 사이 계정이 바뀌었으면 보관하지 않는다 — 열쇠의 계정이 실제로 산 계정이 아닐 수 있다.
        let same_account = crate::wallet::active_account().is_ok_and(|a| a.address == key.account);
        if key.url == url && same_account && crate::saving::storable(ok, &body) {
            crate::saving::store(chain_id, key, ttl, &body, &amount, &pay_to);
        }
    }

    let notice = if body.save_failed {
        // 결제 뒤 받은 파일을 못 남겼다 — 바이트는 사라졌고, 다시 받으려면 또 결제된다.
        ts!(
            "결제한 응답을 파일로 저장하지 못했어요(저장 폴더 권한이나 디스크 공간). 다시 요청하면 또 결제돼요 — 사용자에게 알리고, 저장 문제를 고친 뒤에 다시 할지 물어보세요.",
            "The paid response couldn't be saved to a file (folder permission or disk space). Asking again pays again — tell the user and ask before retrying once saving is fixed."
        )
        .to_string()
    } else if body.incomplete {
        // 결제는 됐거나 됐을 수 있는데 응답이 중간에 끊겼다 — 다시 부르면 또 결제된다.
        ts!(
            "결제 뒤 응답을 끝까지 받지 못했어요(끊겼거나 크기 상한을 넘음). 다시 요청하면 또 결제될 수 있어요 — 남긴 부분이 있으면 body·saved_file 에 있어요. 사용자에게 알리세요.",
            "The response after payment didn't arrive in full (cut off, or over the size limit). Asking again may pay again — whatever was kept is in body / saved_file. Tell the user."
        )
        .to_string()
    } else {
        String::new()
    };

    Ok(X402Outcome::Paid {
        notice,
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
