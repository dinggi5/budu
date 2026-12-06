// 보내기 — 사람이 직접 SOL 이나 USDC 를 다른 지갑으로 보낸다.
//
// x402 결제와 **다른 길**이다 — AI(MCP)는 이 길에 닿지 못한다. 시작점은 큰 창의 «보내기» 시트 하나이고,
// 언제나 사람이 비밀번호로 서명한다(자율 결제·작업 예산이 없다). 결제 한도(결제당·하루)는 «AI가 쓰는 돈» 의 장치라
// 사람 송금엔 적용하지 않는다(USDC 도) — 대신 긴급 잠금은 똑같이 막고, 보내기 전에 받는 주소·금액·수수료를 시트에서 다시 보여 준다.
//
// 순서 «비번 → 블록해시(클러스터 확인) → 잔액·받는 계정 확인 → 조립 → 자체 검증 → 서명 → 먼저 적기 → 보내기 → 확인».
// 트랜잭션은 레거시 메시지 하나 — 손으로 직렬화한다(svm_x402 와 같은 원칙).
//   - SOL: System Program Transfer 하나.
//   - USDC: Associated Token CreateIdempotent(받는 쪽 USDC 계좌가 없으면 만든다, 있으면 아무것도 안 함) + SPL Token
//     TransferChecked. 수수료·새 계좌 렌트는 우리 SOL 로 낸다 — x402 와 달리 대신 내 줄 facilitator 가 없다.
//
// 기록: `~/.budu/sol_sends(-체인번호)(-a계정).json`(`chain_file` 규칙 — 데브넷은 접미사 없음, 메인넷은 `-101`).
// 파일 이름은 SOL 만 보내던 때 그대로 둔다(옮기면 «보내는 중» 기록을 잃을 수 있다). 한 줄에 `token` 칸이 있고, 없으면 SOL.
// USDC 결제 내역(history)과 **따로** 둔다 — 섞으면 장부 합계·판매자 묶음·영수증 CSV·MCP get_history·한도가 사람 송금을 AI 결제로 읽는다.
//
// 🔴 «나갔나 모름» 을 끝내는 법은 정산 확정(confirm.rs)과 같다: 서명이 체인에 있으면 그 결과, 없으면 그 블록해시의
//    마지막 유효 높이가 finalized 된 뒤에만 «만료 · 안 나감». 보내기 RPC 가 HTTP 단에서 끊기면(응답 없음) 나갔을 수 있다 —
//    «보내는 중» 으로 남기고 다시 보내지 말라고 말한다. 결말 모르는 송금이 하나라도 있으면(토큰 무관) 새로 보내지 않는다.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use zeroize::Zeroizing;

use crate::balance::parse_to_addr;
use crate::chain::{active_chain, chain_file, with_pinned_chain};
use crate::i18n::{tf, ts};
use crate::keys::SolKeypair;
use crate::lock::read_lock;
use crate::settings::{effective_rpc, redact_urls};
use crate::solana::{self, encode_pubkey, parse_pubkey, rpc_call, RpcError};
use crate::store::{budu_dir, now_secs};
use crate::wallet::{account_file_name, active_account_index, unlock_signer_keep, with_pinned_account};

mod amount;
mod build;
mod chain;
mod record;
pub(crate) use amount::*;
pub(crate) use build::*;
use chain::*;
use record::*;

pub(crate) const SYSTEM_PROGRAM: &str = "11111111111111111111111111111111";
const SOL_DECIMALS: u32 = 9;
/// 서명 하나짜리 트랜잭션의 기본 수수료(5,000 lamports/서명). 우선 수수료는 넣지 않는다.
pub(crate) const FEE_LAMPORTS: u64 = 5_000;
/// rent 면제 최소 잔액 두 가지 — 보낼 때마다 `getMinimumBalanceForRentExemption` 으로 실측한다.
/// 고정값을 믿지 않는 이유: 솔라나가 rent 를 낮췄다(2026-11 실측, 데브넷·메인넷 같음: 0바이트 650,240 · 165바이트 1,488,440 —
/// 옛 고정값 890,880 · 2,039,280 과 다르다). 못 읽으면 옛 값(더 높다 = 더 많이 막는 쪽)으로 판단한다.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct Rent {
    /// 데이터 0바이트 계정 — 이보다 적게 남거나(0 은 괜찮다) 새 계정에 이보다 적게 보내면 런타임이 거절한다.
    pub(crate) sys: u64,
    /// SPL 토큰 계정(165바이트) — 받는 쪽 USDC 계좌가 없을 때 우리가 만들며 내는 값.
    pub(crate) ata: u64,
}

