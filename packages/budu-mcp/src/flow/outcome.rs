// x402 결제 흐름의 결과(`X402Outcome`)와 돈의 행방 판정(`payment_state`) · JSON 직렬화.

use crate::fetch::FetchedBody;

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
        /// 결제 체인 ID(101 = mainnet, 103 = devnet) — 공식 verify_url 검증 기준.
        chain_id: u64,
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
                chain_id: _,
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
                // 행방은 «나갔을 수 있음» — GUI 의 정산 확인(confirm/mod.rs)이 체인에서 우리 서명으로 결말을 낸다.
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
            if let X402Outcome::Paid {
                ok: true,
                chain_id,
                settlement_tx,
                ..
            } = self
            {
                if b.content_type == "application/json" {
                    let raw_meta = b.meta_receipt_raw.as_deref().unwrap_or(&b.text);
                    if let Some(ev) =
                        crate::agent_shared::extract_source_evidence(raw_meta, settlement_tx, *chain_id)
                    {
                        v["verify_url"] = serde_json::json!(ev.verify_url);
                        v["source_hash"] = serde_json::json!(ev.source_hash);
                        v["source_provider"] = serde_json::json!(ev.provider);
                        v["source_collected_at"] = serde_json::json!(ev.collected_at);
                        v["source_raw_captured"] = serde_json::json!(ev.raw_captured);
                        v["source_has_sample"] = serde_json::json!(ev.has_sample);
                    }
                }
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
