// 민트 정보와 여러 토큰 잔액 — 토큰 추가·토큰 목록용.

use super::*;
use serde_json::{json, Value};

/// 온체인 민트 정보 (토큰 추가 시 실제 SPL / Token-2022 민트인지 검증하고 decimals·프로그램·확장 송금 가능 여부를 읽는다).
#[derive(Debug, Clone, PartialEq)]
pub struct MintInfo {
    pub decimals: u8,
    pub program: String,
    /// 새 ATA 생성 시 온체인에 할당되는 정확한 바이트 크기(SPL Token = 165, Token-2022 = 170 + 필수 계정 확장).
    pub ata_space: u64,
    /// 일반 TransferChecked 로 안전 송금이 불가능한 Token-2022 확장 사유(None 이면 안전 송금 가능).
    pub unsupported_send_reason: Option<String>,
}

/// Token-2022 민트 확장을 검사해 (정확한 ATA 할당 크기, 송금 불가 사유)를 계산한다.
/// 알 수 없는 확장이나 Agave 가 TLV 해석을 생략한 확장 민트(space != 82)는 fail-closed 로 송금을 차단한다.
fn analyze_token2022_mint_extensions(value: &Value) -> (u64, Option<String>) {
    // Token-2022 ATA 기본 크기: Account(165) + AccountType(1) + ImmutableOwner TLV(4) = 170.
    let mut ata_space = 170u64;
    let mint_space = value
        .get("space")
        .and_then(Value::as_u64)
        .or_else(|| value.pointer("/data/space").and_then(Value::as_u64));
    let exts_val = value.pointer("/data/parsed/info/extensions");
    let exts = match exts_val {
        None | Some(Value::Null) => {
            if mint_space != Some(82) {
                return (ata_space, Some("unparsed Token-2022 mint extensions".into()));
            }
            return (ata_space, None);
        }
        Some(v) => match v.as_array() {
            Some(arr) if arr.is_empty() => {
                if mint_space != Some(82) {
                    return (ata_space, Some("unparsed Token-2022 mint extensions".into()));
                }
                return (ata_space, None);
            }
            Some(arr) => arr,
            None => return (ata_space, Some("malformed Token-2022 extensions".into())),
        },
    };
    let mut unsupported: Option<String> = None;
    for ext in exts {
        let Some(name) = ext.get("extension").and_then(Value::as_str) else {
            unsupported.get_or_insert_with(|| "unknown Token-2022 extension".into());
            continue;
        };
        let state = ext.get("state");
        match name {
            "mintCloseAuthority"
            | "permanentDelegate"
            | "metadataPointer"
            | "tokenMetadata"
            | "groupPointer"
            | "tokenGroup"
            | "groupMemberPointer"
            | "tokenGroupMember" => {}
            "defaultAccountState" => {
                if state.and_then(|s| s.get("accountState")).and_then(Value::as_str) != Some("initialized") {
                    unsupported.get_or_insert_with(|| "defaultAccountState (frozen)".into());
                }
            }
            "pausable" | "pausableConfig" => {
                // Pausable 민트의 새 ATA 에는 PausableAccount(TLV 헤더 4바이트, 페이로드 0)가 필수 할당된다.
                ata_space += 4;
                if state.and_then(|s| s.get("paused")).and_then(Value::as_bool) != Some(false) {
                    unsupported.get_or_insert_with(|| "pausable (paused)".into());
                }
            }
            "transferFeeConfig" => {
                // 수수료가 0 bps 여도 ATA 프로그램은 TransferFeeAmount(TLV 4 + u64 8 = 12바이트)를 할당한다.
                ata_space += 12;
                let older_bps = state
                    .and_then(|s| s.pointer("/olderTransferFee/transferFeeBasisPoints"))
                    .and_then(Value::as_u64);
                let newer_bps = state
                    .and_then(|s| s.pointer("/newerTransferFee/transferFeeBasisPoints"))
                    .and_then(Value::as_u64);
                if older_bps != Some(0) || newer_bps != Some(0) {
                    unsupported.get_or_insert_with(|| "transferFeeConfig".into());
                }
            }
            "transferHook" => {
                // 훅 프로그램이 비어 있어도 ATA 프로그램은 TransferHookAccount(TLV 4 + bool 1 = 5바이트)를 할당한다.
                ata_space += 5;
                if state.and_then(|s| s.get("programId")) != Some(&Value::Null) {
                    unsupported.get_or_insert_with(|| "transferHook".into());
                }
            }
            "scaledUiAmount" | "scaledUiAmountConfig" => {
                unsupported.get_or_insert_with(|| "scaledUiAmount".into());
            }
            "interestBearingConfig" => {
                unsupported.get_or_insert_with(|| "interestBearingConfig".into());
            }
            "nonTransferable" => {
                unsupported.get_or_insert_with(|| "nonTransferable".into());
            }
            "confidentialTransferMint" | "confidentialTransferFeeConfig" | "confidentialMintBurn" => {
                unsupported.get_or_insert_with(|| name.to_string());
            }
            other => {
                unsupported.get_or_insert_with(|| other.to_string());
            }
        }
    }
    (ata_space, unsupported)
}

