// 홈 «토큰 목록» 사용자 추가 토큰 — 체인별 저장(`~/.budu/tokens(-체인번호).json`) + 잔액 일괄 조회.
//
// 기본 토큰(SOL · USDC)은 늘 표시되므로 여기 저장하지 않는다.
// 사용자가 추가한 SPL / Token-2022 토큰만 체인별로 보관하며, 추가 시 온체인에서 실제 민트인지·
// decimals 와 토큰 프로그램(SPL Token vs Token-2022)을 확인한 뒤 저장한다.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::balance::describe;
use crate::chain::{active_chain, chain_file, with_pinned_chain};
use crate::i18n::{tf, ts};
use crate::settings::{effective_rpc, redact_urls};
use crate::solana::{self, TokenSpec, TOKEN_2022_PROGRAM_ID, TOKEN_PROGRAM_ID};
use crate::store::{budu_dir, write_json};

const MAX_TOKENS: usize = 50;
const SYMBOL_MAX: usize = 16;
const NAME_MAX: usize = 40;

fn default_token_program() -> String {
    TOKEN_PROGRAM_ID.to_string()
}

/// 사용자가 추가한 토큰 한 건.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct CustomToken {
    pub(crate) mint: String,
    pub(crate) symbol: String,
    pub(crate) name: String,
    pub(crate) decimals: u8,
    #[serde(default = "default_token_program")]
    pub(crate) program: String,
}

/// 홈 화면에 내려주는 추가 토큰 잔액 한 줄.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct TokenBalance {
    pub(crate) mint: String,
    pub(crate) symbol: String,
    pub(crate) name: String,
    pub(crate) decimals: u8,
    pub(crate) balance: String,
    pub(crate) raw: String,
    pub(crate) program: String,
}

fn tokens_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(chain_file("tokens.json")))
}

fn read_tokens_at(path: &PathBuf) -> Vec<CustomToken> {
    let Ok(s) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(list) = serde_json::from_str::<Vec<CustomToken>>(&s) else {
        return Vec::new();
    };
    list.into_iter()
        .filter(|t| {
            solana::parse_pubkey(&t.mint).is_some()
                && !t.symbol.trim().is_empty()
                && t.decimals <= 18
                && (t.program == TOKEN_PROGRAM_ID || t.program == TOKEN_2022_PROGRAM_ID)
        })
        .take(MAX_TOKENS)
        .collect()
}

fn validate_add_input(
    mint: &str,
    symbol: &str,
    name: &str,
    usdc_mint: &str,
    existing: &[CustomToken],
) -> Result<(String, String, String), String> {
    let mint = mint.trim();
    if solana::parse_pubkey(mint).is_none() {
        return Err(ts!(
            "올바른 솔라나 토큰 주소(mint)가 아닙니다",
            "That isn't a valid Solana token mint address"
        )
        .into());
    }
    if mint == usdc_mint {
        return Err(ts!(
            "USDC 는 기본으로 표시됩니다",
            "USDC is already shown by default"
        )
        .into());
    }
    if existing.iter().any(|t| t.mint == mint) {
        return Err(ts!(
            "이미 목록에 있는 토큰입니다",
            "That token is already in your list"
        )
        .into());
    }
    if existing.len() >= MAX_TOKENS {
        return Err(tf!(
            "토큰은 네트워크당 최대 {MAX_TOKENS}개까지 추가할 수 있습니다",
            "You can add up to {MAX_TOKENS} tokens per network"
        ));
    }
    let sym = symbol.trim();
    if sym.is_empty() || sym.chars().count() > SYMBOL_MAX {
        return Err(tf!(
            "토큰 기호(심볼)를 1~{SYMBOL_MAX}자로 적어 주십시오",
            "Enter a token symbol (1–{SYMBOL_MAX} characters)"
        ));
    }
    let nm = name.trim();
    if nm.chars().count() > NAME_MAX {
        return Err(tf!(
            "토큰 이름은 {NAME_MAX}자까지 적을 수 있습니다",
            "Token name can be up to {NAME_MAX} characters"
        ));
    }
    let final_name = if nm.is_empty() { sym.to_string() } else { nm.to_string() };
    Ok((mint.to_string(), sym.to_string(), final_name))
}

/// 활성 체인의 사용자 추가 토큰 목록을 읽는다.
#[tauri::command]
pub(crate) fn get_custom_tokens() -> Vec<CustomToken> {
    tokens_path()
        .map(|p| read_tokens_at(&p))
        .unwrap_or_default()
}