pub(crate) const RENT_FALLBACK: Rent = Rent { sys: 890_880, ata: 2_039_280 };

/// 실측 rent (엄격 — 견적·송금용). RPC 오류나 비정상 값은 폴백하지 않고 실패로 돌린다.
async fn fetch_rent_strict(c: &reqwest::Client, rpc: &str) -> Result<Rent, String> {
    let q = |n: u64| rpc_call(c, rpc, "getMinimumBalanceForRentExemption", json!([n, {"commitment": "confirmed"}]));
    let (a, b) = tokio::join!(q(0), q(165));
    let sys = a.map_err(|e| e.to_string())?.as_u64().ok_or_else(|| "rent(0) format".to_string())?;
    let ata = b.map_err(|e| e.to_string())?.as_u64().ok_or_else(|| "rent(165) format".to_string())?;
    if sys == 0 || ata <= sys {
        return Err("invalid rent values".into());
    }
    Ok(Rent { sys, ata })
}

/// 실측 rent (화면 안내용 — 못 읽으면 옛 값으로 폴백).
async fn fetch_rent(c: &reqwest::Client, rpc: &str) -> Rent {
    match fetch_rent_strict(c, rpc).await {
        Ok(r) if r.sys <= RENT_FALLBACK.sys && r.ata <= RENT_FALLBACK.ata => r,
        Ok(r) => r,
        Err(_) => RENT_FALLBACK,
    }
}
/// 파일에 남길 최근 기록 수.
const KEEP: usize = 200;
/// 만료 판정 여유 블록(confirm.rs 와 같은 값).
const EXPIRY_MARGIN: u64 = 32;
const IX_TRANSFER: u32 = 2;
/// Associated Token Program `CreateIdempotent` — 계좌가 이미 있으면 아무것도 안 하고 성공한다.
const IX_ATA_CREATE_IDEMPOTENT: u8 = 1;
/// SPL Token `TransferChecked` — 민트·decimals 를 같이 넘겨 런타임이 한 번 더 대조한다.
const IX_TRANSFER_CHECKED: u8 = 12;

/// 보낼 토큰.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Token {
    Sol,
    Usdc,
}

impl Token {
    fn parse(s: &str) -> Result<Token, String> {
        match s {
            "SOL" => Ok(Token::Sol),
            "USDC" => Ok(Token::Usdc),
            _ => Err(ts!("보낼 토큰을 골라 주십시오 (SOL 또는 USDC)", "Pick a token to send (SOL or USDC)").into()),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Token::Sol => "SOL",
            Token::Usdc => "USDC",
        }
    }
}

fn sol_token() -> String {
    "SOL".into()
}