/// `getAccountInfo`(jsonParsed) 결과 → MintInfo (순수 — 테스트용).
pub fn parse_mint_info(result: &Value) -> Result<MintInfo, RpcError> {
    let value = result
        .get("value")
        .ok_or_else(|| RpcError::Shape("getAccountInfo value".into()))?;
    if value.is_null() {
        return Err(RpcError::Shape("mint account not found".into()));
    }
    let owner = value
        .get("owner")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::Shape("mint owner missing".into()))?;
    if owner != TOKEN_PROGRAM_ID && owner != TOKEN_2022_PROGRAM_ID {
        return Err(RpcError::Shape("account is not an SPL token mint".into()));
    }
    let parsed_type = value.pointer("/data/parsed/type").and_then(Value::as_str);
    if parsed_type != Some("mint") {
        return Err(RpcError::Shape("account is not a mint".into()));
    }
    let decimals = value
        .pointer("/data/parsed/info/decimals")
        .and_then(Value::as_u64)
        .and_then(|d| u8::try_from(d).ok())
        .filter(|&d| d <= 18)
        .ok_or_else(|| RpcError::Shape("mint decimals invalid".into()))?;
    let (ata_space, unsupported_send_reason) = if owner == TOKEN_2022_PROGRAM_ID {
        analyze_token2022_mint_extensions(value)
    } else {
        (165, None)
    };
    Ok(MintInfo {
        decimals,
        program: owner.to_string(),
        ata_space,
        unsupported_send_reason,
    })
}

/// 민트 주소가 활성 클러스터의 실제 SPL / Token-2022 민트인지 확인하고 decimals·프로그램을 읽는다.
pub async fn fetch_mint_info(
    client: &reqwest::Client,
    rpc_url: &str,
    genesis_hash: &str,
    mint: &str,
) -> Result<MintInfo, BalanceError> {
    if parse_pubkey(mint).is_none() {
        return Err(BalanceError::BadAddress);
    }
    let (genesis, info) = tokio::join!(
        rpc_call(client, rpc_url, "getGenesisHash", json!([])),
        rpc_call(
            client,
            rpc_url,
            "getAccountInfo",
            json!([mint.trim(), {"commitment": COMMITMENT, "encoding": "jsonParsed"}]),
        ),
    );
    let genesis = genesis.map_err(BalanceError::Genesis)?;
    let got = genesis
        .as_str()
        .ok_or_else(|| BalanceError::Genesis(RpcError::Shape("genesis hash".into())))?;
    if got != genesis_hash {
        return Err(BalanceError::WrongCluster(got.to_string()));
    }
    let info = info.map_err(BalanceError::Usdc)?;
    parse_mint_info(&info).map_err(BalanceError::Usdc)
}

