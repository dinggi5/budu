// Squads v4 온체인 조회 — ProgramConfig, Multisig, SpendingLimit, 클러스터 시각, 지출 한도 탐색.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};

use super::protocol::*;
use crate::i18n::{tf, ts};
use crate::settings::redact_urls;
use crate::solana::{self, encode_pubkey, parse_pubkey, rpc_call};

/// 솔라나 SysvarClock 계정 — 온체인 `Clock::get()?.unix_timestamp` 와 같은 시각을 읽는다.
const SYSVAR_CLOCK: &str = "SysvarC1ock11111111111111111111111111111111";

pub(crate) fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .referer(false)
        .build()
        .map_err(|e| e.to_string())
}

pub(crate) async fn assert_cluster(
    c: &reqwest::Client,
    rpc: &str,
    expected_genesis: &str,
) -> Result<(), String> {
    let g = rpc_call(c, rpc, "getGenesisHash", json!([]))
        .await
        .map_err(|e| redact_urls(&e.to_string()))?;
    if g.as_str() != Some(expected_genesis) {
        let got = g
            .as_str()
            .and_then(solana::cluster_name_of)
            .unwrap_or("unknown");
        return Err(tf!(
            "설정한 RPC 가 다른 네트워크({got})에 붙어 있습니다",
            "The configured RPC is on a different cluster ({got})"
        ));
    }
    Ok(())
}

/// 솔라나 온체인 `SysvarClock` 의 `unix_timestamp` (바이트 32..40, i64 LE).
/// 못 읽으면 `None` — 호출자는 보수적으로 저장된 `remaining_amount` 를 유지한다(로컬 시계로 한도를 낙관 복원하지 않는다).
pub(super) async fn fetch_cluster_unix_time(c: &reqwest::Client, rpc: &str) -> Option<i64> {
    let v = rpc_call(
        c,
        rpc,
        "getAccountInfo",
        json!([SYSVAR_CLOCK, {"commitment": "confirmed", "encoding": "base64"}]),
    )
    .await
    .ok()?;
    v.pointer("/value/data/0")
        .and_then(Value::as_str)
        .and_then(|s| B64.decode(s).ok())
        .and_then(|raw| raw.get(32..40)?.try_into().ok().map(i64::from_le_bytes))
        .filter(|&ts| ts > 0)
}

/// `token_account_exists` 래퍼 — RPC 오류 문자열에서 개인 RPC URL/키를 마스킹한다.
pub(crate) async fn token_account_exists_safe(
    c: &reqwest::Client,
    rpc: &str,
    genesis_hash: &str,
    owner: &str,
    mint: &str,
    decimals: u8,
) -> Result<bool, String> {
    solana::token_account_exists(c, rpc, genesis_hash, owner, mint, decimals)
        .await
        .map_err(|e| redact_urls(&e))
}

/// Squads v4 소유 계정의 원시 바이트를 읽는다. 계정이 없거나 소유 프로그램이 다르면 오류.
pub(super) async fn fetch_squads_account_bytes(
    c: &reqwest::Client,
    rpc: &str,
    address: &str,
) -> Result<Vec<u8>, String> {
    let v = rpc_call(
        c,
        rpc,
        "getAccountInfo",
        json!([address, {"commitment": "confirmed", "encoding": "base64"}]),
    )
    .await
    .map_err(|e| redact_urls(&e.to_string()))?;
    let val = v.get("value").ok_or("getAccountInfo: missing value")?;
    if val.is_null() {
        return Err(ts!(
            "체인에서 해당 Squads 계정을 찾지 못했습니다",
            "Couldn't find that Squads account on-chain"
        )
        .into());
    }
    if val.get("owner").and_then(Value::as_str) != Some(SQUADS_V4_PROGRAM_ID) {
        return Err(ts!(
            "Squads v4 프로그램 소유 계정이 아닙니다",
            "That account is not owned by the Squads v4 program"
        )
        .into());
    }
    let b64 = val
        .pointer("/data/0")
        .and_then(Value::as_str)
        .ok_or("getAccountInfo: missing base64 data")?;
    B64.decode(b64).map_err(|_| "base64 decode failed".into())
}

pub(super) async fn fetch_program_config(
    c: &reqwest::Client,
    rpc: &str,
) -> Result<ProgramConfigAccount, String> {
    let (pda, _) = program_config_pda();
    let raw = fetch_squads_account_bytes(c, rpc, &encode_pubkey(&pda)).await?;
    decode_program_config(&raw)
}