/// 보낸 기록 한 줄.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct SolSend {
    pub(crate) ts: u64,
    pub(crate) to: String,
    /// "SOL" · "USDC". SOL 만 보내던 때의 기록엔 이 칸이 없다 → SOL.
    #[serde(default = "sol_token")]
    pub(crate) token: String,
    /// 그 토큰의 최소 단위 금액(SOL = lamports, USDC = 10^-6). 옛 기록은 `lamports` 로 적혀 있다.
    #[serde(rename = "units", alias = "lamports")]
    pub(crate) units: u64,
    /// 우리 서명 = tx id (서명자가 우리 하나라 첫 서명이 곧 tx id — 탐색기에서 바로 찾힌다).
    pub(crate) signature: String,
    /// "sending"(서명해서 보냈거나 보내는 중 — 나갔을 수 있음) · "confirmed"(나감) · "failed"(안 나감) · "expired"(안 나감)
    /// · "unknown"(블록해시는 만료됐는데 RPC 가 그 무렵 기록을 안 갖고 있어 «없음» 을 못 믿음 — 나갔을 수 있음.
    ///   새 송금을 막지 않고 «탐색기에서 확인» 을 말한다. 나중에 체인에서 찾으면 그 결과로 바뀐다)
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) detail: String,
    /// 이 블록해시의 마지막 유효 높이 — 만료 판정의 열쇠.
    pub(crate) valid_until: u64,
    /// 블록해시를 받은 슬롯. «체인에 없음 → 만료» 는 RPC 가 이 슬롯부터의 기록을 갖고 있을 때만 믿는다
    /// (기록을 지운 노드는 나간 송금도 «없음» 이라고 답한다).
    /// None = 옛 기록(이 칸이 생기기 전). Some(0) = RPC 가 슬롯을 안 알려 줌(→ «없음» 을 못 믿는다).
    #[serde(default)]
    pub(crate) slot: Option<u64>,
    /// 화면 확인 시트 1건의 멱등 식별자 — 같은 시트 재시도에서 앞 송금이 방금 확정됐을 때 중복 송금을 막는다.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) intent_id: String,
    /// 체인에서 finalized 수준까지 최종 확정됐는지 — confirmed 만 본 상태는 갈래가 되돌려질 수 있어 계속 확인한다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) finalized: bool,
    /// 보낸 지갑 주소(계정 대조용).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) from: String,
    /// 송금한 체인 id(탐색기 링크 대조용).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub(crate) chain_id: u64,
    /// JS 정밀도(2^53) 손실 방지용 십진 문자열 base unit (`get_sends` 에서 채운다).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) units_str: String,
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

/// 송금 결과(화면용).
#[derive(Serialize)]
pub(crate) struct SolSendResult {
    signature: String,
    status: String,
}

/// SOL 또는 USDC 를 보낸다 — 비밀번호 승인. AI 쪽(MCP)에는 이 명령이 없다.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn send_funds(
    password: String,
    token: String,
    to: String,
    amount: String,
    expected_chain_id: u64,
    expected_from: String,
    intent_id: Option<String>,
    allow_create_ata: Option<bool>,
    max_sol_need: Option<u64>,
) -> Result<SolSendResult, String> {
    let password = Zeroizing::new(password);
    let token = Token::parse(&token)?;
    // 잠금 대기 전(명령 시작 시점)의 긴급 잠금 세대를 붙잡아 대기 중 잠금→해제가 끼어도 전송하지 않게 한다.
    let lock_gen = crate::lock::lock_generation();
    if read_lock() {
        return Err(lock_msg());
    }
    // 한 번에 한 건 — 이중 송금 가드(has_pending)와 기록(prepend) 사이를 동시 호출이 지나가지 못하게.
    // 잠금을 잡은 **뒤** 활성 체인을 대조해 대기 중 네트워크 전환을 차단한다.
    let _one = SEND_LOCK.lock().await;
    if active_chain().chain_id != expected_chain_id {
        return Err(ts!(
            "확인 화면을 연 뒤 네트워크 설정이 바뀌었습니다. 보내지 않았습니다 — 시트를 다시 여십시오.",
            "The network setting changed after you opened this sheet. Nothing was sent — reopen it."
        )
        .into());
    }
    // 대조한 그 체인으로 고정한다(설정을 다시 읽지 않는다).
    with_pinned_chain(
        expected_chain_id,
        with_pinned_account(active_account_index(), async move {
            send_inner(
                &password,
                token,
                &to,
                &amount,
                &expected_from,
                intent_id.as_deref().unwrap_or("").trim(),
                allow_create_ata.unwrap_or(false),
                max_sol_need,
                lock_gen,
            )
            .await
        }),
    )
    .await
}

