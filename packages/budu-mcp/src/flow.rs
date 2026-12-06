// 어댑터 공통 결제 흐름 — MCP 서버(main.rs)가 쓰는 x402 결제 로직.
//
// 결제·x402 의 보안 민감한 부분(리다이렉트 가드·single-flight·정산 게이팅·승인 대기)을 여기 한 곳에
// 모은다. 두 어댑터가 각자 구현하면 한쪽만 고쳐져 보안이 갈라질 위험이 있다 → 하나의 진실.
//
// 비번은 절대 여기로 들어오지 않는다. 이 모듈은 GUI 에 "요청"만 하고, 서명·전송은 GUI 가
// 사람 승인을 받아 수행한다(payment.rs 의 파일 IPC). 한도·긴급잠금·화이트리스트도 GUI 가 강제한다.

use crate::chain::active_chain;
use crate::fetch::{self, FetchRequest, FetchedBody};
use crate::{payment, x402};

mod deliver;
mod http;
use deliver::*;
use http::*;
use crate::{tf, ts};

/// 402 응답 본문 상한(바이트) — 외부 서버가 거대 본문으로 어댑터 메모리를 채우지 못하게 스트리밍으로 끊는다.
/// 콘텐츠 응답의 상한은 `fetch::MAX_RESPONSE_BYTES`.
const MAX_BODY_BYTES: u64 = 4 * 1024 * 1024; // 4 MiB

/// 승인 창을 띄울 수 없을 때의 안내. **하트비트가 없는 이유는 하나가 아니다.**
///
/// GUI 는 지갑이 아직 없으면(첫 실행) 하트비트를 **일부러 안 찍는다**
/// (`src-tauri/src/ipc.rs` watchdog: `!needs_setup()` 일 때만 찍는다 — 승인할 사람이 없는데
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

/// x402 리소스 가져오기 결과.
// 호출마다 하나 만들어 바로 JSON 으로 내보내는 값이라 갈래 크기 차이는 상관없다.
#[allow(clippy::large_enum_variant)]
pub enum X402Outcome {
    /// 402 가 아니었다 — 결제 불필요, 본문 그대로.
    NotPaid { http_status: u16, body: FetchedBody },
    /// 전에 결제한 같은 응답을 판매자가 허락한 신선도 안에서 다시 돌려줬다 — 판매자에게 묻지 않았고 0원이다.
    Cached {
        body: FetchedBody,
        /// 그때 낸 금액 = 이번에 아낀 금액(USDC).
        saved: String,
        pay_to: String,
        cached_at: u64,
        expires_at: u64,
    },
    /// 결제가 필요했지만 사용자가 승인하지 않았다(rejected | failed).
    Declined { status: String, detail: String },
    /// 🔴 **돈이 나갔을 수 있는데 콘텐츠를 못 받았다** — 서명이 서버에 닿은 뒤 연결이 끊긴 경우("unknown").
    /// 이 갈래가 따로 있는 이유: 이걸 `Declined`(안 냈다)나 `Err`(진행 불가)로 뭉치면 AI 가
    /// **다시 결제한다**. tx 해시와 「다시 요청하면 또 결제된다」를 구조로 들고 나간다.
    PaidNoContent {
        tx: String,
        explorer: String,
        /// "pending"(GUI 는 받혔다는데 영수증을 못 봄) | "unknown"(GUI 도 받혔는지 모름)
        /// | "undelivered"(채굴됐는데 증거를 못 보냄) | "reverted"(체인에서 실패 — 결제액은 안 나감)
        reason: String,
        notice: String,
    },
    /// 결제하고 콘텐츠를 받았다.
    Paid {
        /// **재시도하면 안 된다**는 말이 필요할 때만 채워진다(저장 실패·응답 끊김 등).
        /// 빈 값 = 덧붙일 말 없음. 🔴 빈 값이라고 «안 나감» 이 아니다 — 정산 실패(`ok == false`)에 tx 가 없으면
        /// `payment_state` 는 UNKNOWN(나갔을 수 있음)이다. 돈의 행방은 늘 `payment_state` 로 판정한다.
        notice: String,
        /// 판매자가 정산 증빙으로 알려 온 트랜잭션(2xx 일 때만, 없으면 빈 값).
        tx: String,
        explorer: String,
        http_status: u16,
        /// 2xx(정산 성공) 여부. false 면 결제 헤더는 보냈으나 정산 단계에서 실패.
        ok: bool,
        amount: String,
        pay_to: String,
        resource: String,
        /// 정산 증빙 헤더(base64). 없으면 빈 문자열.
        settlement: String,
        /// 서명 갈래에서 **판매자가 정산 증빙에 적은** tx 와 그 탐색기 링크 — 지갑이 체인에서 확인한 값이
        /// 아니다. `tx` 에 섞지 않는 이유: `tx` 는 「우리가 올린 트랜잭션」이고 `payment_state` 가 그걸로 「나갔다」를
        /// 판정한다. 판매자 말로 그 판정이 바뀌면 안 된다.
        settlement_tx: String,
        settlement_explorer: String,
        body: FetchedBody,
    },
}