pub(super) async fn fetch_multisig(
    c: &reqwest::Client,
    rpc: &str,
    multisig: &str,
) -> Result<MultisigAccount, String> {
    let expected = parse_pubkey(multisig).ok_or("bad multisig address")?;
    let raw = fetch_squads_account_bytes(c, rpc, multisig).await?;
    let ms = decode_multisig(&raw)?;
    let Some((derived, bump)) = multisig_pda(&ms.create_key) else {
        return Err("multisig PDA derivation failed".into());
    };
    if derived != expected || bump != ms.bump {
        return Err(ts!(
            "멀티시그 PDA 검증에 실패했습니다",
            "Multisig PDA verification failed"
        )
        .into());
    }
    Ok(ms)
}

pub(crate) async fn fetch_spending_limit(
    c: &reqwest::Client,
    rpc: &str,
    multisig: &[u8; 32],
    spending_limit: &str,
) -> Result<SpendingLimitAccount, String> {
    let expected = parse_pubkey(spending_limit).ok_or("bad spending_limit address")?;
    let raw = fetch_squads_account_bytes(c, rpc, spending_limit).await?;
    let sl = decode_spending_limit(&raw)?;
    if sl.multisig != *multisig {
        return Err(ts!(
            "이 지출 한도는 선택한 멀티시그에 속하지 않습니다",
            "That spending limit doesn't belong to the selected multisig"
        )
        .into());
    }
    let Some((derived, bump)) = spending_limit_pda(multisig, &sl.create_key) else {
        return Err("spending_limit PDA derivation failed".into());
    };
    if derived != expected || bump != sl.bump {
        return Err(ts!(
            "지출 한도 PDA 검증에 실패했습니다",
            "Spending limit PDA verification failed"
        )
        .into());
    }
    Ok(sl)
}

/// 멀티시그에 등록된 `SpendingLimit` 계정을 `getProgramAccounts` 로 조회한다.
/// 필터링·정렬 전에 자르지 않도록 최대 512건까지 읽어 호출자가 USDC·사용 가능 순으로 정렬한다.
pub(super) async fn discover_spending_limits(
    c: &reqwest::Client,
    rpc: &str,
    multisig: &str,
) -> Result<Vec<(String, SpendingLimitAccount)>, String> {
    let ms_key = parse_pubkey(multisig).ok_or("bad multisig address")?;
    let res = rpc_call(
        c,
        rpc,
        "getProgramAccounts",
        json!([
            SQUADS_V4_PROGRAM_ID,
            {
                "commitment": "confirmed",
                "encoding": "base64",
                "filters": [
                    { "memcmp": { "offset": 0, "bytes": SPENDING_LIMIT_DISC_B58 } },
                    { "memcmp": { "offset": 8, "bytes": multisig } }
                ]
            }
        ]),
    )
    .await
    .map_err(|e| redact_urls(&e.to_string()))?;
    let Some(arr) = res.as_array() else {
        return Err("getProgramAccounts: expected array".into());
    };
    let mut out = Vec::new();
    for item in arr.iter().take(512) {
        let Some(pubkey) = item.get("pubkey").and_then(Value::as_str) else {
            continue;
        };
        let Some(pk_bytes) = parse_pubkey(pubkey) else {
            continue;
        };
        let Some(b64) = item.pointer("/account/data/0").and_then(Value::as_str) else {
            continue;
        };
        let Ok(raw) = B64.decode(b64) else {
            continue;
        };
        let Ok(sl) = decode_spending_limit(&raw) else {
            continue;
        };
        if sl.multisig != ms_key {
            continue;
        }
        if let Some((derived, bump)) = spending_limit_pda(&ms_key, &sl.create_key) {
            if derived == pk_bytes && bump == sl.bump {
                out.push((pubkey.to_string(), sl));
            }
        }
    }
    Ok(out)
}

pub(crate) async fn fetch_rent_for(c: &reqwest::Client, rpc: &str, bytes: u64) -> Result<u64, String> {
    rpc_call(
        c,
        rpc,
        "getMinimumBalanceForRentExemption",
        json!([bytes, {"commitment": "confirmed"}]),
    )
    .await
    .map_err(|e| redact_urls(&e.to_string()))?
    .as_u64()
    .filter(|&v| v > 0)
    .ok_or_else(|| "rent format error".into())
}
