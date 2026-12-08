// 단위 문자열과 JSON-RPC — 잔액·블록해시·토큰 계정 존재 확인.

use super::*;
use serde_json::{json, Value};

// ── 단위 ─────────────────────────────────────────────────────────────────────────────────

/// 정수 base unit → 십진 문자열, 소수 자리를 `decimals` 만큼 채운다(`1500000`, 6 → `"1.500000"`).
/// alloy `format_units` 와 같은 모양 — 화면·MCP 가 이 모양을 다듬는다.
pub fn format_units(raw: u64, decimals: u8) -> String {
    if decimals == 0 {
        return raw.to_string();
    }
    let d = decimals as u32;
    let base = 10u128.pow(d);
    let raw = raw as u128;
    format!("{}.{:0width$}", raw / base, raw % base, width = d as usize)
}

// ── JSON-RPC ──────────────────────────────────────────────────────────────────────────────

/// RPC 한 번의 실패. 문구는 영어 원문 그대로(RPC 가 준 것) — 사람용 문장은 각 크레이트가 감싼다.
/// 🔴 `Http` 의 문자열엔 URL(지정 RPC 의 API 키 포함 가능)이 들어 있을 수 있다 → 내보내기 전에 `redact_urls`.
#[derive(Debug)]
pub enum RpcError {
    Http(String),
    Rpc { code: i64, message: String },
    Shape(String),
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RpcError::Http(e) => write!(f, "{e}"),
            RpcError::Rpc { code, message } => write!(f, "RPC {code}: {message}"),
            RpcError::Shape(e) => write!(f, "unexpected RPC response: {e}"),
        }
    }
}

/// JSON-RPC 2.0 호출 하나 → `result`.
pub async fn rpc_call(
    client: &reqwest::Client,
    url: &str,
    method: &str,
    params: Value,
) -> Result<Value, RpcError> {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let resp = client
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|e| RpcError::Http(e.to_string()))?;
    let status = resp.status();
    let v: Value = resp
        .json()
        .await
        .map_err(|e| RpcError::Http(format!("HTTP {status}: {e}")))?;
    if !status.is_success() {
        return Err(RpcError::Http(format!("HTTP {status}")));
    }
    parse_rpc_response(v)
}

/// 응답 본문 → `result` 또는 오류 (순수 — 테스트가 직접 부른다).
/// JSON-RPC `error` 객체에 정수 `code` 와 비어 있지 않은 문자열 `message` 가 모두 있어야 `RpcError::Rpc` 로 인정한다 —
/// 깨진 게이트웨이 응답이 `surely_rejected` 로 둔갑해 "아무것도 안 나감"으로 오판되는 것을 막는다.
pub(super) fn parse_rpc_response(mut v: Value) -> Result<Value, RpcError> {
    if let Some(err) = v.get("error") {
        let Some(obj) = err.as_object() else {
            return Err(RpcError::Shape("malformed error object".into()));
        };
        let Some(code) = obj.get("code").and_then(Value::as_i64) else {
            return Err(RpcError::Shape("missing error code".into()));
        };
        let Some(message) = obj
            .get("message")
            .and_then(Value::as_str)
            .filter(|m| !m.trim().is_empty())
        else {
            return Err(RpcError::Shape("missing error message".into()));
        };
        return Err(RpcError::Rpc {
            code,
            message: message.to_string(),
        });
    }
    match v.get_mut("result") {
        Some(r) => Ok(r.take()),
        None => Err(RpcError::Shape("no result".into())),
    }
}

/// `getBalance` 결과(`{context, value}`) → lamports.
pub(super) fn lamports_from(result: &Value) -> Result<u64, RpcError> {
    result
        .get("value")
        .and_then(Value::as_u64)
        .ok_or_else(|| RpcError::Shape("getBalance value".into()))
}