fn lock_msg() -> String {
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

/// 받는 지갑 계정 확인 — 프로그램 소유 계정(토큰 계정·PDA)이나 프로그램이면 거절. 있으면 true.
/// SOL 이든 USDC 든 «일반 지갑 주소» 에만 보낸다 — 사람이 USDC «계좌 주소» 를 붙여 넣는 실수를 막는다.
fn wallet_account_exists(info: &Value) -> Result<bool, String> {
    let Some(val) = info.pointer("/value") else {
        return Err(ts!(
            "받는 주소 조회 응답 형식이 올바르지 않아 보내지 않았습니다.",
            "The recipient account lookup returned an unexpected format, so nothing was sent."
        )
        .into());
    };
    if val.is_null() {
        return Ok(false);
    }
    let Some(a) = val.as_object() else {
        return Err(ts!(
            "받는 주소 조회 응답 형식이 올바르지 않아 보내지 않았습니다.",
            "The recipient account lookup returned an unexpected format, so nothing was sent."
        )
        .into());
    };
    let Some(owner_prog) = a.get("owner").and_then(Value::as_str) else {
        return Err(ts!(
            "받는 주소의 소유자 정보를 확인하지 못해 보내지 않았습니다.",
            "Couldn't verify the recipient account owner, so nothing was sent."
        )
        .into());
    };
    let Some(executable) = a.get("executable").and_then(Value::as_bool) else {
        return Err(ts!(
            "받는 주소의 계정 속성을 확인하지 못해 보내지 않았습니다.",
            "Couldn't verify the recipient account flags, so nothing was sent."
        )
        .into());
    };
    // System 소유라도 데이터가 있거나(nonce 계정 등) 데이터 칸이 누락/비정상 인코딩이면 지갑이 아니다.
    let data_empty = match a.get("data") {
        Some(Value::Array(arr)) if arr.len() == 2 => {
            arr[0].as_str() == Some("") && arr[1].as_str() == Some("base64")
        }
        _ => false,
    };
    if executable || owner_prog != SYSTEM_PROGRAM || !data_empty {
        return Err(ts!(
            "받는 주소가 일반 지갑이 아닙니다(토큰 계정이나 프로그램). 여기로 보낸 돈은 꺼낼 수 없을 수 있어 보내지 않았습니다.",
            "That address isn't a regular wallet (a token account or a program). Funds sent there may be stuck, so nothing was sent."
        )
        .into());
    }
    Ok(true)
}

fn not_wallet_msg() -> String {
    ts!(
        "받는 주소가 지갑 주소가 아닙니다(프로그램이 만든 주소). 지갑 주소로만 보냅니다.",
        "That isn't a wallet address (it's program-derived). Send to wallet addresses only."
    )
    .into()
}

#[allow(clippy::too_many_arguments)]
async fn send_inner(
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
    let units = match token {
        Token::Sol => parse_sol(amount)?,
        Token::Usdc => parse_usdc(amount, chain.usdc_decimals)?,
    };
    let to = parse_to_addr(to)?;
    let to_key = parse_pubkey(&to).ok_or("bad address")?;
    // SOL·USDC 모두 일반 지갑(곡선 위 키)으로만 보낸다 — 이미 자금이 있는 PDA 로 보낸 SOL 도 꺼낼 수 없다.
    if !solana::is_on_curve(&to_key) {
        return Err(not_wallet_msg());
    }
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        return Err(lock_msg());
    }
    // 멱등 송금 식별자 확인: 같은 시트 재시도면 조건(토큰·받는 주소·금액·보내는 계정)을 대조한 뒤 기존 결과를 돌려준다.
    if !intent_id.is_empty() {
        if let Some(prev) = get_sends().into_iter().find(|r| r.intent_id == intent_id) {
            let same_tuple = prev.token == token.name()
                && prev.to == to
                && prev.units == units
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
            && r.token == token.name()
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
        return Err(ts!("받는 주소가 올바른 솔라나 주소가 아닙니다", "That recipient isn't a valid Solana address").into());
    }
    let rpc = effective_rpc();
    let c = client()?;
    let owner = signer.address();
    let (info, rent) = tokio::join!(
        rpc_call(&c, &rpc, "getAccountInfo", json!([to, {"commitment": "confirmed", "encoding": "base64"}])),
        fetch_rent_strict(&c, &rpc),
    );
    let to_exists = wallet_account_exists(&info.map_err(|e| not_sent(e.to_string()))?)?;
    let rent = rent.map_err(not_sent)?;

    // 잔액·받는 계좌 확인을 블록해시 조회보다 먼저 끝내 서명 직전 블록해시의 신선도를 최대한 높인다.
    match token {
        Token::Sol => {
            let balance = rpc_call(&c, &rpc, "getBalance", json!([owner, {"commitment": "confirmed"}]))
                .await
                .map_err(|e| not_sent(e.to_string()))?
                .pointer("/value")
                .and_then(Value::as_u64)
                .ok_or_else(|| not_sent("getBalance".into()))?;
            check_amounts(balance, units, to_exists, &rent)?;
        }
        Token::Usdc => {
            let q = solana::BalanceQuery {
                rpc_url: &rpc,
                owner: &owner,
                usdc_mint: chain.usdc_mint,
                usdc_decimals: chain.usdc_decimals,
                genesis_hash: chain.genesis_hash,
            };
            let (mine, ata) = tokio::join!(
                solana::fetch_balances(&c, &q),
                solana::token_account_exists(&c, &rpc, chain.genesis_hash, &to, chain.usdc_mint, chain.usdc_decimals),
            );
            let mine = mine.map_err(|e| crate::balance::describe(e, chain.genesis_hash))?;
            let ata_exists = ata.map_err(|e| {
                let e = redact_urls(&e);
                tf!(
                    "받는 쪽 USDC 계좌를 확인하지 못해 보내지 않았습니다 ({e})",
                    "Couldn't check the recipient's USDC account, so nothing was sent ({e})"
                )
            })?;
            if !ata_exists && !allow_create_ata {
                return Err(ts!(
                    "받는 쪽 USDC 계좌가 없어 계좌 생성 비용(SOL)이 추가로 필요합니다. 보내지 않았습니다 — 시트를 다시 열어 수수료를 확인하십시오.",
                    "The recipient no longer has a USDC account, so opening one requires extra SOL rent. Nothing was sent — reopen the sheet to review the fee."
                )
                .into());
            }
            if let Some(max_need) = max_sol_need {
                let actual_need = usdc_sol_need(ata_exists, &rent);
                if actual_need > max_need {
                    return Err(ts!(
                        "확인 화면에서 본 수수료·계좌 생성 비용보다 실제 비용이 커져 보내지 않았습니다 — 시트를 다시 열어 비용을 확인하십시오.",
                        "The required SOL fee/rent rose above the quoted amount you reviewed, so nothing was sent — reopen the sheet to review the updated cost."
                    )
                    .into());
                }
            }
            check_usdc_amounts(mine.lamports, mine.usdc_units, units, ata_exists, chain.usdc_decimals, &rent)?;
        }
    }

    // 블록해시는 클러스터 확인(genesis)과 같이 서명 직전에 받는다.
    let latest = solana::fetch_latest_blockhash(&c, &rpc, chain.genesis_hash).await.map_err(not_sent)?;
    if latest.slot == 0 || latest.last_valid_block_height == 0 {
        return Err(not_sent(
            ts!("블록해시 슬롯·만료 높이 누락", "missing blockhash slot or expiry height").into(),
        ));
    }
    if read_lock() || crate::lock::lock_generation() != lock_gen {
        return Err(lock_msg());
    }
    let (tx, sig) = match token {
        Token::Sol => sign_transfer(&signer, &to_key, units, &latest.blockhash).map_err(self_check_failed)?,
        Token::Usdc => {
            let mint = parse_pubkey(chain.usdc_mint).expect("상수");
            if allow_create_ata {
                sign_usdc_transfer(&signer, &to_key, &mint, chain.usdc_decimals, units, &latest.blockhash)
            } else {
                // 수수료만 승인한 경우 CreateIdempotent 를 빼고 TransferChecked 만 서명한다.
                sign_usdc_transfer_only(&signer, &to_key, &mint, chain.usdc_decimals, units, &latest.blockhash)
            }
            .map_err(self_check_failed)?
        }
    };
    let signature = bs58::encode(sig).into_string();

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
            if let Ok((s @ (SigStatus::ConfirmedOk | SigStatus::FinalizedOk | SigStatus::FinalizedFailed), _)) =
                signature_status(&c, &rpc, &signature).await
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
            return Ok(SolSendResult { signature, status: status.into() });
        }
    }
    Ok(SolSendResult { signature, status: "sending".into() })
}