/// 돈의 행방 세 갈래. `paid` 한 비트로는 「확실히 나갔다」와 「나갔을 수 있다」가
/// 한 덩이였다 — 그래서 서명 갈래에서 서버가 402/500 을 돌려준 경우(페이실리테이터가 정산했는지 이 응답만으론
/// 모른다)를 `paid:true` 로 말할 수밖에 없었다. `false` 로 바꾸면 예전의 「정직한 실패 = 이중 결제」가 된다.
pub const PAYMENT_CONFIRMED: &str = "confirmed";
/// 판매자가 정산 성공 증빙을 회신했으나 아직 지갑이 체인에서 최종 확인하기 전 상태 — 재시도 금지(`paid: true`).
pub const PAYMENT_PROVISIONAL: &str = "provisional";
/// 나갔을 수 있다 — **재시도하면 두 번 나갈 수 있다.** 사람에게 알리고 확인한다.
pub const PAYMENT_UNKNOWN: &str = "unknown";
/// 확실히 아무것도 안 나갔다 — 재시도해도 된다.
pub const PAYMENT_NONE: &str = "none";

impl X402Outcome {
    /// 이 결과에서 돈이 어떻게 됐는가 — **이 함수 하나로 정한다**(같은 규칙을 두 벌로
    /// 두면 한쪽이 뒤처진다).
    pub fn payment_state(&self) -> &'static str {
        match self {
            X402Outcome::NotPaid { .. }
            | X402Outcome::Declined { .. }
            | X402Outcome::Cached { .. } => PAYMENT_NONE,
            X402Outcome::PaidNoContent { reason, .. } => match reason.as_str() {
                // 체인이 거절했다 — 가스만 나갔고 결제액은 그대로다.
                "reverted" => PAYMENT_NONE,
                // 영수증까지 봤다(성공) — 서버만 모른다.
                "undelivered" => PAYMENT_CONFIRMED,
                // pending·unknown·모르는 값 → 모른다. 모르는 값을 「안 나감」으로 접으면 재시도를 부른다.
                _ => PAYMENT_UNKNOWN,
            },
            // 직접 제출(`tx` 있음)만 체인 확정(confirmed).
            // 서명 갈래에서 판매자가 2xx + 유효 정산 증빙(`settlement_tx`)을 회신한 경우는
            // 판매자 주장이므로 provisional(`paid: true` — 재시도 금지, 체인 최종 확인은 GUI 가 이어받는다).
            X402Outcome::Paid {
                ok,
                tx,
                settlement_tx,
                ..
            } => {
                if !tx.is_empty() {
                    PAYMENT_CONFIRMED
                } else if *ok && !settlement_tx.is_empty() {
                    PAYMENT_PROVISIONAL
                } else {
                    PAYMENT_UNKNOWN
                }
            }
        }
    }

    /// 예전 `paid` 필드 — **「안 나갔다고 단정할 수 없다」** 면 true(= 그냥 재시도하지 말라). 호환용으로 남긴다.
    pub fn paid(&self) -> bool {
        self.payment_state() != PAYMENT_NONE
    }
    /// AI 에 내보내는 JSON — **한 곳에서 만든다**(어댑터마다 같은 match 를 두 벌 두면 한쪽만 고쳐진다).
    pub fn to_json(&self) -> serde_json::Value {
        let paid = self.paid();
        let payment = self.payment_state();
        let mut v = match self {
            X402Outcome::NotPaid { http_status, body } => serde_json::json!({
                "paid": paid, "payment": payment, "status": "ok",
                "http_status": http_status, "body": body.text,
            }),
            X402Outcome::Cached {
                body,
                saved,
                pay_to,
                cached_at,
                expires_at,
            } => serde_json::json!({
                "paid": paid, "payment": payment, "status": "cached",
                "cached": true,
                // 이 호출로 아낀 금액 — 같은 응답을 이미 샀다. `fresh: true` 로 부르면 새로 산다.
                "saved": saved, "asset": "USDC", "pay_to": pay_to,
                "cached_at": cached_at, "expires_at": expires_at,
                "body": body.text,
            }),
            X402Outcome::Declined { status, detail } => serde_json::json!({
                "paid": paid, "payment": payment,
                "status": status,   // rejected | failed
                "detail": detail,
            }),
            // 🔴 돈은 나갔거나 나갔을 수 있는데 콘텐츠가 없다(직접 제출). revert 만 「안 나감」이다.
            X402Outcome::PaidNoContent {
                tx,
                explorer,
                reason,
                notice,
            } => serde_json::json!({
                "paid": paid, "payment": payment,
                "status": reason,   // pending | unknown | undelivered | reverted
                "tx": tx, "explorer": explorer, "notice": notice,
            }),
            X402Outcome::Paid {
                notice,
                tx,
                explorer,
                http_status,
                ok,
                amount,
                pay_to,
                resource,
                settlement,
                settlement_tx,
                settlement_explorer,
                body,
            } => serde_json::json!({
                "paid": paid, "payment": payment,
                "status": if *ok { "ok" } else { "settlement_failed" },
                "http_status": http_status,
                "amount": amount,
                "asset": "USDC",
                "pay_to": pay_to,
                "resource": resource,
                // 판매자가 정산 증빙에 적은 트랜잭션(없으면 빈 값). `settlement_failed` 에 tx 가 없으면
                // 행방은 «나갔을 수 있음» — GUI 의 정산 확인(confirm.rs)이 체인에서 우리 서명으로 결말을 낸다.
                "tx": tx,
                "explorer": explorer,
                "settlement": settlement,   // X-PAYMENT-RESPONSE (base64) — 정산 증빙
                // 판매자가 증빙에 적은 정산 tx — 서명 갈래 성공일 때만. 지갑이 확인한 값은 아니다.
                "settlement_tx": settlement_tx,
                "settlement_explorer": settlement_explorer,
                // 빈 값이 아니면 **돈은 나갔는데 서버가 증거를 안 받은 것**이다 — 재시도 금지.
                "notice": notice,
                "body": body.text,
            }),
        };
        // 받은 응답의 종류와 저장 위치 — 본문이 있는 갈래에만, 값이 있을 때만 싣는다.
        if let Some(b) = self.body() {
            if !b.content_type.is_empty() {
                v["content_type"] = serde_json::json!(b.content_type);
            }
            if !b.saved_file.is_empty() {
                v["saved_file"] = serde_json::json!(b.saved_file);
            }
            // 저장이 늦어 결과가 먼저 나갔다 — 파일은 뒤에 이 경로에 생긴다.
            if !b.saving_file.is_empty() {
                v["saving_file"] = serde_json::json!(b.saving_file);
            }
        }
        v
    }

    /// 받은 응답(본문이 있는 갈래만).
    pub fn body(&self) -> Option<&FetchedBody> {
        match self {
            X402Outcome::NotPaid { body, .. }
            | X402Outcome::Paid { body, .. }
            | X402Outcome::Cached { body, .. } => Some(body),
            _ => None,
        }
    }
}