/// ATA 의 `getAccountInfo`(jsonParsed) 결과 → 토큰 base unit.
///
/// - `value: null` = 계정이 아직 없다 = **0**.
/// - 있으면 **그 계정이 정말 이 지갑·이 민트·기존 토큰 프로그램 것인지** 본다. ATA 주소는 셋에서
///   파생되니 정상이면 늘 맞는다 — 안 맞으면 RPC 가 엉뚱한 답을 준 것이라 0 으로 덮지 않고 오류로 낸다.
/// - decimals 가 기대값과 다르면 오류(금액이 10^n 배 어긋난 화면보다 「못 읽음」이 낫다).
///
/// `getTokenAccountBalance` 를 쓰지 않은 이유: 계정이 없으면 오류(-32602 "could not find account")로 답해
/// 「없음」과 「진짜 오류」를 문구 매칭으로 갈라야 한다. 여기는 null 하나로 갈린다.
/// `getAccountInfo` 의 `value` 객체(또는 `getMultipleAccounts` 의 원소 하나) → 토큰 base unit.
fn token_units_from_value(
    value: &Value,
    owner: &str,
    mint: &str,
    decimals: u8,
    expected_program: &str,
) -> Result<u64, RpcError> {
    if value.is_null() {
        return Ok(0);
    }
    if value.get("owner").and_then(Value::as_str) != Some(expected_program) {
        return Err(RpcError::Shape("token account program mismatch".into()));
    }
    let info = value
        .pointer("/data/parsed/info")
        .ok_or_else(|| RpcError::Shape("token account is not jsonParsed".into()))?;
    if info.get("mint").and_then(Value::as_str) != Some(mint) {
        return Err(RpcError::Shape("token account mint mismatch".into()));
    }
    if info.get("owner").and_then(Value::as_str) != Some(owner) {
        return Err(RpcError::Shape("token account owner mismatch".into()));
    }
    let amt = info
        .get("tokenAmount")
        .ok_or_else(|| RpcError::Shape("tokenAmount".into()))?;
    if amt.get("decimals").and_then(Value::as_u64) != Some(decimals as u64) {
        return Err(RpcError::Shape("token decimals mismatch".into()));
    }
    amt.get("amount")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| RpcError::Shape("tokenAmount.amount".into()))
}

pub(super) fn token_units_from(
    result: &Value,
    owner: &str,
    mint: &str,
    decimals: u8,
) -> Result<u64, RpcError> {
    let value = result
        .get("value")
        .ok_or_else(|| RpcError::Shape("getAccountInfo value".into()))?;
    token_units_from_value(value, owner, mint, decimals, TOKEN_PROGRAM_ID)
}

/// 한 클러스터의 잔액 조회에 필요한 값 (두 크레이트의 체인 설정에서 채운다).
pub struct BalanceQuery<'a> {
    pub rpc_url: &'a str,
    pub owner: &'a str,
    pub usdc_mint: &'a str,
    pub usdc_decimals: u8,
    pub genesis_hash: &'a str,
}

/// 잔액 원시값 (lamports · USDC base unit).
#[derive(Debug, PartialEq)]
pub struct RawBalances {
    pub lamports: u64,
    pub usdc_units: u64,
}

/// 잔액 조회 실패의 갈래 — 각 크레이트가 갈래마다 사람 말로 바꾼다.
#[derive(Debug)]
pub enum BalanceError {
    /// 주소가 base58 32바이트가 아니다.
    BadAddress,
    /// 지정 RPC 가 다른 클러스터다 (`getGenesisHash` 가 다름). 값은 RPC 가 준 해시.
    WrongCluster(String),
    Genesis(RpcError),
    Sol(RpcError),
    Usdc(RpcError),
}