/// USDC 시트가 비밀번호를 받기 **전에** 쓰는 미리보기 — 받는 주소가 지갑인지, 그쪽 USDC 계좌가 있는지(없으면 렌트가 든다).
/// 돈을 움직이지 않는다. 실제 송금은 send_funds 가 같은 확인을 다시 한다.
#[derive(Serialize)]
pub(crate) struct UsdcQuote {
    ata_exists: bool,
    /// 이 송금에 필요한 SOL(lamports) — 수수료 + (계좌 없으면) 렌트.
    sol_need: u64,
    /// 내고 남는 SOL 은 0 이거나 이 값 이상.
    rent_exempt_min: u64,
}

#[tauri::command]
pub(crate) async fn usdc_send_quote(to: String) -> Result<UsdcQuote, String> {
    let chain = active_chain();
    with_pinned_chain(chain.chain_id, async move {
        let to = parse_to_addr(&to)?;
        let to_key = parse_pubkey(&to).ok_or("bad address")?;
        if !solana::is_on_curve(&to_key) {
            return Err(not_wallet_msg());
        }
        let rpc = effective_rpc();
        let c = client()?;
        let (info, ata, rent) = tokio::join!(
            rpc_call(&c, &rpc, "getAccountInfo", json!([to, {"commitment": "confirmed", "encoding": "base64"}])),
            solana::token_account_exists(&c, &rpc, chain.genesis_hash, &to, chain.usdc_mint, chain.usdc_decimals),
            fetch_rent_strict(&c, &rpc),
        );
        let lookup_failed = |e: String| -> String {
            let e = redact_urls(&e);
            tf!("받는 주소를 확인하지 못했습니다 ({e})", "Couldn't check the recipient ({e})")
        };
        wallet_account_exists(&info.map_err(|e| lookup_failed(e.to_string()))?)?;
        let ata_exists = ata.map_err(|e| {
            let e = redact_urls(&e);
            tf!("받는 쪽 USDC 계좌를 확인하지 못했습니다 ({e})", "Couldn't check the recipient's USDC account ({e})")
        })?;
        let rent = rent.map_err(|e| {
            let e = redact_urls(&e);
            tf!("계좌 생성 비용을 확인하지 못했습니다 ({e})", "Couldn't check rent cost ({e})")
        })?;
        Ok(UsdcQuote { ata_exists, sol_need: usdc_sol_need(ata_exists, &rent), rent_exempt_min: rent.sys })
    })
    .await
}

