// 닫을 수 있는 빈 토큰 계정 고르기 — RPC 응답(jsonParsed)을 읽어 «지금 닫아도 되는 계정» 만 남긴다.

use super::*;

/// 닫을 수 있는 빈 토큰 계정 한 건.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct EmptyAccount {
    /// 토큰 계정 주소.
    pub(crate) account: String,
    pub(crate) mint: String,
    /// 이 계정을 가진 토큰 프로그램(SPL Token 또는 Token-2022).
    pub(crate) program: String,
    /// 닫으면 지갑으로 돌아오는 SOL 예치금(lamports).
    pub(crate) lamports: u64,
}

/// 닫아도 예치금 외에 잃는 것이 없다고 확인된 Token-2022 계정 확장.
/// 목록에 없는 확장(비공개 전송 잔액 등)이 붙은 계정은 건드리지 않는다.
const SAFE_EXTENSIONS: [&str; 6] = [
    "immutableOwner",
    "transferFeeAmount",
    "transferHookAccount",
    "nonTransferableAccount",
    "memoTransfer",
    "cpiGuard",
];

fn extensions_allow_close(info: &Value) -> bool {
    let Some(list) = info.get("extensions") else {
        return true;
    };
    if list.is_null() {
        return true;
    }
    let Some(list) = list.as_array() else {
        return false;
    };
    list.iter().all(|ext| {
        let Some(name) = ext.get("extension").and_then(Value::as_str) else {
            return false;
        };
        if !SAFE_EXTENSIONS.contains(&name) {
            return false;
        }
        // 전송 수수료가 계정에 쌓여 있으면 토큰 프로그램이 닫기를 거절한다.
        name != "transferFeeAmount"
            || ext.pointer("/state/withheldAmount").and_then(Value::as_u64) == Some(0)
    })
}

/// 토큰 계정 한 건(`getTokenAccountsByOwner` · `getMultipleAccounts` 의 계정 값)이 지금 닫아도 되는 빈 계정인가.
///
/// 조건을 하나라도 확인하지 못하면 `None` — 모르는 계정은 닫지 않는다.
/// - 주인이 이 지갑이고, 잔액이 0 이며, 상태가 정상(`initialized`)이다.
/// - 닫기 권한이 따로 지정돼 있지 않다(지정돼 있으면 주인 서명으로는 닫히지 않는다).
/// - 기본 토큰 USDC 계좌가 아니다 — 결제에 늘 쓰는 계좌라 비어 있어도 둔다.
/// - 래핑된 SOL 계정이 아니다.
pub(super) fn closable_entry(
    account: &str,
    acct: &Value,
    owner: &str,
    usdc_mint: &str,
) -> Option<EmptyAccount> {
    parse_pubkey(account)?;
    let program = acct.get("owner").and_then(Value::as_str)?;
    if program != TOKEN_PROGRAM_ID && program != TOKEN_2022_PROGRAM_ID {
        return None;
    }
    let lamports = acct.get("lamports").and_then(Value::as_u64)?;
    if lamports == 0 {
        return None;
    }
    if acct.pointer("/data/parsed/type").and_then(Value::as_str) != Some("account") {
        return None;
    }
    let info = acct.pointer("/data/parsed/info")?;
    if info.get("owner").and_then(Value::as_str) != Some(owner) {
        return None;
    }
    if info.get("state").and_then(Value::as_str) != Some("initialized") {
        return None;
    }
    if info.pointer("/tokenAmount/amount").and_then(Value::as_str) != Some("0") {
        return None;
    }
    if info.get("isNative").and_then(Value::as_bool) != Some(false) {
        return None;
    }
    match info.get("closeAuthority") {
        None | Some(Value::Null) => {}
        Some(_) => return None,
    }
    let mint = info.get("mint").and_then(Value::as_str)?;
    parse_pubkey(mint)?;
    if mint == usdc_mint {
        return None;
    }
    if !extensions_allow_close(info) {
        return None;
    }
    Some(EmptyAccount {
        account: account.to_string(),
        mint: mint.to_string(),
        program: program.to_string(),
        lamports,
    })
}

/// Token-2022 민트가 새 계정을 «동결» 상태로 시작시키는가(`defaultAccountState`) — 발행사 허가가 필요한 토큰.
/// 그런 토큰의 계정은 발행사가 풀어 준 것이라, 닫으면 다시 만들 때 또 동결된 채 시작한다. 확인하지 못하면 true(닫지 않는다).
pub(super) fn mint_starts_frozen(mint_acct: &Value) -> bool {
    if mint_acct.get("owner").and_then(Value::as_str) != Some(TOKEN_2022_PROGRAM_ID)
        || mint_acct.pointer("/data/parsed/type").and_then(Value::as_str) != Some("mint")
    {
        return true;
    }
    let Some(list) = mint_acct.pointer("/data/parsed/info/extensions") else {
        return false;
    };
    if list.is_null() {
        return false;
    }
    let Some(list) = list.as_array() else {
        return true;
    };
    list.iter().any(|ext| match ext.get("extension").and_then(Value::as_str) {
        Some("defaultAccountState") => {
            ext.pointer("/state/accountState").and_then(Value::as_str) != Some("initialized")
        }
        Some(_) => false,
        None => true,
    })
}