/// SOL + USDC 잔액. 세 호출(클러스터 확인 · SOL · USDC ATA)을 **동시에** 보낸다.
///
/// 🔴 클러스터 확인을 빼지 않는다 — 데브넷을 고르고 메인넷 RPC 를 적으면 조회가 「성공」하며 남의 클러스터 잔액을
/// 이 클러스터 것으로 보인다.
pub async fn fetch_balances(
    client: &reqwest::Client,
    q: &BalanceQuery<'_>,
) -> Result<RawBalances, BalanceError> {
    if parse_pubkey(q.owner).is_none() {
        return Err(BalanceError::BadAddress);
    }
    let ata = associated_token_address(q.owner, q.usdc_mint).ok_or(BalanceError::BadAddress)?;
    let cfg = json!({"commitment": COMMITMENT});
    let (genesis, sol, usdc) = tokio::join!(
        rpc_call(client, q.rpc_url, "getGenesisHash", json!([])),
        rpc_call(client, q.rpc_url, "getBalance", json!([q.owner, cfg])),
        rpc_call(
            client,
            q.rpc_url,
            "getAccountInfo",
            json!([ata, {"commitment": COMMITMENT, "encoding": "jsonParsed"}]),
        ),
    );
    let genesis = genesis.map_err(BalanceError::Genesis)?;
    let got = genesis
        .as_str()
        .ok_or_else(|| BalanceError::Genesis(RpcError::Shape("genesis hash".into())))?;
    if got != q.genesis_hash {
        return Err(BalanceError::WrongCluster(got.to_string()));
    }
    let lamports = sol.and_then(|v| lamports_from(&v)).map_err(BalanceError::Sol)?;
    let usdc_units = usdc
        .and_then(|v| token_units_from(&v, q.owner, q.usdc_mint, q.usdc_decimals))
        .map_err(BalanceError::Usdc)?;
    Ok(RawBalances {
        lamports,
        usdc_units,
    })
}

/// 결제 트랜잭션에 넣을 최신 블록해시와 그 마지막 유효 블록 높이.
#[derive(Debug, Clone, PartialEq)]
pub struct LatestBlockhash {
    pub blockhash: [u8; 32],
    pub last_valid_block_height: u64,
    /// 응답의 `context.slot` — 정산 확정이 내 계정 서명 목록을 **이 컴퓨터 시계 대신 체인 기준**으로 끊는 데 쓴다.
    /// 없으면 0(그때 확인은 목록을 끝까지 봐야만 「없음」 을 말한다).
    pub slot: u64,
}

/// `getLatestBlockhash` — 클러스터 확인(`getGenesisHash`)과 **동시에** 보낸다. 다른 클러스터의 블록해시로 서명하면
/// 정산이 실패할 뿐 돈은 안 나가지만, 지정 RPC 가 딴 클러스터인 걸 결제 순간에 정직하게 말하려고 같이 본다.
/// 오류 문자열엔 URL 이 들어 있을 수 있다 — 내보내기 전에 `redact_urls`.
pub async fn fetch_latest_blockhash(
    client: &reqwest::Client,
    rpc_url: &str,
    genesis_hash: &str,
) -> Result<LatestBlockhash, String> {
    let (genesis, latest) = tokio::join!(
        rpc_call(client, rpc_url, "getGenesisHash", json!([])),
        rpc_call(client, rpc_url, "getLatestBlockhash", json!([{"commitment": COMMITMENT}])),
    );
    let genesis = genesis.map_err(|e| e.to_string())?;
    if genesis.as_str() != Some(genesis_hash) {
        return Err(format!(
            "RPC is on a different cluster ({})",
            genesis.as_str().and_then(cluster_name_of).unwrap_or("unknown")
        ));
    }
    latest_blockhash_from(&latest.map_err(|e| e.to_string())?)
}

/// `getLatestBlockhash` 결과 → 값 (순수 — 테스트가 직접 부른다).
pub(super) fn latest_blockhash_from(v: &Value) -> Result<LatestBlockhash, String> {
    let val = v.get("value").ok_or("getLatestBlockhash: no value")?;
    let blockhash = val
        .get("blockhash")
        .and_then(Value::as_str)
        .and_then(parse_pubkey)
        .ok_or("getLatestBlockhash: bad blockhash")?;
    let last_valid_block_height = val
        .get("lastValidBlockHeight")
        .and_then(Value::as_u64)
        .ok_or("getLatestBlockhash: bad lastValidBlockHeight")?;
    let slot = v.pointer("/context/slot").and_then(Value::as_u64).unwrap_or(0);
    Ok(LatestBlockhash { blockhash, last_valid_block_height, slot })
}

