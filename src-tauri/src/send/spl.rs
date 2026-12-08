// 임의 SPL / Token-2022 토큰 조회 · 견적 · 송금 준비.
// USDC·SOL 외 USDT 등 지갑에 입금된 모든 솔라나 토큰이 고립되지 않고 안전하게 출금되도록 지원한다.

use super::*;
use std::collections::HashMap;

/// 메인넷 공식 스테이블코인 민트 → (심볼, 이름). `src/lib/tokens.ts` 와 동일.
const MAINNET_PRESETS: &[(&str, &str, &str)] = &[
    ("Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB", "USDT", "Tether USD"),
    ("2b1kV6DkPAnxd5ixfnxCpjxmKwqjjaYmCZfHsFu24GXo", "PYUSD", "PayPal USD"),
    ("HzwqbKZw8HxMN6bF2yFZNrht3c2iXXzpKcFu7uBEDKtr", "EURC", "Euro Coin"),
    ("2u1tszSeqZ3qBWF3uNGPFc8TzMk2tdiwknnRMWGWjGWH", "USDG", "Global Dollar"),
];

/// 보내기 시트 토큰 선택기에 내려주는 보유 SPL / Token-2022 토큰 1건.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct SendableToken {
    pub(crate) mint: String,
    pub(crate) symbol: String,
    pub(crate) name: String,
    pub(crate) decimals: u8,
    pub(crate) program: String,
    pub(crate) balance: String,
    pub(crate) raw: String,
    pub(crate) official: bool,
}

