// 어댑터 공통 결제 흐름 — MCP 서버(main.rs)가 쓰는 x402 결제 로직.
//
// 결제·x402 의 보안 민감한 부분(리다이렉트 가드·single-flight·정산 게이팅·승인 대기)을 여기 한 곳에
// 모은다. 두 어댑터가 각자 구현하면 한쪽만 고쳐져 보안이 갈라질 위험이 있다 → 하나의 진실.
//
// 비번은 절대 여기로 들어오지 않는다. 이 모듈은 GUI 에 "요청"만 하고, 서명·전송은 GUI 가
// 사람 승인을 받아 수행한다(payment.rs 의 파일 IPC). 한도·긴급잠금·화이트리스트도 GUI 가 강제한다.

use crate::chain::active_chain;
use crate::fetch::{self, FetchRequest};
use crate::{payment, x402};

mod deliver;
mod http;
mod outcome;
mod preflight;
mod verify;

pub use outcome::*;
use deliver::*;
use http::*;
use preflight::*;
use verify::*;
use crate::{tf, ts};

/// 402 응답 본문 상한(바이트) — 외부 서버가 거대 본문으로 어댑터 메모리를 채우지 못하게 스트리밍으로 끊는다.
/// 콘텐츠 응답의 상한은 `fetch::MAX_RESPONSE_BYTES`.
const MAX_BODY_BYTES: u64 = 4 * 1024 * 1024; // 4 MiB