/// 추가 토큰 하나의 잔액 조회 사양.
pub struct TokenSpec<'a> {
    pub mint: &'a str,
    pub program: &'a str,
    pub decimals: u8,
}

/// 추가 토큰 하나의 잔액 조회 결과(원시 합계 + 표시 문자열).
#[derive(Debug, Clone, PartialEq)]
pub struct TokenBalanceAmount {
    pub raw: u128,
    pub display: String,
}

/// `getTokenAccountsByOwner` 응답에서 지갑 소유 토큰 계정들을 민트별로 합산한다(순수 — 테스트용).
/// 같은 민트의 보조 계정이 여러 개여도 모두 합산하며, Token-2022 의 `ScaledUiAmount` 처럼
/// RPC 가 별도 `uiAmountString` 을 계산해 주는 단일 계정은 그 표시값을 우선 사용한다.
pub(super) fn collect_owner_token_balances(
    resp: &Value,
    owner: &str,
    program: &str,
    by_mint: &mut std::collections::HashMap<String, (u128, Option<String>, usize)>,
) -> Result<(), RpcError> {
    let arr = resp
        .get("value")
        .and_then(Value::as_array)
        .ok_or_else(|| RpcError::Shape("getTokenAccountsByOwner value".into()))?;
    for entry in arr {
        let acct = entry
            .get("account")
            .ok_or_else(|| RpcError::Shape("token account missing".into()))?;
        if acct.get("owner").and_then(Value::as_str) != Some(program) {
            continue;
        }
        let Some(info) = acct.pointer("/data/parsed/info") else {
            continue;
        };
        if info.get("owner").and_then(Value::as_str) != Some(owner) {
            continue;
        }
        let Some(mint) = info.get("mint").and_then(Value::as_str) else {
            continue;
        };
        let Some(amt) = info.get("tokenAmount") else {
            continue;
        };
        let Some(raw) = amt
            .get("amount")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<u128>().ok())
        else {
            continue;
        };
        let ui_str = amt
            .get("uiAmountString")
            .and_then(Value::as_str)
            .map(str::to_string);
        let slot = by_mint.entry(mint.to_string()).or_insert((0, None, 0));
        slot.0 = slot.0.saturating_add(raw);
        if raw > 0 {
            slot.1 = if slot.2 == 0 {
                ui_str
            } else {
                match (&slot.1, &ui_str) {
                    (Some(a), Some(b)) => add_decimal_str(a, b),
                    _ => None,
                }
            };
            slot.2 += 1;
        }
    }
    Ok(())
}

/// 음이 아닌 유한 십진 문자열 두 개를 정확히 더한다(Token-2022 `ScaledUiAmount` 복수 계정 합산용).
fn add_decimal_str(a: &str, b: &str) -> Option<String> {
    fn split_dec(s: &str) -> Option<(&str, &str)> {
        let s = s.trim();
        let (i, f) = match s.split_once('.') {
            Some((i, f)) => (i, f),
            None => (s, ""),
        };
        if i.is_empty() || !i.bytes().all(|c| c.is_ascii_digit()) || !f.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        Some((i, f))
    }
    let (ai, af) = split_dec(a)?;
    let (bi, bf) = split_dec(b)?;
    let scale = af.len().max(bf.len());
    if scale > 18 {
        return None;
    }
    let to_u128 = |i: &str, f: &str| -> Option<u128> {
        let mut digits = String::with_capacity(i.len() + scale);
        digits.push_str(i);
        digits.push_str(f);
        for _ in f.len()..scale {
            digits.push('0');
        }
        digits.parse::<u128>().ok()
    };
    let sum = to_u128(ai, af)?.checked_add(to_u128(bi, bf)?)?;
    if scale == 0 {
        return Some(sum.to_string());
    }
    let base = 10u128.pow(scale as u32);
    let frac = format!("{:0width$}", sum % base, width = scale);
    let trimmed = frac.trim_end_matches('0');
    if trimmed.is_empty() {
        Some((sum / base).to_string())
    } else {
        Some(format!("{}.{trimmed}", sum / base))
    }
}