fn short_mint(mint: &str) -> String {
    let chars: Vec<char> = mint.chars().collect();
    if chars.len() <= 10 {
        return mint.to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

pub(super) fn resolve_token_label(
    chain_id: u64,
    mint: &str,
    program: &str,
    custom: &[crate::tokens::CustomToken],
) -> (String, String, bool) {
    if chain_id == 101 {
        if let Some((_, sym, name)) = MAINNET_PRESETS.iter().find(|(m, _, _)| *m == mint) {
            return ((*sym).to_string(), (*name).to_string(), true);
        }
    }
    if let Some(c) = custom.iter().find(|t| t.mint == mint) {
        return (c.symbol.clone(), c.name.clone(), false);
    }
    let name = if program == solana::TOKEN_2022_PROGRAM_ID {
        "Token-2022"
    } else {
        "SPL Token"
    };
    (short_mint(mint), name.to_string(), false)
}

/// 같은 민트 계정이 여러 개일 때 단일 송금으로 보낼 수 있는 최대 계정 1개를 고른다(동률이면 ATA 우선).
fn pick_best_account(accounts: &[solana::OwnedTokenAccount]) -> Option<&solana::OwnedTokenAccount> {
    accounts
        .iter()
        .max_by(|a, b| a.raw.cmp(&b.raw).then_with(|| a.is_ata.cmp(&b.is_ata)))
}

/// `units` 를 1건 트랜잭션으로 보낼 수 있는 계정을 고른다(충분한 ATA 우선 → 충분한 보조 계정 → 최대 잔액 계정).
pub(super) fn pick_source_for_amount(
    accounts: &[solana::OwnedTokenAccount],
    units: u64,
) -> Option<&solana::OwnedTokenAccount> {
    if let Some(ata) = accounts.iter().find(|a| a.is_ata && a.raw >= units) {
        return Some(ata);
    }
    if let Some(aux) = accounts
        .iter()
        .filter(|a| a.raw >= units)
        .max_by_key(|a| a.raw)
    {
        return Some(aux);
    }
    pick_best_account(accounts)
}

/// Token-2022 확장 계정 크기(space > 165)를 반영한 ATA rent 실측.
pub(super) async fn rent_for_ata_space(
    c: &reqwest::Client,
    rpc: &str,
    base: Rent,
    space: u64,
) -> Result<Rent, String> {
    if space <= 165 {
        return Ok(base);
    }
    let ata = rpc_call(
        c,
        rpc,
        "getMinimumBalanceForRentExemption",
        json!([space, {"commitment": "confirmed"}]),
    )
    .await
    .map_err(|e| e.to_string())?
    .as_u64()
    .ok_or_else(|| "rent(space) format".to_string())?;
    if ata <= base.sys {
        return Err("invalid token-2022 rent".into());
    }
    Ok(Rent { sys: base.sys, ata })
}

/// 일반 `TransferChecked` 로 안전하게 송금할 수 없는 Token-2022 확장이 붙은 민트를 차단한다.
pub(crate) fn ensure_mint_sendable(mint_info: &solana::MintInfo) -> Result<(), String> {
    if let Some(reason) = &mint_info.unsupported_send_reason {
        return Err(tf!(
            "이 토큰의 Token-2022 확장({reason})은 현재 안전 송금을 지원하지 않습니다",
            "This token's Token-2022 extension ({reason}) isn't supported for sending yet"
        ));
    }
    Ok(())
}

/// 활성 계정이 보유한 모든 SPL / Token-2022 토큰(잔액 > 0)을 조회한다.
/// USDC 는 기본 ATA 외 보조 계좌가 최대 잔액일 때만 포함해 프런트의 기본 USDC 항목에 합친다.
#[tauri::command]
pub(crate) async fn get_sendable_tokens(owner: String) -> Result<Vec<SendableToken>, String> {
    let chain_id = active_chain().chain_id;
    with_pinned_chain(chain_id, async move {
        let chain = active_chain();
        let rpc = effective_rpc();
        let c = client()?;
        let accounts = solana::fetch_owned_token_accounts(&c, &rpc, chain.genesis_hash, owner.trim())
            .await
            .map_err(|e| crate::balance::describe(e, chain.genesis_hash))?;
        let custom = crate::tokens::get_custom_tokens();
        let mut grouped: HashMap<String, Vec<solana::OwnedTokenAccount>> = HashMap::new();
        for acct in accounts {
            grouped.entry(acct.mint.clone()).or_default().push(acct);
        }
        let mut out: Vec<SendableToken> = grouped
            .into_values()
            .filter_map(|list| {
                let best = pick_best_account(&list)?;
                if best.mint == chain.usdc_mint {
                    if best.is_ata {
                        return None;
                    }
                    return Some(SendableToken {
                        mint: best.mint.clone(),
                        symbol: "USDC".into(),
                        name: "USD Coin".into(),
                        decimals: best.decimals,
                        program: best.program.clone(),
                        balance: best.display.clone(),
                        raw: best.raw.to_string(),
                        official: true,
                    });
                }
                let (symbol, name, official) =
                    resolve_token_label(chain.chain_id, &best.mint, &best.program, &custom);
                Some(SendableToken {
                    mint: best.mint.clone(),
                    symbol,
                    name,
                    decimals: best.decimals,
                    program: best.program.clone(),
                    balance: best.display.clone(),
                    raw: best.raw.to_string(),
                    official,
                })
            })
            .collect();
        // 공식 스테이블코인 우선, 그다음 심볼 오름차순.
        out.sort_by(|a, b| b.official.cmp(&a.official).then_with(|| a.symbol.cmp(&b.symbol)));
        Ok(out)
    })
    .await
}

/// USDC 또는 임의 SPL / Token-2022 토큰 송금 견적(받는 쪽 ATA 존재 여부 · 필요 SOL · 수수료).
#[tauri::command]
pub(crate) async fn token_send_quote(
    to: String,
    mint: Option<String>,
    _from: Option<String>,
) -> Result<UsdcQuote, String> {
    let chain = active_chain();
    let mint_trimmed = mint.as_deref().map(str::trim).unwrap_or("");
    if mint_trimmed.is_empty() || mint_trimmed == chain.usdc_mint {
        return usdc_send_quote(to).await;
    }
    let mint_owned = mint_trimmed.to_string();
    with_pinned_chain(chain.chain_id, async move {
        let to = parse_to_addr(&to)?;
        let to_key = parse_pubkey(&to).ok_or("bad address")?;
        if !solana::is_on_curve(&to_key) {
            return Err(not_wallet_msg());
        }
        if parse_pubkey(&mint_owned).is_none() {
            return Err(ts!("올바른 토큰 민트 주소가 아닙니다", "Invalid token mint address").into());
        }
        let rpc = effective_rpc();
        let c = client()?;
        let (info_res, mint_res, rent_res) = tokio::join!(
            rpc_call(&c, &rpc, "getAccountInfo", json!([to, {"commitment": "confirmed", "encoding": "base64"}])),
            solana::fetch_mint_info(&c, &rpc, chain.genesis_hash, &mint_owned),
            fetch_rent_strict(&c, &rpc),
        );
        wallet_account_exists(&info_res.map_err(|e| {
            let e = redact_urls(&e.to_string());
            tf!("받는 주소를 확인하지 못했습니다 ({e})", "Couldn't check the recipient ({e})")
        })?)?;
        let mint_info = mint_res.map_err(|e| crate::balance::describe(e, chain.genesis_hash))?;
        ensure_mint_sendable(&mint_info)?;
        let base_rent = rent_res.map_err(|e| {
            let e = redact_urls(&e);
            tf!("계좌 생성 비용을 확인하지 못했습니다 ({e})", "Couldn't check rent cost ({e})")
        })?;
        let is_2022 = mint_info.program == solana::TOKEN_2022_PROGRAM_ID;
        let ata_exists = solana::token_account_exists_for_program(
            &c,
            &rpc,
            chain.genesis_hash,
            &to,
            &mint_owned,
            mint_info.decimals,
            &mint_info.program,
        )
        .await
        .map_err(|e| {
            let e = redact_urls(&e);
            tf!("받는 쪽 토큰 계좌를 확인하지 못했습니다 ({e})", "Couldn't check the recipient's token account ({e})")
        })?;
        let rent = if !ata_exists && is_2022 {
            // ATA 프로그램이 민트 필수 확장 + ImmutableOwner 로 계산하는 정확한 바이트 크기로 렌트를 산정한다.
            rent_for_ata_space(&c, &rpc, base_rent, mint_info.ata_space)
                .await
                .map_err(|e| tf!("계좌 생성 비용을 확인하지 못했습니다 ({})", "Couldn't check rent cost ({})", redact_urls(&e)))?
        } else {
            base_rent
        };
        let fee = token_fee(Priority::current(), !ata_exists, is_2022);
        Ok(UsdcQuote {
            ata_exists,
            sol_need: usdc_sol_need(fee, ata_exists, &rent),
            fee_lamports: fee,
            rent_exempt_min: rent.sys,
        })
    })
    .await
}

/// SPL / Token-2022 실제 송금 직전 검증이 끝난 실행 계획.
pub(crate) struct SplSendPlan {
    pub(crate) mint_key: [u8; 32],
    pub(crate) source_key: [u8; 32],
    pub(crate) program: String,
    pub(crate) decimals: u8,
    pub(crate) max_sol_debit: u64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn verify_spl_send(
    c: &reqwest::Client,
    rpc: &str,
    genesis_hash: &str,
    owner: &str,
    to: &str,
    mint: &str,
    symbol: &str,
    mint_info: &solana::MintInfo,
    units: u64,
    allow_create_ata: bool,
    max_sol_need: Option<u64>,
    prio: Priority,
    base_rent: Rent,
) -> Result<SplSendPlan, String> {
    ensure_mint_sendable(mint_info)?;
    let mint_key = parse_pubkey(mint).ok_or_else(|| ts!("올바른 토큰 민트 주소가 아닙니다", "Invalid token mint address").to_string())?;
    let (sol_res, owned_res, ata_res) = tokio::join!(
        rpc_call(c, rpc, "getBalance", json!([owner, {"commitment": "confirmed"}])),
        solana::fetch_owned_accounts_for_mint(c, rpc, genesis_hash, owner, mint, &mint_info.program),
        solana::token_account_exists_for_program(
            c, rpc, genesis_hash, to, mint, mint_info.decimals, &mint_info.program,
        ),
    );
    let sol_lamports = sol_res
        .map_err(|e| tf!("네트워크 확인에 실패해 보내지 않았습니다 ({})", "Couldn't check the network, so nothing was sent ({})", redact_urls(&e.to_string())))?
        .pointer("/value")
        .and_then(Value::as_u64)
        .ok_or_else(|| ts!("SOL 잔액 응답 형식이 올바르지 않습니다", "Unexpected SOL balance response").to_string())?;
    let owned = owned_res.map_err(|e| crate::balance::describe(e, genesis_hash))?;
    let ata_exists = ata_res.map_err(|e| {
        let e = redact_urls(&e);
        tf!(
            "받는 쪽 {symbol} 계좌를 확인하지 못해 보내지 않았습니다 ({e})",
            "Couldn't check the recipient's {symbol} account, so nothing was sent ({e})"
        )
    })?;
    if !ata_exists && !allow_create_ata {
        return Err(tf!(
            "받는 쪽 {symbol} 계좌가 없어 계좌 생성 비용(SOL)이 추가로 필요합니다. 보내지 않았습니다 — 시트를 다시 열어 수수료를 확인하십시오.",
            "The recipient no longer has a {symbol} account, so opening one requires extra SOL rent. Nothing was sent — reopen the sheet to review the fee."
        ));
    }
    let source = pick_source_for_amount(&owned, units);
    let have_units = source.map(|s| s.raw).unwrap_or(0);
    let is_2022 = mint_info.program == solana::TOKEN_2022_PROGRAM_ID;
    let rent = if !ata_exists && is_2022 {
        rent_for_ata_space(c, rpc, base_rent, mint_info.ata_space)
            .await
            .map_err(|e| tf!("계좌 생성 비용을 확인하지 못했습니다 ({})", "Couldn't check rent cost ({})", redact_urls(&e)))?
    } else {
        base_rent
    };
    let fee = token_fee(prio, allow_create_ata, is_2022);
    let max_sol_debit = usdc_sol_need(fee, ata_exists, &rent);
    check_quoted(max_sol_debit, max_sol_need)?;
    check_token_amounts(sol_lamports, have_units, units, ata_exists, mint_info.decimals, symbol, &rent, fee)?;
    let source = source.ok_or_else(|| tf!("{symbol} 잔액이 없습니다", "No {symbol} balance available"))?;
    let source_key = parse_pubkey(&source.account).ok_or("bad source token account")?;
    Ok(SplSendPlan {
        mint_key,
        source_key,
        program: mint_info.program.clone(),
        decimals: mint_info.decimals,
        max_sol_debit,
    })
}