/// 새 SPL / Token-2022 토큰을 온체인 검증 후 활성 체인 목록에 추가한다.
#[tauri::command]
pub(crate) async fn add_custom_token(
    mint: String,
    symbol: String,
    name: String,
    expected_chain_id: Option<u64>,
) -> Result<Vec<CustomToken>, String> {
    let chain_id = active_chain().chain_id;
    if let Some(exp) = expected_chain_id {
        if exp != chain_id {
            return Err(ts!(
                "네트워크가 바뀌었습니다. 목록을 다시 확인해 주십시오.",
                "The network changed. Please check the token list again."
            )
            .into());
        }
    }
    with_pinned_chain(chain_id, async move {
        let chain = active_chain();
        let rpc = effective_rpc();
        let path = budu_dir()?.join(crate::policy::chain_file_name(chain_id, "tokens.json"));
        let existing = read_tokens_at(&path);
        let (mint, sym, final_name) =
            validate_add_input(&mint, &symbol, &name, chain.usdc_mint, &existing)?;

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| tf!("HTTP 준비 실패: {e}", "Couldn't set up HTTP: {e}"))?;
        let info = solana::fetch_mint_info(&client, &rpc, chain.genesis_hash, &mint)
            .await
            .map_err(|e| match e {
                solana::BalanceError::Usdc(solana::RpcError::Shape(_)) => ts!(
                    "이 네트워크에서 해당 주소의 SPL 토큰 민트를 찾지 못했습니다 — 주소를 다시 확인해 주십시오",
                    "Couldn't find an SPL token mint at that address on this network — double-check the address"
                )
                .into(),
                solana::BalanceError::Usdc(err) => tf!(
                    "토큰 정보를 읽지 못했습니다: {}",
                    "Couldn't read token info: {}",
                    redact_urls(&err.to_string())
                ),
                other => describe(other, chain.genesis_hash),
            })?;

        let mut list = read_tokens_at(&path);
        if list.iter().any(|t| t.mint == mint) {
            return Ok(list);
        }
        if list.len() >= MAX_TOKENS {
            return Err(tf!(
                "토큰은 네트워크당 최대 {MAX_TOKENS}개까지 추가할 수 있습니다",
                "You can add up to {MAX_TOKENS} tokens per network"
            ));
        }
        list.push(CustomToken {
            mint,
            symbol: sym,
            name: final_name,
            decimals: info.decimals,
            program: info.program,
        });
        write_json(path, &list).map_err(|e| {
            tf!(
                "토큰 목록을 저장하지 못했습니다: {e}",
                "Couldn't save the token list: {e}"
            )
        })?;
        Ok(list)
    })
    .await
}

/// 활성 체인 목록에서 토큰을 뺀다. 기대 체인이 전달되면 현재 활성 체인과 일치할 때만 수정한다.
#[tauri::command]
pub(crate) fn remove_custom_token(
    mint: String,
    expected_chain_id: Option<u64>,
) -> Result<Vec<CustomToken>, String> {
    let chain_id = active_chain().chain_id;
    if let Some(exp) = expected_chain_id {
        if exp != chain_id {
            return Err(ts!(
                "네트워크가 바뀌었습니다. 목록을 다시 확인해 주십시오.",
                "The network changed. Please check the token list again."
            )
            .into());
        }
    }
    let path = budu_dir()?.join(crate::policy::chain_file_name(chain_id, "tokens.json"));
    let target = mint.trim();
    let mut list = read_tokens_at(&path);
    list.retain(|t| t.mint != target);
    write_json(path, &list).map_err(|e| {
        tf!(
            "토큰 목록을 저장하지 못했습니다: {e}",
            "Couldn't save the token list: {e}"
        )
    })?;
    Ok(list)
}

/// 활성 체인에 추가해 둔 토큰들의 잔액을 한 번에 조회한다.
#[tauri::command]
pub(crate) async fn get_token_balances(addr_hex: String) -> Result<Vec<TokenBalance>, String> {
    let chain_id = active_chain().chain_id;
    with_pinned_chain(chain_id, async move {
        let chain = active_chain();
        let tokens = read_tokens_at(&tokens_path()?);
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let rpc = effective_rpc();
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| tf!("HTTP 준비 실패: {e}", "Couldn't set up HTTP: {e}"))?;
        let specs: Vec<TokenSpec<'_>> = tokens
            .iter()
            .map(|t| TokenSpec {
                mint: &t.mint,
                program: &t.program,
                decimals: t.decimals,
            })
            .collect();
        let amounts = solana::fetch_token_balances(
            &client,
            &rpc,
            chain.genesis_hash,
            addr_hex.trim(),
            &specs,
        )
        .await
        .map_err(|e| describe(e, chain.genesis_hash))?;

        Ok(tokens
            .into_iter()
            .zip(amounts)
            .map(|(t, amt)| TokenBalance {
                balance: amt.display,
                raw: amt.raw.to_string(),
                mint: t.mint,
                symbol: t.symbol,
                name: t.name,
                decimals: t.decimals,
                program: t.program,
            })
            .collect())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const USDT_MAINNET: &str = "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB";

    #[test]
    fn validate_add_input_checks_mint_dup_usdc_and_symbol() {
        let existing = vec![CustomToken {
            mint: USDT_MAINNET.into(),
            symbol: "USDT".into(),
            name: "Tether USD".into(),
            decimals: 6,
            program: TOKEN_PROGRAM_ID.into(),
        }];
        assert!(validate_add_input("not-a-pubkey", "FOO", "", solana::USDC_MINT_MAINNET, &[]).is_err());
        assert!(validate_add_input(solana::USDC_MINT_MAINNET, "USDC", "", solana::USDC_MINT_MAINNET, &[]).is_err());
        assert!(validate_add_input(USDT_MAINNET, "USDT", "", solana::USDC_MINT_MAINNET, &existing).is_err());
        assert!(validate_add_input(USDT_MAINNET, "   ", "", solana::USDC_MINT_MAINNET, &[]).is_err());
        let ok = validate_add_input(&format!(" {USDT_MAINNET} "), " USDT ", "", solana::USDC_MINT_MAINNET, &[]).unwrap();
        assert_eq!(ok, (USDT_MAINNET.into(), "USDT".into(), "USDT".into()));
    }
}