/// 정수 base unit (u128) → 십진 문자열.
pub fn format_units_u128(raw: u128, decimals: u8) -> String {
    if decimals == 0 {
        return raw.to_string();
    }
    let d = decimals as u32;
    let base = 10u128.pow(d);
    format!("{}.{:0width$}", raw / base, raw % base, width = d as usize)
}

/// 여러 SPL / Token-2022 토큰 잔액을 `getTokenAccountsByOwner` 로 조회해 민트별로 합산한다.
/// ATA 외에 보조 토큰 계정에 든 잔액도 누락하지 않으며, 필요한 토큰 프로그램(SPL / Token-2022)만 호출한다.
pub async fn fetch_token_balances(
    client: &reqwest::Client,
    rpc_url: &str,
    genesis_hash: &str,
    owner: &str,
    tokens: &[TokenSpec<'_>],
) -> Result<Vec<TokenBalanceAmount>, BalanceError> {
    if parse_pubkey(owner).is_none() {
        return Err(BalanceError::BadAddress);
    }
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let need_spl = tokens.iter().any(|t| t.program == TOKEN_PROGRAM_ID);
    let need_2022 = tokens.iter().any(|t| t.program == TOKEN_2022_PROGRAM_ID);

    let owner_trim = owner.trim();
    let cfg = json!({"commitment": COMMITMENT, "encoding": "jsonParsed"});
    let spl_fut = async {
        if need_spl {
            Some(
                rpc_call(
                    client,
                    rpc_url,
                    "getTokenAccountsByOwner",
                    json!([owner_trim, {"programId": TOKEN_PROGRAM_ID}, cfg]),
                )
                .await,
            )
        } else {
            None
        }
    };
    let t22_fut = async {
        if need_2022 {
            Some(
                rpc_call(
                    client,
                    rpc_url,
                    "getTokenAccountsByOwner",
                    json!([owner_trim, {"programId": TOKEN_2022_PROGRAM_ID}, cfg]),
                )
                .await,
            )
        } else {
            None
        }
    };

    let (genesis, spl_res, t22_res) = tokio::join!(
        rpc_call(client, rpc_url, "getGenesisHash", json!([])),
        spl_fut,
        t22_fut,
    );
    let genesis = genesis.map_err(BalanceError::Genesis)?;
    let got = genesis
        .as_str()
        .ok_or_else(|| BalanceError::Genesis(RpcError::Shape("genesis hash".into())))?;
    if got != genesis_hash {
        return Err(BalanceError::WrongCluster(got.to_string()));
    }

    let mut by_mint = std::collections::HashMap::new();
    if let Some(res) = spl_res {
        let v = res.map_err(BalanceError::Usdc)?;
        collect_owner_token_balances(&v, owner_trim, TOKEN_PROGRAM_ID, &mut by_mint)
            .map_err(BalanceError::Usdc)?;
    }
    if let Some(res) = t22_res {
        let v = res.map_err(BalanceError::Usdc)?;
        collect_owner_token_balances(&v, owner_trim, TOKEN_2022_PROGRAM_ID, &mut by_mint)
            .map_err(BalanceError::Usdc)?;
    }

    Ok(tokens
        .iter()
        .map(|tok| match by_mint.get(tok.mint) {
            Some((raw, ui_str, _)) => {
                let display = ui_str
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format_units_u128(*raw, tok.decimals));
                TokenBalanceAmount { raw: *raw, display }
            }
            None => TokenBalanceAmount {
                raw: 0,
                display: format_units_u128(0, tok.decimals),
            },
        })
        .collect())
}