/// 받는 쪽(`owner`)의 `mint` 토큰 계정(ATA)이 체인에 있나.
/// 없으면 TransferChecked 가 실패해 정산이 안 될 결제를 사람 앞에 띄우는 셈이다. 있는데 모양이 이상하면(남의 민트·
/// Token-2022·decimals 다름) 오류 — 우리가 만들 송금이 그 계정에 들어갈 수 없다. 클러스터 확인을 같이 한다.
// MCP(판매자 계좌 확인)와 GUI(USDC 보내기의 받는 쪽 계좌 확인)가 같이 쓴다.
pub async fn token_account_exists(
    client: &reqwest::Client,
    rpc_url: &str,
    genesis_hash: &str,
    owner: &str,
    mint: &str,
    decimals: u8,
) -> Result<bool, String> {
    token_account_exists_for_program(
        client,
        rpc_url,
        genesis_hash,
        owner,
        mint,
        decimals,
        TOKEN_PROGRAM_ID,
    )
    .await
}

/// `getAccountInfo` 의 `value` → 받는 쪽 토큰 계정 존재·수신 가능 여부 (순수 — 테스트용).
pub fn parse_token_account_exists(
    value: &Value,
    owner: &str,
    mint: &str,
    decimals: u8,
    token_program: &str,
) -> Result<bool, String> {
    if value.is_null() {
        return Ok(false);
    }
    token_units_from_value(value, owner, mint, decimals, token_program)
        .map_err(|e| e.to_string())?;
    match value.pointer("/data/parsed/info/state").and_then(Value::as_str) {
        Some("initialized") => {}
        Some(s) => return Err(format!("token account is {s}")),
        None => return Err("token account state missing".into()),
    }
    if token_program == TOKEN_2022_PROGRAM_ID {
        let acct_space = value
            .get("space")
            .and_then(Value::as_u64)
            .or_else(|| value.pointer("/data/space").and_then(Value::as_u64));
        match value.pointer("/data/parsed/info/extensions") {
            None | Some(Value::Null) => {
                if acct_space != Some(165) {
                    return Err("unparsed destination Token-2022 extensions".into());
                }
            }
            Some(v) => {
                let Some(exts) = v.as_array() else {
                    return Err("malformed destination Token-2022 extensions".into());
                };
                if exts.is_empty() && acct_space != Some(165) {
                    return Err("unparsed destination Token-2022 extensions".into());
                }
                for ext in exts {
                    let Some(name) = ext.get("extension").and_then(Value::as_str) else {
                        return Err("unknown destination Token-2022 extension".into());
                    };
                    match name {
                        "immutableOwner"
                        | "transferFeeAmount"
                        | "transferHookAccount"
                        | "pausableAccount"
                        | "cpiGuard"
                        | "defaultAccountState" => {}
                        "memoTransfer" => {
                            if ext.pointer("/state/requireIncomingTransferMemos") != Some(&Value::Bool(false)) {
                                return Err("recipient token account requires incoming transfer memos".into());
                            }
                        }
                        other => return Err(format!("unsupported destination Token-2022 extension: {other}")),
                    }
                }
            }
        }
    }
    Ok(true)
}

/// 지정 토큰 프로그램(SPL Token 또는 Token-2022) 기준 받는 쪽(`owner`)의 `mint` ATA 존재·초기화 여부를 확인한다.
pub async fn token_account_exists_for_program(
    client: &reqwest::Client,
    rpc_url: &str,
    genesis_hash: &str,
    owner: &str,
    mint: &str,
    decimals: u8,
    token_program: &str,
) -> Result<bool, String> {
    if token_program != TOKEN_PROGRAM_ID && token_program != TOKEN_2022_PROGRAM_ID {
        return Err("unsupported token program".into());
    }
    let ata = associated_token_address_for_program(owner, mint, token_program)
        .ok_or("bad address")?;
    let (genesis, info) = tokio::join!(
        rpc_call(client, rpc_url, "getGenesisHash", json!([])),
        rpc_call(
            client,
            rpc_url,
            "getAccountInfo",
            json!([ata, {"commitment": COMMITMENT, "encoding": "jsonParsed"}]),
        ),
    );
    let genesis = genesis.map_err(|e| e.to_string())?;
    if genesis.as_str() != Some(genesis_hash) {
        return Err("RPC is on a different cluster".into());
    }
    let info = info.map_err(|e| e.to_string())?;
    let value = info
        .get("value")
        .ok_or_else(|| "getAccountInfo value missing".to_string())?;
    parse_token_account_exists(value, owner, mint, decimals, token_program)
}