/// x402 유료 리소스를 가져온다. GET → 402 면 결제 요구 파싱 → GUI 승인(서명) → 결제 헤더로 재요청.
///
/// `memo` = 호출자가 준 결제 사유(없으면 서버 설명으로 폴백).
/// `request` = 보낼 method·headers·body. **첫 요청과 결제 재요청이 이 값 하나를 쓴다.**
/// `fresh` = 캐시를 건너뛰고 새로 산다(AI 가 최신 값을 꼭 원할 때).
/// `Err` = 진행 불가(요청/파싱 실패·앱 꺼짐·대기 중·시간 초과·서명 누락·재요청 실패).
/// 공유 영수증·검증 링크·내역에 안전하게 담을 URL — userinfo·query·fragment(서명 URL 토큰·API 키)를 뗀다.
fn display_safe_url(raw: &str) -> String {
    let Ok(mut u) = reqwest::Url::parse(raw) else {
        return raw.to_string();
    };
    let _ = u.set_username("");
    let _ = u.set_password(None);
    u.set_query(None);
    u.set_fragment(None);
    u.to_string()
}

/// GUI 가 돌려준 부분 서명 v0 트랜잭션이 이번 요청의 계정·조건·서명과 일치하는지 전송 전에 검증한다.
/// 다른 요청의 서명이나 변조된 페이로드가 엉뚱한 판매자에게 전달되는 것을 막는다.
fn verify_signed_x402_tx(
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

pub async fn run_x402(
    url: &str,
    request: &FetchRequest,
    memo: Option<&str>,
    job: Option<&str>,
    fresh: bool,
) -> Result<X402Outcome, String> {
    let url = url.trim().to_string();
    let parsed_url = reqwest::Url::parse(&url).map_err(|e| {
        tf!(
            "요청 주소가 올바르지 않아요: {e}",
            "Invalid request URL: {e}"
        )
    })?;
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
            return Ok(X402Outcome::Cached {
                body: c.body(),
                saved: c.amount.clone(),
                pay_to: c.pay_to.clone(),
                cached_at: c.stored_at,
                expires_at: c.expires_at,
            });
        }
    }
    // 인자 없는 GET 만 예전처럼 리다이렉트를 따라간다(위 `http_client` 주석).
    let follow = request.is_plain_get();
    let client = if follow {
        http_client()?
    } else {
        http_client_no_redirect()?
    };

    // 1) 먼저 그냥 보내 본다. 402가 아니면 결제 불필요 → 본문 그대로 반환.
    let resp = request
        .apply(&client, &url)
        .send()
        .await
        .map_err(|e| tf!("요청 실패: {e}", "The request failed: {e}"))?;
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
        return Err(tf!(
            "서버가 다른 주소로 가라고 했어요(HTTP {http_status} → {location}). 그 주소로 다시 요청하세요. 아무것도 결제하지 않았어요.",
            "The server redirected this request (HTTP {http_status} → {location}). Send it to that address instead. Nothing was paid.",
        ));
    }
    if http_status != 402 {
        let body = fetch::read_response(resp).await;
        return Ok(X402Outcome::NotPaid { http_status, body });
    }

    // probe 가 리다이렉트를 따라갔을 수 있으니 402 를 실제로 낸 "최종" URL 을 잡아둔다 —
    // 결제 재요청(서명 헤더 포함)은 이 최종 URL 에만 보낸다(원본 URL 로 보내면 다시 리다이렉트).
    let final_url = resp.url().clone();
    // 402 를 받은 시각 — 승인이 판매자의 `maxTimeoutSeconds` 를 넘기면 제출 전에 다시 확인한다.
    let challenged_at = std::time::Instant::now();
    // 🔴 **평문 HTTP 로는 결제하지 않는다**. 결제 헤더(서명된 인가)·호출자 헤더·본문이 그대로
    // 보이고 바뀔 수 있다 — 서명한 트랜잭션은 받는 사람·금액만 묶고 method·본문은 안 묶어서, 중간자가 그걸 먼저 내 버리거나
    // 다른 걸 사게 만들 수 있다. HTTPS → HTTP 로 내려간 리다이렉트도 여기서 걸린다(최종 주소를 본다). 로컬 개발 서버만 예외.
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
    let req = x402::pick_requirement_for(&required, &picked)?;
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

    // 3) 승인할 앱이 켜져 있는지 + single-flight. **조회보다 먼저** 본다 — 어차피 못 띄울
    // 요청이면 레지스트리를 4번 읽어 봐야 결과를 버릴 뿐이고, 느린 RPC 만큼 즉시 줘야 할
    // 안내가 늦어진다. 꺼져 있으면 먼저 깨운다.
    if !payment::ensure_app_alive().await {
        return Err(app_unavailable());
    }
    if payment::has_pending() {
        return Err(ts!(
            "이미 승인 대기 중인 결제가 있어요. 먼저 처리한 뒤 다시 요청하세요.",
            "A payment is already waiting for approval. Let the user handle it, then ask again."
        )
        .into());
    }

    // 3-0) 같은 판매자에게 1분 동안 너무 많이 내려 하면 창을 띄우기 전에 멈춘다(saving.rs — 되풀이 구매 고리 끊기).
    if crate::saving::seller_rate_exceeded(req.pay_to.trim()) {
        return Err(tf!(
            "이 판매자에게 1분 안에 {}건을 이미 결제했어요. 같은 데이터를 되풀이 사고 있지 않은지 확인하고 잠시 뒤 다시 시도하세요. 아무것도 결제하지 않았습니다.",
            "Already {} payments to this seller within a minute. Check you aren't buying the same data in a loop, then try again shortly. Nothing was paid.",
            crate::saving::SELLER_PER_MIN
        ));
    }

    // 3-1) 판매자 토큰 계정(ATA)이 있는지 — 승인 창 **전에**. 없으면 사람이 비번을 넣어 봐야 정산이 실패한다.
    // 못 확인하면(RPC 오류) 결제하지 않는다(닫힌 쪽). «있음» 은 잠시 기억한다(saving.rs) — «없음»·오류는 매번 다시 본다.
    if !crate::saving::ata_known(picked.chain_id, req.pay_to.trim(), picked.usdc_mint) {
        let client = http_client()?;
        let rpc = crate::wallet::effective_rpc();
        match crate::solana::token_account_exists(
            &client,
            &rpc,
            picked.genesis_hash,
            req.pay_to.trim(),
            picked.usdc_mint,
            picked.usdc_decimals,
        )
        .await
        {
            Ok(true) => crate::saving::remember_ata(picked.chain_id, req.pay_to.trim(), picked.usdc_mint),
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
    if !payment::app_supports(crate::policy::KIND_X402) {
        return Err(ts!(
            "켜져 있는 지갑 앱이 이 결제 방식을 몰라요. 앱을 다시 빌드·실행한 뒤 시도하세요. 아무것도 결제하지 않았습니다.",
            "The running wallet app doesn't support this payment method. Rebuild and reopen the app, then try. Nothing was paid."
        )
        .into());
    }
    let written = payment::write_x402_request(
        req.pay_to.trim(),
        &amount_usdc,
        &memo,
        &display_safe_url(&resource),
        picked_chain,
        req.terms.clone(),
        job.unwrap_or_default(),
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
    let mandate = result.mandate.clone();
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
        match reconfirm_offer(request, &final_url, &req.raw).await {
            Ok((fresh_pr, fresh_offer)) => {
                required = fresh_pr;
                req.raw = fresh_offer;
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
    // 5-2) 모든 대기·재확인이 끝난 직후 제출 전에 블록해시가 아직 유효한지 확인한다(리다이렉트 금지 — API 키 Referer 유출 차단).
    if payment.last_valid_block_height > 0 {
        if let Ok(c) = http_client_no_redirect() {
            if let Ok(h) = crate::solana::rpc_call(
                &c,
                &crate::wallet::effective_rpc(),
                "getBlockHeight",
                serde_json::json!([{"commitment": "confirmed"}]),
            )
            .await
            {
                if h.as_u64().is_some_and(|cur| cur > payment.last_valid_block_height) {
                    return Ok(X402Outcome::Declined {
                        status: "failed".into(),
                        detail: ts!(
                            "승인 결과를 받는 사이 서명 블록해시가 이미 만료되어 전송하지 않았습니다. 아무것도 결제되지 않았습니다 — 다시 시도하세요.",
                            "The signed blockhash had already expired before submission, so nothing was sent or paid — try again."
                        )
                        .into(),
                    });
                }
            }
        }
    }
    let sub = required.build_submission(&req, &payment)?;
    deliver(Delivery {
        sub,
        url: final_url.as_str(),
        request,
        signed: payment,
        explorer: picked_explorer,
        chain_id: picked_chain,
        network_caip2: picked.x402_network_caip2,
        payer: written.account.address,
        account_index: Some(written.account.index),
        amount: amount_usdc,
        pay_to: req.pay_to,
        resource: display_safe_url(&resource),
        mandate,
        job: crate::policy::clip_job(job.unwrap_or_default()),
        units: req.terms.amount.clone(),
        cache_key,
    })
    .await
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
    /// 이 결제를 덮은 위임장(GUI 가 결과에 실어 줌) — `X-Budu-Mandate` 헤더로 판매자에게 같이 보낸다.
    mandate: Option<crate::agent_shared::SignedNote>,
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