/// 노드가 트랜잭션을 **받지 않았다** 가 확실한 JSON-RPC 오류 코드.
/// -32002 사전 시뮬레이션 실패 · -32003 서명 검증 실패 · -32602 잘못된 인자 · -32600 잘못된 요청.
/// 메시지가 비어 있거나 «이미 처리됨» 이면 확실한 거절로 보지 않는다.
fn surely_rejected(code: i64, message: &str) -> bool {
    let m = message.trim().to_ascii_lowercase();
    if m.is_empty() || m.contains("alreadyprocessed") || m.contains("already been processed") {
        return false;
    }
    matches!(code, -32002 | -32003 | -32602 | -32600)
}

static SEND_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn has_pending() -> bool {
    get_sends().iter().any(|r| r.status == "sending")
}

/// 최근 보낸 기록 — 화면용. 못 읽으면 빈 목록. `units_str` 을 채워 JS 2^53 정밀도 손실을 막는다.
#[tauri::command]
pub(crate) fn get_sends() -> Vec<SolSend> {
    let mut list = path().and_then(|p| read_at(&p)).unwrap_or_default();
    for r in &mut list {
        if r.units_str.is_empty() {
            r.units_str = r.units.to_string();
        }
    }
    list
}

/// «보내는 중» 기록의 결말을 체인에 묻는다. 서명이 있으면 그 결과, 없으면 마지막 유효 높이가 finalized 된 뒤에만 «만료».
/// 바뀐 게 있으면 true.
#[tauri::command]
pub(crate) async fn check_sends() -> bool {
    with_pinned_chain(active_chain().chain_id, with_pinned_account(active_account_index(), check_inner())).await
}

