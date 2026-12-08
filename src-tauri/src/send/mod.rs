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
//   - 설정에서 우선순위 수수료를 켜 두면 위 메시지 앞에 Compute Budget 명령 둘이 붙는다(`priority.rs`).
//
// 기록: `~/.budu/sol_sends(-체인번호)(-a계정).json`(`chain_file` 규칙 — 데브넷은 접미사 없음, 메인넷은 `-101`).
// 파일 이름은 SOL 만 보내던 때 그대로 둔다(옮기면 «보내는 중» 기록을 잃을 수 있다). 한 줄에 `token` 칸이 있고, 없으면 SOL.
// USDC 결제 내역(history)과 **따로** 둔다 — 섞으면 장부 합계·판매자 묶음·영수증 CSV·MCP get_history·한도가 사람 송금을 AI 결제로 읽는다.
//
// 🔴 «나갔나 모름» 을 끝내는 법은 정산 확정(confirm/mod.rs)과 같다: 서명이 체인에 있으면 그 결과, 없으면 그 블록해시의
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
mod execute;
mod priority;
pub(crate) mod record;
pub(crate) mod spl;
pub(crate) use amount::*;
pub(crate) use build::*;
use chain::*;
pub(crate) use chain::{client, fetch_rent_strict, signature_status, surely_rejected, wallet_account_exists, SigStatus};
use execute::*;
pub(crate) use execute::not_wallet_msg;
pub(crate) use priority::*;
use record::*;
pub(crate) use record::sent_addresses_for;

pub(crate) const SYSTEM_PROGRAM: &str = "11111111111111111111111111111111";
const SOL_DECIMALS: u32 = 9;
/// 서명 하나짜리 트랜잭션의 기본 수수료(5,000 lamports/서명). 우선순위 수수료는 설정에서 켰을 때 `priority.rs` 가 따로 더한다.
pub(crate) const FEE_LAMPORTS: u64 = 5_000;
/// rent 면제 최소 잔액 두 가지 — 네트워크·시점마다 값이 달라질 수 있어 보낼 때마다
/// `getMinimumBalanceForRentExemption` 으로 실측한다. 조회에 실패하면 보수적으로 더 높은
/// 옛 기본값(0바이트 890,880 · 165바이트 2,039,280 lamports)을 폴백으로 쓴다.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct Rent {
    /// 데이터 0바이트 계정 — 이보다 적게 남거나(0 은 괜찮다) 새 계정에 이보다 적게 보내면 런타임이 거절한다.
    pub(crate) sys: u64,
    /// SPL 토큰 계정(165바이트) — 받는 쪽 USDC 계좌가 없을 때 우리가 만들며 내는 값.
    pub(crate) ata: u64,
}

pub(crate) const RENT_FALLBACK: Rent = Rent {
    sys: 890_880,
    ata: 2_039_280,
};

/// 파일에 남길 최근 기록 수.
const KEEP: usize = 200;
/// 만료 판정 여유 블록(confirm/mod.rs 와 같은 값).
const EXPIRY_MARGIN: u64 = 32;
const IX_TRANSFER: u32 = 2;
/// Associated Token Program `CreateIdempotent` — 계좌가 이미 있으면 아무것도 안 하고 성공한다.
const IX_ATA_CREATE_IDEMPOTENT: u8 = 1;
/// SPL Token `TransferChecked` — 민트·decimals 를 같이 넘겨 런타임이 한 번 더 대조한다.
const IX_TRANSFER_CHECKED: u8 = 12;

/// 보낼 토큰.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Token {
    Sol,
    Usdc,
    Spl { mint: String, symbol: String },
}