/// Token-2022 계정 가운데 민트가 새 계정을 동결로 시작시키는 것을 뺀다(민트를 한 번에 읽는다).
async fn drop_frozen_by_default(
    c: &reqwest::Client,
    rpc: &str,
    found: Vec<EmptyAccount>,
) -> Result<Vec<EmptyAccount>, String> {
    let mut mints: Vec<String> = found
        .iter()
        .filter(|a| a.program == TOKEN_2022_PROGRAM_ID)
        .map(|a| a.mint.clone())
        .collect();
    mints.sort_unstable();
    mints.dedup();
    let mut frozen: Vec<&String> = Vec::new();
    // `getMultipleAccounts` 는 한 번에 100개까지 받는다.
    for chunk in mints.chunks(100) {
        let resp = rpc_call(
            c,
            rpc,
            "getMultipleAccounts",
            json!([chunk, {"commitment": "confirmed", "encoding": "jsonParsed"}]),
        )
        .await
        .map_err(|e| e.to_string())?;
        let arr = resp
            .get("value")
            .and_then(Value::as_array)
            .ok_or_else(|| "getMultipleAccounts value".to_string())?;
        if arr.len() != chunk.len() {
            return Err("getMultipleAccounts length".into());
        }
        frozen.extend(chunk.iter().zip(arr).filter(|(_, acct)| mint_starts_frozen(acct)).map(|(mint, _)| mint));
    }
    Ok(found
        .into_iter()
        .filter(|a| a.program != TOKEN_2022_PROGRAM_ID || !frozen.contains(&&a.mint))
        .collect())
}

/// `getTokenAccountsByOwner` 응답 하나에서 닫을 수 있는 빈 계정을 모은다.
pub(super) fn collect_closable(
    resp: &Value,
    owner: &str,
    usdc_mint: &str,
    out: &mut Vec<EmptyAccount>,
) -> Result<(), String> {
    let arr = resp
        .get("value")
        .and_then(Value::as_array)
        .ok_or_else(|| "getTokenAccountsByOwner value".to_string())?;
    for entry in arr {
        let (Some(pubkey), Some(acct)) = (entry.get("pubkey").and_then(Value::as_str), entry.get("account")) else {
            continue;
        };
        if let Some(found) = closable_entry(pubkey, acct, owner, usdc_mint) {
            if !out.iter().any(|e| e.account == found.account) {
                out.push(found);
            }
        }
    }
    Ok(())
}

/// 지갑이 가진 토큰 계정을 두 토큰 프로그램에서 모두 읽어 닫을 수 있는 빈 계정만 돌려준다(주소 순).
pub(super) async fn scan(
    c: &reqwest::Client,
    rpc: &str,
    genesis_hash: &str,
    owner: &str,
    usdc_mint: &str,
) -> Result<Vec<EmptyAccount>, String> {
    let cfg = json!({"commitment": "confirmed", "encoding": "jsonParsed"});
    let by_program = |program: &'static str| {
        rpc_call(
            c,
            rpc,
            "getTokenAccountsByOwner",
            json!([owner, {"programId": program}, cfg]),
        )
    };
    let (genesis, spl, t22) = tokio::join!(
        rpc_call(c, rpc, "getGenesisHash", json!([])),
        by_program(TOKEN_PROGRAM_ID),
        by_program(TOKEN_2022_PROGRAM_ID),
    );
    // 다른 클러스터의 계정 목록으로 판단하지 않는다.
    if genesis.map_err(|e| e.to_string())?.as_str() != Some(genesis_hash) {
        return Err("RPC is on a different cluster".into());
    }
    let mut out = Vec::new();
    collect_closable(&spl.map_err(|e| e.to_string())?, owner, usdc_mint, &mut out)?;
    collect_closable(&t22.map_err(|e| e.to_string())?, owner, usdc_mint, &mut out)?;
    out.sort_by(|a, b| a.account.cmp(&b.account));
    drop_frozen_by_default(c, rpc, out).await
}

/// 고른 계정들을 서명 직전에 다시 읽는다 — 하나라도 더는 닫을 수 없는 상태면 `None`.
/// (그 사이 토큰이 들어왔거나 이미 닫혔으면 사람이 본 목록과 달라진 것이다.)
pub(super) async fn recheck(
    c: &reqwest::Client,
    rpc: &str,
    accounts: &[String],
    owner: &str,
    usdc_mint: &str,
) -> Result<Option<Vec<EmptyAccount>>, String> {
    let resp = rpc_call(
        c,
        rpc,
        "getMultipleAccounts",
        json!([accounts, {"commitment": "confirmed", "encoding": "jsonParsed"}]),
    )
    .await
    .map_err(|e| e.to_string())?;
    let arr = resp
        .get("value")
        .and_then(Value::as_array)
        .ok_or_else(|| "getMultipleAccounts value".to_string())?;
    if arr.len() != accounts.len() {
        return Err("getMultipleAccounts length".into());
    }
    let mut out = Vec::with_capacity(accounts.len());
    for (account, acct) in accounts.iter().zip(arr) {
        match closable_entry(account, acct, owner, usdc_mint) {
            Some(found) => out.push(found),
            None => return Ok(None),
        }
    }
    let kept = drop_frozen_by_default(c, rpc, out).await?;
    Ok((kept.len() == accounts.len()).then_some(kept))
}