async fn check_inner() -> bool {
    if !crate::store::app_lock_held() {
        return false;
    }
    // «보내는 중» · «결말 모름» · finalized 전의 «confirmed» 를 계속 확인한다.
    let pending: Vec<SolSend> = get_sends().into_iter().filter(needs_reconcile).collect();
    if pending.is_empty() {
        return false;
    }
    let Ok(c) = client() else { return false };
    let chain = active_chain();
    let rpc = effective_rpc();
    // 딴 클러스터 RPC 에 물으면 «없음» 이 거짓이 된다.
    match rpc_call(&c, &rpc, "getGenesisHash", json!([])).await {
        Ok(g) if g.as_str() == Some(chain.genesis_hash) => {}
        _ => return false,
    }
    // 높이를 **먼저** 읽는다 — 그 뒤에 서명 상태가 «없음» 이면, 그 높이까지 확정된 블록 어디에도 없다는 뜻이다.
    let Some(finalized) = rpc_call(&c, &rpc, "getBlockHeight", json!([{"commitment": "finalized"}]))
        .await
        .ok()
        .and_then(|v| v.as_u64())
    else {
        return false;
    };
    let min_ledger = rpc_call(&c, &rpc, "minimumLedgerSlot", json!([])).await.ok().and_then(|v| v.as_u64());
    let mut changed = false;
    for r in pending {
        let res = match signature_status(&c, &rpc, &r.signature).await {
            Ok((SigStatus::FinalizedOk, _)) => update(&r.signature, "confirmed", "", true),
            Ok((SigStatus::ConfirmedOk, _)) => update(&r.signature, "confirmed", "", false),
            Ok((SigStatus::FinalizedFailed, _)) => update(&r.signature, "failed", "", true),
            Ok((SigStatus::Absent, ctx_slot))
                if (r.status == "sending" || r.status == "unknown" || (r.status == "confirmed" && !r.finalized))
                    && finalized > r.valid_until.saturating_add(EXPIRY_MARGIN) =>
            {
                let ctx_ok = ctx_slot.is_some_and(|cs| r.slot.is_some_and(|s| s > 0 && cs >= s));
                if ctx_ok && ledger_covers(min_ledger, r.slot) {
                    update(&r.signature, "expired", "", true)
                } else {
                    update(&r.signature, "unknown", "", false)
                }
            }
            // Pending · Malformed · RPC 오류는 결말을 단정하지 않고 다음 폴링으로 미룬다.
            _ => Ok(false),
        };
        if matches!(res, Ok(true)) {
            changed = true;
        }
    }
    changed
}

/// «체인에 없음» 을 믿어도 되나 — RPC 의 가장 오래된 슬롯이 송금 슬롯 이하일 때만.
/// 슬롯이 없거나(옛 기록) 0 이면 잘라 낸 노드에서 거짓 만료가 나올 수 있어 만료로 단정하지 않는다.
fn ledger_covers(min_ledger: Option<u64>, slot: Option<u64>) -> bool {
    match slot {
        Some(s) if s > 0 => min_ledger.is_some_and(|m| m <= s),
        _ => false,
    }
}

/// 화면에 쓸 값(수수료·최소 잔액) — 시트가 «전부 보내기» 와 안내를 같은 값으로 계산하게. rent 는 실측(못 읽으면 옛 값).
#[derive(Serialize)]
pub(crate) struct SendRules {
    fee_lamports: u64,
    rent_exempt_min: u64,
    ata_rent: u64,
}

#[tauri::command]
pub(crate) async fn send_rules() -> SendRules {
    let rent = match client() {
        Ok(c) => fetch_rent(&c, &effective_rpc()).await,
        Err(_) => RENT_FALLBACK,
    };
    SendRules { fee_lamports: FEE_LAMPORTS, rent_exempt_min: rent.sys, ata_rent: rent.ata }
}

/// USDC 송금 메시지에 들어가는 계정 여덟 개 — 순서가 곧 레거시 메시지의 계정 표다.
/// [0 나(서명·쓰기) · 1 내 USDC 계좌(쓰기) · 2 받는 쪽 USDC 계좌(쓰기) · 3 받는 지갑 · 4 민트 · 5 System · 6 Token · 7 ATA 프로그램]
struct UsdcKeys([[u8; 32]; 8]);

#[cfg(test)]
mod tests;