/// x402 유료 리소스를 가져온다. GET → 402 면 결제 요구 파싱 → GUI 승인(서명) → 결제 헤더로 재요청.
///
/// `memo` = 호출자가 준 결제 사유(없으면 서버 설명으로 폴백).
/// `request` = 보낼 method·headers·body. **첫 요청과 결제 재요청이 이 값 하나를 쓴다.**
/// `fresh` = 캐시를 건너뛰고 새로 산다(AI 가 최신 값을 꼭 원할 때).
/// `Err` = 진행 불가(요청/파싱 실패·앱 꺼짐·대기 중·시간 초과·서명 누락·재요청 실패).
pub async fn run_x402(
    url: &str,
    request: &FetchRequest,
    memo: Option<&str>,
    job: Option<&str>,
    fresh: bool,
    biz_meta: Option<&str>,
) -> Result<X402Outcome, String> {
    let biz_meta = biz_meta
        .map(budu_shared::biz_memo::validate_biz_meta)
        .transpose()
        .map_err(|_| ts!("비즈니스 데이터 첨부는 2,048바이트 이하의 일반 텍스트여야 해요.", "biz_meta must be valid UTF-8 up to 2,048 bytes without control or bidi characters.").to_string())?
        .unwrap_or("")
        .to_string();
    let url = url.trim().to_string();
    let parsed_url = reqwest::Url::parse(&url)
        .map_err(|e| tf!("요청 주소가 올바르지 않아요: {e}", "Invalid request URL: {e}"))?;
    // URL 에 자격 증명(userinfo)이 박혀 있으면 최초 probe 전부터 차단한다.
    if !parsed_url.username().is_empty() || parsed_url.password().is_some() {
        return Err(ts!(
            "요청 URL 에 사용자 이름·비밀번호가 포함돼 있어 보내지 않았어요.",
            "Refusing to send a request URL containing embedded credentials."
        )
        .into());
    }
    // 자격 증명 헤더·본문·쿼리가 실린 요청은 최초 probe 전부터 평문 비루프백 HTTP 전송을 차단한다.
    if (!request.is_plain_get() || parsed_url.query().is_some()) && !payment_url_ok(&parsed_url) {
        return Err(tf!(
            "이 주소는 암호화되지 않은 http 라 헤더·본문·쿼리를 보내지 않았어요: {}",
            "Not sending headers, body, or query parameters over unencrypted http: {}",
            display_safe_url(parsed_url.as_str())
        ));
    }
    // 0) 같은 URL 을 이미 샀고 판매자가 허락한 신선도 안이면 묻지 않고 0원으로 돌려준다(saving.rs 머리).
    // 인증된 에이전트 키의 공개키로 캐시를 격리한다(키 교체 뒤 새 키가 이전 키의 유료 캐시를 읽지 않게).
    let authenticated_agent_key = crate::agent::current()
        .map(|(_, sk)| bs58::encode(sk.verifying_key().to_bytes()).into_string());
    let cache_key = request
        .is_plain_get()
        .then(|| {
            let agent = authenticated_agent_key.clone()?;
            if agent.is_empty() {
                return None;
            }
            let u = parsed_url.to_string();
            let account = crate::wallet::active_account().ok()?.address;
            Some(crate::saving::CacheKey { url: u, account, agent })
        })
        .flatten();
    if let (Some(key), false) = (&cache_key, fresh) {
        let chain_id = active_chain().chain_id;
        if let Some(c) = crate::saving::lookup(chain_id, key) {
            crate::saving::record_saving(chain_id, &c, job.unwrap_or_default());
            let cached_body = c.body();
            taint_or_err(crate::taint::record_response(&parsed_url, &cached_body))?;
            return Ok(X402Outcome::Cached {
                body: cached_body,
                saved: c.amount.clone(),
                pay_to: c.pay_to.clone(),
                cached_at: c.stored_at,
                expires_at: c.expires_at,
            });
        }
    }
    // 1) 먼저 그냥 보내 본다(인자 없는 GET 만 SSRF·Referer 가드 아래 리다이렉트 추적). 402 가 아니면 그대로 반환.
    let follow = request.is_plain_get();
    let (resp, hops) = send_probe(request, &parsed_url, follow).await?;
    let http_status = resp.status().as_u16();
    if !follow && matches!(http_status, 301 | 302 | 303 | 307 | 308) {
        // 상대 경로면 요청한 주소 기준으로 풀어서 알려 준다.
        let location = resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(|l| {
                resp.url()
                    .join(l)
                    .map(|u| u.to_string())
                    .unwrap_or_else(|_| l.to_string())
            })
            .unwrap_or_else(|| "?".to_string());
        taint_or_err(crate::taint::record_redirect(resp.url(), &location))?;
        return Err(tf!(
            "서버가 다른 주소로 가라고 했어요(HTTP {http_status} → {location}). 그 주소로 다시 요청하세요. 아무것도 결제하지 않았어요.",
            "The server redirected this request (HTTP {http_status} → {location}). Send it to that address instead. Nothing was paid.",
        ));
    }
    if !hops.is_empty() {
        taint_or_err(crate::taint::record_redirect_chain(&hops))?;
    }
    if http_status != 402 {
        let resp_url = resp.url().clone();
        let body = fetch::read_response(resp).await;
        taint_or_err(crate::taint::record_response(&resp_url, &body))?;
        return Ok(X402Outcome::NotPaid { http_status, body });
    }

    let final_url = resp.url().clone();
    let mut challenged_at = std::time::Instant::now();
    // 평문 HTTP 로는 결제하지 않는다(로컬 개발 서버만 예외). HTTPS → HTTP 다운그레이드도 여기서 차단.
    if !payment_url_ok(&final_url) {
        return Err(tf!(
            "이 주소는 암호화되지 않은 http 라 결제하지 않았어요: {}",
            "Not paying over unencrypted http: {}",
            final_url
        ));
    }

    // 2) 결제 요구 파싱 → 우리가 처리 가능한 요구 선택.
    // V2는 요구가 `payment-required` 헤더(base64)에, V1은 본문에 온다. 본문을 소비하기 전에 헤더 먼저.
    let pr_header = resp
        .headers()
        .get("payment-required")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    // 402 본문도 스트리밍 상한으로 읽는다(Content-Length 없는 거대 응답 차단). 잘렸으면 = 비정상.
    let (body402_bytes, truncated) = fetch::read_limited(resp, MAX_BODY_BYTES as usize).await?;
    if truncated {
        return Err(ts!(
            "402 응답 본문이 너무 큽니다",
            "The 402 response body is too large"
        )
        .into());
    }
    let body402 = String::from_utf8_lossy(&body402_bytes).into_owned();
    let required = x402::parse_required(pr_header.as_deref(), &body402).map_err(|e| {
        tf!(
            "402 형식 파싱 실패: {e}",
            "Couldn't parse the 402 response: {e}"
        )
    })?;
    // 체인을 **한 번** 읽어 고르기·대조·요청 각인을 모두 그 값으로 한다.
    let picked = active_chain();
    let req = x402::pick_requirement_for(&required, &picked).map_err(|e| {
        if crate::taint::record_response(&final_url, &fetch::FetchedBody::text(&e)) {
            e
        } else {
            taint_record_err()
        }
    })?;
    // 🔴 **요구를 고른 그 순간의 체인을 붙잡는다**. 고른 뒤 사용자가 네트워크를
    // 바꾸면 요청 작성기가 **바뀐 체인**을 각인하고 GUI 는 그 각인과 현재가 같으니 그대로 승인한다.
    // 그래서 고른 체인을 요청에 각인하고, GUI 는 승인할 때 현재 체인과 다시 대조한다.
    let picked_chain = picked.chain_id;
    let picked_explorer = (picked.explorer_tx_prefix, picked.explorer_tx_suffix);
    let amount_usdc = x402::base_units_to_usdc(&req.amount)?;
    // 🔴 승인 창·내역·알림에 보이는 리소스 URL은 **우리가 실제로 요청한 최종 URL**이다.
    // 402 응답이 주장한 `resource` 를 보이면 evil.example 이 `resource: "https://api.trusted.io/x"` 라고
    // 적는 것만으로 **사람이 보는 창에 신뢰 도메인이 뜬다**(비번을 넣는 판단 근거가 공격자가 쓴 문자열이 된다).
    // 서버의 주장은 프로토콜 제출(V2 raw 에코)에만 쓰고, 사람에게는 보여주지 않는다.
    let resource = final_url.to_string();
    // 팝업에 보일 사유: 호출자 memo > 서버 description(V1 요구별/V2 최상위) > 빈 값.
    let memo = memo
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| {
            let d = clip_seller_memo(&required.description(&req));
            (!d.is_empty()).then_some(d)
        })
        .unwrap_or_default();

    // 3) 승인 전 사전 점검 — 앱 생존 · single-flight · 판매자 빈도 한도 · 판매자 ATA.
    preflight_before_approval(&picked, req.pay_to.trim(), !biz_meta.is_empty()).await?;

    // 4) GUI에 서명 요청 → 사람 승인 → 서명 트랜잭션 수신.
    // 요청을 쓰기 직전에 **고를 때의 체인 그대로인지** 본다. 바뀌었으면 아직 아무것도
    // 안 썼으니 여기서 멈추는 게 답이다 — 다시 부르면 새 체인의 챌린지로 처음부터 간다.
    if active_chain().chain_id != picked_chain {
        return Err(ts!(
            "결제를 준비하는 사이 네트워크가 바뀌었어요. 아무것도 결제하지 않았습니다 — 다시 시도하세요.",
            "The network changed while this payment was being prepared. Nothing was paid — try again."
        )
        .into());
    }
    ensure_app_capabilities(!biz_meta.is_empty())?;
    let tainted_from =
        crate::taint::check_payment(&parsed_url, &final_url, &hops, req.pay_to.trim())
            .unwrap_or_default();
    let written = payment::write_x402_request(
        req.pay_to.trim(),
        &amount_usdc,
        &memo,
        &display_safe_url(&resource),
        picked_chain,
        req.terms.clone(),
        job.unwrap_or_default(),
        &tainted_from,
        &biz_meta,
    )?;
    // 캐시 저장 열쇠는 실제로 요청에 각인된 계정과 인증된 에이전트에 정확히 묶는다.
    let cache_key = cache_key.map(|mut k| {
        k.account = written.account.address.clone();
        k
    });
    let (result, app_gone) = payment::await_result_expected(
        &written.id,
        Some(crate::policy::KIND_X402),
        picked_chain,
        payment::APPROVAL_TIMEOUT,
    )
    .await;
    let result = match result {
        Some(r) => r,
        // 아무것도 안 나갔다(요청은 await_result 가 거뒀다).
        // 기다리는 사이 앱이 죽었으면(하트비트 끊김) «사용자가 응답 안 함» 이 아니다(실측: 승인 직후 앱이 죽은 경우).
        None if app_gone => {
            return Err(ts!(
                "승인을 기다리는 사이 지갑 앱이 꺼졌거나 응답을 멈췄어요. 아무것도 결제하지 않았습니다 — 사용자에게 알리고, 앱을 다시 켠 뒤 시도하세요.",
                "The wallet app quit or stopped responding while waiting for approval. Nothing was paid — tell the user, and try again after the app is reopened."
            )
            .into());
        }
        None => {
            return Err(ts!(
                "승인 시간 초과(5분). 사용자가 응답하지 않았어요.",
                "Approval timed out after 5 minutes — the user didn't respond."
            )
            .into());
        }
    };
    // 「불명」 = GUI 가 서명을 끝내기 전에 우리가 기다림을 접었다 → 서명은 **서버로 가지 않는다**(보낼
    // 사람이 우리뿐이다). 그러니 이건 「아무것도 안 나감」이다.
    if result.status == "unknown" {
        return Ok(X402Outcome::Declined {
            status: "failed".into(),
            detail: ts!(
                "지갑이 서명을 끝내기 전에 기다림이 끝났어요. 서명은 서버로 보내지 않았으니 아무것도 결제되지 않았습니다 — 다시 시도해도 됩니다.",
                "This call stopped waiting before the wallet finished signing. The signature was never sent to the server, so nothing was paid — it is safe to try again."
            )
            .into(),
        });
    }
    if result.status != "approved" {
        return Ok(X402Outcome::Declined {
            status: result.status, // rejected | failed
            detail: result.detail,
        });
    }
    // 5) 서명으로 제출물을 만든다 — 전송 전에 트랜잭션이 이번 요청의 계정·조건·서명과 일치하는지 검증한다.
    let mandate_id = result.resolved_mandate_id();
    let payment = result.x402.ok_or(ts!(
        "승인됐지만 서명 페이로드가 비어 있어요",
        "Approved, but the signature payload is empty"
    ))?;
    verify_signed_x402_tx(&payment, &written.account.address, &req.terms, picked.usdc_decimals)?;
    // 5-1) 🔴 승인이 판매자가 잡은 유효 시간을 넘겼으면(실제 경과 시간 비교) **제출 전에 402 를 다시 받아**
    // 같은 조건인지 보고, 새 챌린지 전체(`resource` 포함)로 제출물을 만든다.
    let mut required = required;
    let mut req = req;
    let elapsed = challenged_at.elapsed();
    if elapsed >= std::time::Duration::from_secs(req.max_timeout_secs) {
        let waited = elapsed.as_secs();
        if request.method != reqwest::Method::GET {
            return Ok(X402Outcome::Declined {
                status: "failed".into(),
                detail: tf!(
                    "승인에 {waited}초가 걸려 판매자의 결제 유효 시간({}초)을 넘겼습니다. 중복 실행을 막기 위해 비멱등 요청을 다시 보내지 않았고 서명도 전송하지 않아 아무것도 결제되지 않았습니다.",
                    "Approval took {waited}s, past the seller's {}s payment window. To avoid duplicate side effects, the non-idempotent request wasn't resent and nothing was paid.",
                    req.max_timeout_secs
                ),
            });
        }
        match reconfirm_offer(request, &final_url, &req.raw).await {
            Ok(ReconfirmOutcome::Challenge(fresh_pr, fresh_offer, received_at)) => {
                required = fresh_pr;
                req.raw = fresh_offer;
                challenged_at = received_at;
            }
            Ok(ReconfirmOutcome::Free { http_status, body }) => {
                taint_or_err(crate::taint::record_response(&final_url, &body))?;
                return Ok(X402Outcome::NotPaid { http_status, body });
            }
            Err(why) => {
                return Ok(X402Outcome::Declined {
                    status: "failed".into(),
                    detail: tf!(
                        "승인에 {waited}초가 걸려 판매자의 결제 유효 시간({}초)을 넘겼고, 다시 확인해 보니 {why}. 서명을 보내지 않았으니 아무것도 결제되지 않았습니다 — 같은 요청을 다시 하면 새 승인 창이 뜹니다.",
                        "Approval took {waited}s, past the seller's {}s payment window, and on re-checking {why}. The signature was never sent, so nothing was paid — asking again shows a new approval prompt.",
                        req.max_timeout_secs
                    ),
                });
            }
        }
    }
    if blockhash_expired(&picked, payment.last_valid_block_height).await {
        return Ok(X402Outcome::Declined {
            status: "failed".into(),
            detail: ts!(
                "승인 결과를 받는 사이 서명 블록해시가 이미 만료되어 전송하지 않았습니다. 아무것도 결제되지 않았습니다 — 다시 시도하세요.",
                "The signed blockhash had already expired before submission, so nothing was sent or paid — try again."
            ).into(),
        });
    }
    if challenged_at.elapsed() >= std::time::Duration::from_secs(req.max_timeout_secs) {
        return Ok(X402Outcome::Declined {
            status: "failed".into(),
            detail: ts!(
                "제출 직전 판매자의 결제 유효 시간이 만료되어 서명을 보내지 않았습니다. 아무것도 결제되지 않았습니다 — 다시 시도하세요.",
                "The seller's payment window expired just before submission, so nothing was sent or paid — try again."
            ).into(),
        });
    }
    let sub = required.build_submission(&req, &payment)?;
    let outcome = deliver(Delivery {
        sub, url: final_url.as_str(), request, signed: payment, explorer: picked_explorer,
        chain_id: picked_chain, network_caip2: picked.x402_network_caip2,
        payer: written.account.address, account_index: Some(written.account.index),
        amount: amount_usdc, pay_to: req.pay_to, resource: display_safe_url(&resource),
        mandate_id, agent_pubkey: written.agent_pubkey,
        job: crate::policy::clip_job(job.unwrap_or_default()),
        units: req.terms.amount.clone(), cache_key,
    }).await?;
    if let X402Outcome::Paid { body, .. } = &outcome {
        crate::taint::record_response(&final_url, body);
    }
    Ok(outcome)
}

