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
use crate::store::{budu_dir, now_secs, write_json};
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

/// 실측 rent. 한쪽이라도 못 읽거나 값이 이상하면(0 · 옛 값보다 큼) 둘 다 옛 값.
async fn fetch_rent(c: &reqwest::Client, rpc: &str) -> Rent {
    let q = |n: u64| rpc_call(c, rpc, "getMinimumBalanceForRentExemption", json!([n, {"commitment": "confirmed"}]));
    let (a, b) = tokio::join!(q(0), q(165));
    match (a.ok().and_then(|v| v.as_u64()), b.ok().and_then(|v| v.as_u64())) {
        (Some(sys), Some(ata)) if sys > 0 && ata > sys && sys <= RENT_FALLBACK.sys && ata <= RENT_FALLBACK.ata => Rent { sys, ata },
        _ => RENT_FALLBACK,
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
    /// (기록을 지운 노드는 나간 송금도 «없음» 이라고 답한다). 옛 기록은 0.
    /// None = 옛 기록(이 칸이 생기기 전). Some(0) = RPC 가 슬롯을 안 알려 줌(→ «없음» 을 못 믿는다).
    #[serde(default)]
    pub(crate) slot: Option<u64>,
}

/// 송금 결과(화면용).
#[derive(Serialize)]
pub(crate) struct SolSendResult {
    signature: String,
    status: String,
}

/// SOL 또는 USDC 를 보낸다 — 비밀번호 승인. AI 쪽(MCP)에는 이 명령이 없다.
#[tauri::command]
pub(crate) async fn send_funds(
    password: String,
    token: String,
    to: String,
    amount: String,
    expected_chain_id: u64,
    expected_from: String,
) -> Result<SolSendResult, String> {
    let password = Zeroizing::new(password);
    let token = Token::parse(&token)?;
    // 사람이 확인 화면에서 본 네트워크와 지금 보낼 네트워크가 다르면 멈춘다(x402 의 ensure_request_chain 과 같은 뜻).
    if active_chain().chain_id != expected_chain_id {
        return Err(ts!(
            "확인 화면을 연 뒤 네트워크 설정이 바뀌었습니다. 보내지 않았습니다 — 시트를 다시 여십시오.",
            "The network setting changed after you opened this sheet. Nothing was sent — reopen it."
        )
        .into());
    }
    // 한 번에 한 건 — 이중 송금 가드(has_pending)와 기록(prepend) 사이를 동시 호출이 지나가지 못하게.
    let _one = SEND_LOCK.lock().await;
    // 대조한 그 체인으로 고정한다(설정을 다시 읽지 않는다).
    with_pinned_chain(
        expected_chain_id,
        with_pinned_account(active_account_index(), async move { send_inner(&password, token, &to, &amount, &expected_from).await }),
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
    let Some(a) = info.pointer("/value").filter(|v| !v.is_null()) else {
        return Ok(false);
    };
    let owner_prog = a.get("owner").and_then(Value::as_str).unwrap_or("");
    let executable = a.get("executable").and_then(Value::as_bool).unwrap_or(false);
    // System 소유라도 데이터가 있으면(nonce 계정 등) 지갑이 아니다.
    let has_data = a.pointer("/data/0").and_then(Value::as_str).is_some_and(|d| !d.is_empty());
    if executable || owner_prog != SYSTEM_PROGRAM || has_data {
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

async fn send_inner(password: &str, token: Token, to: &str, amount: &str, expected_from: &str) -> Result<SolSendResult, String> {
    let chain = active_chain();
    let units = match token {
        Token::Sol => parse_sol(amount)?,
        Token::Usdc => parse_usdc(amount, chain.usdc_decimals)?,
    };
    let to = parse_to_addr(to)?;
    let to_key = parse_pubkey(&to).ok_or("bad address")?;
    if token == Token::Usdc && !solana::is_on_curve(&to_key) {
        return Err(not_wallet_msg());
    }
    if read_lock() {
        return Err(lock_msg());
    }
    // 🔴 결말을 모르는 앞 송금이 있으면 새로 보내지 않는다 — 사람이 «안 갔나?» 하고 같은 걸 다시 보내면 이중 송금이다.
    //    먼저 체인에 물어 끝낼 수 있는 건 끝내고, 그래도 남으면 거절한다(블록해시 만료까지 1~2분이면 결말이 난다).
    if has_pending() {
        check_inner().await;
        if has_pending() {
            return Err(ts!(
                "앞서 보낸 송금의 결과를 아직 모릅니다. 나갔을 수 있으니 1~2분 뒤 다시 시도하십시오. 계속 이러면 지정한 RPC 가 결과 조회를 못 하는 것일 수 있습니다 — 설정의 RPC 서버를 확인하십시오.",
                "An earlier transfer's outcome isn't known yet. It may have gone through — try again in a minute or two. If this keeps happening, your RPC may not support looking up results — check the RPC server in Settings."
            )
            .into());
        }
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
    // 블록해시는 클러스터 확인(genesis)과 같이 받는다 — 지정 RPC 가 딴 클러스터면 여기서 멈춘다.
    let latest = solana::fetch_latest_blockhash(&c, &rpc, chain.genesis_hash).await.map_err(not_sent)?;
    let owner = signer.address();
    let (info, rent) = tokio::join!(
        rpc_call(&c, &rpc, "getAccountInfo", json!([to, {"commitment": "confirmed", "encoding": "base64"}])),
        fetch_rent(&c, &rpc),
    );
    let to_exists = wallet_account_exists(&info.map_err(|e| not_sent(e.to_string()))?)?;
    // 아직 없는 곡선 밖 주소(만들어지기 전의 PDA·토큰 계좌 주소)는 개인키가 없다 — 여기로 간 SOL 은 꺼낼 수 없다.
    if !to_exists && !solana::is_on_curve(&to_key) {
        return Err(not_wallet_msg());
    }

    let (tx, sig) = match token {
        Token::Sol => {
            let balance = rpc_call(&c, &rpc, "getBalance", json!([owner, {"commitment": "confirmed"}]))
                .await
                .map_err(|e| not_sent(e.to_string()))?
                .pointer("/value")
                .and_then(Value::as_u64)
                .ok_or_else(|| not_sent("getBalance".into()))?;
            check_amounts(balance, units, to_exists, &rent)?;
            if read_lock() {
                return Err(lock_msg());
            }
            sign_transfer(&signer, &to_key, units, &latest.blockhash).map_err(self_check_failed)?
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
            // 받는 쪽 USDC 계좌가 이상하면(남의 민트·동결 등) 우리 송금이 들어갈 수 없다 — 체인에 내서 실패시키지 않는다.
            let ata_exists = ata.map_err(|e| {
                let e = redact_urls(&e);
                tf!(
                    "받는 쪽 USDC 계좌를 확인하지 못해 보내지 않았습니다 ({e})",
                    "Couldn't check the recipient's USDC account, so nothing was sent ({e})"
                )
            })?;
            check_usdc_amounts(mine.lamports, mine.usdc_units, units, ata_exists, chain.usdc_decimals, &rent)?;
            if read_lock() {
                return Err(lock_msg());
            }
            let mint = parse_pubkey(chain.usdc_mint).expect("상수");
            sign_usdc_transfer(&signer, &to_key, &mint, chain.usdc_decimals, units, &latest.blockhash).map_err(self_check_failed)?
        }
    };
    let signature = bs58::encode(sig).into_string();

    // 🔴 먼저 적는다 — 못 적으면 보내지 않는다(기록 없는 송금은 «나갔나» 를 다시 물을 길이 없다).
    prepend(SolSend {
        ts: now_secs(),
        to: to.clone(),
        token: token.name().into(),
        units,
        signature: signature.clone(),
        status: "sending".into(),
        detail: String::new(),
        valid_until: latest.last_valid_block_height,
        slot: Some(latest.slot),
    })
    .map_err(|in_place| {
        let msg = String::from(ts!(
            "보낸 기록을 저장하지 못해 보내지 않았습니다 — 디스크 공간을 확인하십시오.",
            "Couldn't save the record, so nothing was sent — check disk space."
        ));
        if in_place {
            update(&signature, "failed", &msg);
        }
        msg
    })?;
    // 기록을 디스크까지 내리는 사이 긴급 잠금이 켜졌으면 내지 않는다.
    if read_lock() {
        update(&signature, "failed", &lock_msg());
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
        // 노드가 «받지 않았다» 가 확실한 오류로 답했다(사전 시뮬레이션·서명 검증 실패, 잘못된 인자) — 안 나감.
        // 그 밖의 JSON-RPC 오류(-32603 내부 오류·게이트웨이 타임아웃 등)는 넘긴 뒤에 났을 수 있다 → 아래 «보내는 중».
        Err(RpcError::Rpc { code, message }) if surely_rejected(code, &message) => {
            let why = redact_urls(&message);
            update(&signature, "failed", &why);
            return Err(tf!(
                "네트워크가 송금을 받지 않았습니다. 아무것도 나가지 않았습니다 ({why})",
                "The network refused the transfer. Nothing was sent ({why})"
            ));
        }
        // 응답이 끊겼거나 애매한 오류 — 들어갔을 수 있다. «보내는 중» 으로 두고 아래에서 체인에 물어본다.
        Err(_) => {}
    }
    // 25초까지 기다려 본다(RPC 가 느려도 전체 상한). 못 보면 «보내는 중» 으로 두고 화면이 나중에 다시 확인한다.
    let poll = async {
        for _ in 0..14 {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            if let Ok(Some(ok)) = signature_status(&c, &rpc, &signature).await {
                return Some(ok);
            }
        }
        None
    };
    if let Ok(Some(ok)) = tokio::time::timeout(std::time::Duration::from_secs(25), poll).await {
        let status = if ok { "confirmed" } else { "failed" };
        update(&signature, status, "");
        return Ok(SolSendResult { signature, status: status.into() });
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
            fetch_rent(&c, &rpc),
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
        Ok(UsdcQuote { ata_exists, sol_need: usdc_sol_need(ata_exists, &rent), rent_exempt_min: rent.sys })
    })
    .await
}

/// 노드가 트랜잭션을 **받지 않았다** 가 확실한 JSON-RPC 오류 코드.
/// -32002 사전 시뮬레이션 실패 · -32003 서명 검증 실패 · -32602 잘못된 인자 · -32600 잘못된 요청.
/// 단 «이미 처리됨»(게이트웨이가 같은 tx 를 다시 보내 두 번째 preflight 가 받은 답)은 나간 것이라 빼고 체인에 묻는다.
fn surely_rejected(code: i64, message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    if m.contains("alreadyprocessed") || m.contains("already been processed") {
        return false;
    }
    matches!(code, -32002 | -32003 | -32602 | -32600)
}

static SEND_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn has_pending() -> bool {
    get_sends().iter().any(|r| r.status == "sending")
}

/// 최근 보낸 기록 — 화면용. 못 읽으면 빈 목록.
#[tauri::command]
pub(crate) fn get_sends() -> Vec<SolSend> {
    path().and_then(|p| read_at(&p)).unwrap_or_default()
}

/// «보내는 중» 기록의 결말을 체인에 묻는다. 서명이 있으면 그 결과, 없으면 마지막 유효 높이가 finalized 된 뒤에만 «만료».
/// 바뀐 게 있으면 true.
#[tauri::command]
pub(crate) async fn check_sends() -> bool {
    with_pinned_chain(active_chain().chain_id, with_pinned_account(active_account_index(), check_inner())).await
}

async fn check_inner() -> bool {
    // «결말 모름» 도 계속 물어본다 — 체인에서 찾으면 확정한다(만료로는 내리지 않는다).
    let pending: Vec<SolSend> = get_sends().into_iter().filter(|r| r.status == "sending" || r.status == "unknown").collect();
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
    // RPC 가 기록을 어디부터 갖고 있나. 덮지 못하면(또는 모르면) «만료 · 안 나감» 대신 «결말 모름» 으로 —
    // «안 나감» 이라고 거짓말하면 사람이 다시 보내 이중 송금이 되고, «보내는 중» 으로 두면 새 송금이 영영 막힌다.
    let min_ledger = rpc_call(&c, &rpc, "minimumLedgerSlot", json!([])).await.ok().and_then(|v| v.as_u64());
    let mut changed = false;
    for r in pending {
        match signature_status(&c, &rpc, &r.signature).await {
            Ok(Some(ok)) => {
                update(&r.signature, if ok { "confirmed" } else { "failed" }, "");
                changed = true;
            }
            Ok(None) if r.status == "sending" && finalized > r.valid_until.saturating_add(EXPIRY_MARGIN) => {
                update(&r.signature, if ledger_covers(min_ledger, r.slot) { "expired" } else { "unknown" }, "");
                changed = true;
            }
            _ => {}
        }
    }
    changed
}

/// «체인에 없음» 을 믿어도 되나 — RPC 의 가장 오래된 슬롯이 송금 슬롯 이하일 때만. 옛 기록(None)은 예전 판정을 따른다.
/// 한계: 로드밸런서 뒤 RPC 는 두 질문을 다른 노드가 답할 수 있다 — 그 경우까지는 못 막는다.
fn ledger_covers(min_ledger: Option<u64>, slot: Option<u64>) -> bool {
    match slot {
        None => true,
        Some(s) => s > 0 && min_ledger.is_some_and(|m| m <= s),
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