impl Token {
    pub(crate) fn parse(s: &str, mint: Option<&str>, chain_usdc_mint: &str) -> Result<Token, String> {
        let mint_trim = mint.map(str::trim).unwrap_or("");
        if !mint_trim.is_empty() {
            if mint_trim == chain_usdc_mint {
                return Ok(Token::Usdc);
            }
            if parse_pubkey(mint_trim).is_none() {
                return Err(ts!("올바른 토큰 민트 주소가 아닙니다", "Invalid token mint address").into());
            }
            let sym = s.trim();
            let symbol = if sym.is_empty() || sym == "SPL" {
                let chars: Vec<char> = mint_trim.chars().collect();
                if chars.len() > 10 {
                    format!("{}…{}", chars[..4].iter().collect::<String>(), chars[chars.len() - 4..].iter().collect::<String>())
                } else {
                    mint_trim.to_string()
                }
            } else {
                sym.chars().take(16).collect()
            };
            return Ok(Token::Spl { mint: mint_trim.to_string(), symbol });
        }
        match s {
            "SOL" => Ok(Token::Sol),
            "USDC" => Ok(Token::Usdc),
            _ => Err(ts!(
                "보낼 토큰을 골라 주십시오",
                "Pick a token to send"
            )
            .into()),
        }
    }
    fn name(&self) -> &str {
        match self {
            Token::Sol => "SOL",
            Token::Usdc => "USDC",
            Token::Spl { symbol, .. } => symbol.as_str(),
        }
    }
    fn mint_str(&self) -> &str {
        match self {
            Token::Spl { mint, .. } => mint.as_str(),
            _ => "",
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
    /// 임의 SPL / Token-2022 송금일 때의 민트 주소(SOL·USDC 는 빈 값).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) mint: String,
    /// 임의 SPL / Token-2022 송금일 때의 소수 자릿수(SOL·USDC 는 0 생략).
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub(crate) decimals: u8,
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

/// 송금 결과(화면용).
#[derive(Serialize)]
pub(crate) struct SolSendResult {
    signature: String,
    status: String,
}

/// SOL · USDC 또는 임의 SPL / Token-2022 토큰을 보낸다 — 비밀번호 승인. AI 쪽(MCP)에는 이 명령이 없다.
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
    mint: Option<String>,
) -> Result<SolSendResult, String> {
    let password = Zeroizing::new(password);
    // 잠금 대기 전(명령 시작 시점)의 긴급 잠금 세대를 붙잡아 대기 중 잠금→해제가 끼어도 전송하지 않게 한다.
    let lock_gen = crate::lock::lock_generation();
    if read_lock() {
        return Err(lock_msg());
    }
    // 한 번에 한 건 — 이중 송금 가드(has_pending)와 기록(prepend) 사이를 동시 호출이 지나가지 못하게.
    // 잠금을 잡은 **뒤** 활성 체인을 대조해 대기 중 네트워크 전환을 차단한다.
    let _fin = crate::updater::try_enter_finance()?;
    let _one = SEND_LOCK.lock().await;
    let chain = active_chain();
    if chain.chain_id != expected_chain_id {
        return Err(ts!(
            "확인 화면을 연 뒤 네트워크 설정이 바뀌었습니다. 보내지 않았습니다 — 시트를 다시 여십시오.",
            "The network setting changed after you opened this sheet. Nothing was sent — reopen it."
        )
        .into());
    }
    let token = Token::parse(&token, mint.as_deref(), chain.usdc_mint)?;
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

/// USDC 시트가 비밀번호를 받기 **전에** 쓰는 미리보기 — 받는 주소가 지갑인지, 그쪽 USDC 계좌가 있는지(없으면 렌트가 든다).
/// 돈을 움직이지 않는다. 실제 송금은 send_funds 가 같은 확인을 다시 한다.
#[derive(Serialize)]
pub(crate) struct UsdcQuote {
    ata_exists: bool,
    /// 이 송금에 필요한 SOL(lamports) — 수수료 + (계좌 없으면) 렌트.
    sol_need: u64,
    /// 그 가운데 수수료(기본 + 우선순위) — 시트가 계좌 만들기 값과 나눠 보여 준다.
    fee_lamports: u64,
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
            rpc_call(
                &c,
                &rpc,
                "getAccountInfo",
                json!([to, {"commitment": "confirmed", "encoding": "base64"}]),
            ),
            solana::token_account_exists(
                &c,
                &rpc,
                chain.genesis_hash,
                &to,
                chain.usdc_mint,
                chain.usdc_decimals,
            ),
            fetch_rent_strict(&c, &rpc),
        );
        let lookup_failed = |e: String| -> String {
            let e = redact_urls(&e);
            tf!(
                "받는 주소를 확인하지 못했습니다 ({e})",
                "Couldn't check the recipient ({e})"
            )
        };
        wallet_account_exists(&info.map_err(|e| lookup_failed(e.to_string()))?)?;
        let ata_exists = ata.map_err(|e| {
            let e = redact_urls(&e);
            tf!(
                "받는 쪽 USDC 계좌를 확인하지 못했습니다 ({e})",
                "Couldn't check the recipient's USDC account ({e})"
            )
        })?;
        let rent = rent.map_err(|e| {
            let e = redact_urls(&e);
            tf!(
                "계좌 생성 비용을 확인하지 못했습니다 ({e})",
                "Couldn't check rent cost ({e})"
            )
        })?;
        // 계좌가 없으면 계좌 만들기 명령을 싣는 송금이 된다 — 수수료도 그 종류로 잡는다(send_inner 와 같은 기준).
        let fee = usdc_fee(Priority::current(), !ata_exists);
        Ok(UsdcQuote {
            ata_exists,
            sol_need: usdc_sol_need(fee, ata_exists, &rent),
            fee_lamports: fee,
            rent_exempt_min: rent.sys,
        })
    })
    .await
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
    with_pinned_chain(
        active_chain().chain_id,
        with_pinned_account(active_account_index(), check_inner()),
    )
    .await
}

/// 화면에 쓸 값(수수료·최소 잔액) — 시트가 «전부 보내기» 와 안내를 같은 값으로 계산하게. rent 는 실측(못 읽으면 옛 값).
#[derive(Serialize)]
pub(crate) struct SendRules {
    /// SOL 송금의 수수료(기본 + 우선순위).
    fee_lamports: u64,
    /// USDC 송금의 수수료(받는 쪽 계좌가 이미 있을 때) — 받는 주소를 적기 전의 안내용.
    usdc_fee_lamports: u64,
    /// 우선순위 수수료 단계("off" · "normal" · "fast") — 시트가 수수료에 «포함» 을 적을지 정한다.
    priority: &'static str,
    rent_exempt_min: u64,
    ata_rent: u64,
}

#[tauri::command]
pub(crate) async fn send_rules() -> SendRules {
    let rent = match client() {
        Ok(c) => fetch_rent(&c, &effective_rpc()).await,
        Err(_) => RENT_FALLBACK,
    };
    let prio = Priority::current();
    SendRules {
        fee_lamports: sol_fee(prio),
        usdc_fee_lamports: usdc_fee(prio, false),
        priority: prio.name(),
        rent_exempt_min: rent.sys,
        ata_rent: rent.ata,
    }
}

/// USDC 송금 메시지에 들어가는 계정 여덟 개 — 순서가 곧 레거시 메시지의 계정 표다.
/// [0 나(서명·쓰기) · 1 내 USDC 계좌(쓰기) · 2 받는 쪽 USDC 계좌(쓰기) · 3 받는 지갑 · 4 민트 · 5 System · 6 Token · 7 ATA 프로그램]
struct UsdcKeys([[u8; 32]; 8]);

#[cfg(test)]
mod tests;
