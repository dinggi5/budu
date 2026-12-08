// 지갑 보유 SPL / Token-2022 토큰 계정 조회 — 타 토큰(USDT 등) 선택 송금용.

use super::*;
use serde_json::{json, Value};

/// 지갑이 보유한 개별 SPL / Token-2022 토큰 계정 1건(잔액 > 0, initialized 상태).
#[derive(Debug, Clone, PartialEq)]
pub struct OwnedTokenAccount {
    pub account: String,
    pub mint: String,
    pub program: String,
    pub decimals: u8,
    pub raw: u64,
    pub display: String,
    pub is_ata: bool,
}

/// `getTokenAccountsByOwner` 응답에서 송금 가능한(initialized · 잔액 > 0) 보유 토큰 계정 목록을 추출한다(순수 — 테스트용).
pub fn parse_owned_token_accounts(
    resp: &Value,
    owner: &str,
    expected_program: &str,
) -> Result<Vec<OwnedTokenAccount>, RpcError> {
    let arr = resp
        .get("value")
        .and_then(Value::as_array)
        .ok_or_else(|| RpcError::Shape("getTokenAccountsByOwner value".into()))?;
    let mut out = Vec::new();
    for entry in arr {
        let Some(pubkey) = entry.get("pubkey").and_then(Value::as_str) else {
            continue;
        };
        if parse_pubkey(pubkey).is_none() {
            continue;
        }
        let Some(acct) = entry.get("account") else {
            continue;
        };
        if acct.get("owner").and_then(Value::as_str) != Some(expected_program) {
            continue;
        }
        let Some(info) = acct.pointer("/data/parsed/info") else {
            continue;
        };
        if info.get("owner").and_then(Value::as_str) != Some(owner) {
            continue;
        }
        if info.get("state").and_then(Value::as_str) != Some("initialized") {
            continue;
        }
        let Some(mint) = info.get("mint").and_then(Value::as_str) else {
            continue;
        };
        if parse_pubkey(mint).is_none() {
            continue;
        }
        let Some(amt) = info.get("tokenAmount") else {
            continue;
        };
        let Some(decimals) = amt
            .get("decimals")
            .and_then(Value::as_u64)
            .and_then(|d| u8::try_from(d).ok())
            .filter(|&d| d <= 18)
        else {
            continue;
        };
        let Some(raw) = amt
            .get("amount")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<u64>().ok())
        else {
            continue;
        };
        if raw == 0 {
            continue;
        }
        // 항상 원시 base unit ÷ 10^decimals 로 표시해 입력 금액과 서명 원시 단위 간 배율 불일치를 원천 차단한다.
        let display = format_units(raw, decimals);
        let is_ata = associated_token_address_for_program(owner, mint, expected_program)
            .as_deref()
            == Some(pubkey);
        out.push(OwnedTokenAccount {
            account: pubkey.to_string(),
            mint: mint.to_string(),
            program: expected_program.to_string(),
            decimals,
            raw,
            display,
            is_ata,
        });
    }
    Ok(out)
}

/// 지갑이 보유한 모든 SPL Token + Token-2022 계정(잔액 > 0)을 조회한다.
pub async fn fetch_owned_token_accounts(
    client: &reqwest::Client,
    rpc_url: &str,
    genesis_hash: &str,
    owner: &str,
) -> Result<Vec<OwnedTokenAccount>, BalanceError> {
    if parse_pubkey(owner).is_none() {
        return Err(BalanceError::BadAddress);
    }
    let owner_trim = owner.trim();
    let cfg = json!({"commitment": COMMITMENT, "encoding": "jsonParsed"});
    let (genesis, spl_res, t22_res) = tokio::join!(
        rpc_call(client, rpc_url, "getGenesisHash", json!([])),
        rpc_call(
            client,
            rpc_url,
            "getTokenAccountsByOwner",
            json!([owner_trim, {"programId": TOKEN_PROGRAM_ID}, cfg]),
        ),
        rpc_call(
            client,
            rpc_url,
            "getTokenAccountsByOwner",
            json!([owner_trim, {"programId": TOKEN_2022_PROGRAM_ID}, cfg]),
        ),
    );
    let genesis = genesis.map_err(BalanceError::Genesis)?;
    let got = genesis
        .as_str()
        .ok_or_else(|| BalanceError::Genesis(RpcError::Shape("genesis hash".into())))?;
    if got != genesis_hash {
        return Err(BalanceError::WrongCluster(got.to_string()));
    }
    let mut out = Vec::new();
    let spl_v = spl_res.map_err(BalanceError::Usdc)?;
    out.extend(
        parse_owned_token_accounts(&spl_v, owner_trim, TOKEN_PROGRAM_ID)
            .map_err(BalanceError::Usdc)?,
    );
    let t22_v = t22_res.map_err(BalanceError::Usdc)?;
    out.extend(
        parse_owned_token_accounts(&t22_v, owner_trim, TOKEN_2022_PROGRAM_ID)
            .map_err(BalanceError::Usdc)?,
    );
    Ok(out)
}

/// 지갑이 보유한 특정 민트의 송금 가능 계정(initialized · 잔액 > 0)을 조회한다.
pub async fn fetch_owned_accounts_for_mint(
    client: &reqwest::Client,
    rpc_url: &str,
    genesis_hash: &str,
    owner: &str,
    mint: &str,
    expected_program: &str,
) -> Result<Vec<OwnedTokenAccount>, BalanceError> {
    if parse_pubkey(owner).is_none() || parse_pubkey(mint).is_none() {
        return Err(BalanceError::BadAddress);
    }
    let owner_trim = owner.trim();
    let cfg = json!({"commitment": COMMITMENT, "encoding": "jsonParsed"});
    let (genesis, res) = tokio::join!(
        rpc_call(client, rpc_url, "getGenesisHash", json!([])),
        rpc_call(
            client,
            rpc_url,
            "getTokenAccountsByOwner",
            json!([owner_trim, {"mint": mint.trim()}, cfg]),
        ),
    );
    let genesis = genesis.map_err(BalanceError::Genesis)?;
    let got = genesis
        .as_str()
        .ok_or_else(|| BalanceError::Genesis(RpcError::Shape("genesis hash".into())))?;
    if got != genesis_hash {
        return Err(BalanceError::WrongCluster(got.to_string()));
    }
    let v = res.map_err(BalanceError::Usdc)?;
    parse_owned_token_accounts(&v, owner_trim, expected_program).map_err(BalanceError::Usdc)
}