/// 결제 제출물 하나를 보낼 때 필요한 것 — `deliver` 의 인자.
struct Delivery<'a> {
    sub: x402::Submission,
    /// 402 를 실제로 낸 최종 URL — 결제 헤더는 여기에만, 리다이렉트를 따라가지 않고 보낸다.
    url: &'a str,
    /// 첫 요청과 같은 method·headers·body — 서명한 결제와 다른 걸 사지 않게.
    request: &'a FetchRequest,
    /// 부분 서명한 트랜잭션(정산 기록을 우리 서명으로 잇는다 — GUI 내역의 「signed」 줄 detail 과 같은 값).
    signed: crate::policy::SvmSigned,
    /// 결제한 체인의 탐색기 tx 링크 앞부분 — 서명 갈래의 판매자 정산 tx 를 링크로 만들 때.
    explorer: (&'static str, &'static str),
    /// 결제한 체인 — 정산 기록 파일을 고른다. 응답을 기다리는 사이 활성 체인이 바뀔 수 있다.
    chain_id: u64,
    /// 기대한 CAIP-2 네트워크 — 정산 응답의 `network` 칸 대조용.
    network_caip2: &'static str,
    /// 결제 요청에 각인된 보내는 계정 주소 — 정산 응답의 `payer` 대조 및 캐시 귀속 확인용.
    payer: String,
    /// 결제 요청에 각인된 계정 인덱스 — 정산 큐 힌트용.
    account_index: Option<u32>,
    amount: String,
    pay_to: String,
    resource: String,
    /// 이 결제를 덮은 위임장 id — 판매자에게는 보내지 않고 로컬 조달 영수증에 id 만 적는다.
    mandate_id: String,
    /// 요청 서명 시 사용한 에이전트 공개키 — 영수증 서명 직전 키 교체 여부를 대조한다.
    agent_pubkey: Option<String>,
    job: String,
    /// 결제 금액 base unit(영수증용).
    units: String,
    /// 응답을 보관할 열쇠(처음 부른 URL + 계정 + 인증된 에이전트) — 인자 없는 GET 일 때만.
    cache_key: Option<crate::saving::CacheKey>,
}

#[cfg(test)]
mod tests;

/// x402 흐름 future 크기 상한 — src-tauri 승인 future 가 디버그에서 215KB 로 불어 작업 스레드 스택을 넘친 적이 있다.
#[cfg(test)]
mod future_size_guard;
