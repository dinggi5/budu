// 서명 전 트랜잭션 시뮬레이션(simulateTransaction) + 계정별 실제 잔액 변화(delta) 산출.
//
// `getMultipleAccounts`(시뮬레이션 전)와 `simulateTransaction(..., accounts)`(시뮬레이션 후)를
// 모두 raw `base64` 인코딩으로 읽어, 모든 솔라나 RPC 노드에서 동일하게 동작하고
// SPL Token / Token-2022 계정 레이아웃(mint · owner · amount · state=Initialized)을 직접 대조한다.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};

use super::*;

/// 시뮬레이션 전후를 비교할 계정 종류.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchKind {
    /// 네이티브 SOL 지갑 계정(lamports 변화만 추적).
    NativeSol,
    /// SPL Token / Token-2022 토큰 계정(소유 프로그램 · 민트 · 소유자 · 초기화 상태 · 잔액 검증).
    Token {
        mint: [u8; 32],
        owner: [u8; 32],
        token_program: String,
        /// 시뮬레이션 전 계좌 미존재(`null`) 허용 여부(최초 ATA 생성 수신 계좌만 true).
        /// 시뮬레이션 후 `null` 은 모든 토큰 계좌에서 거부한다(전액 송금도 0 잔액 계좌를 남긴다).
        allow_missing_pre: bool,
    },
}

/// 시뮬레이션 전후 추적 대상 계정 1건.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountWatch {
    pub address: String,
    pub kind: WatchKind,
}

/// 추적 계정 1건의 시뮬레이션 전후 잔액 변화.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimulatedAccountDelta {
    pub address: String,
    pub pre_lamports: u64,
    pub post_lamports: u64,
    pub lamport_delta: i128,
    pub pre_token_units: Option<u64>,
    pub post_token_units: Option<u64>,
    pub token_delta: Option<i128>,
}

/// `simulateTransaction` 호출 결과.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimOutcome {
    /// 체인 실행 오류(`value.err != null`). `None` 이면 시뮬레이션 성공.
    pub err: Option<String>,
    /// 소모 컴퓨트 유닛(`value.unitsConsumed`).
    pub units_consumed: Option<u64>,
    /// 프로그램 로그(최대 32줄).
    pub logs: Vec<String>,
    /// 추적 계정별 실제 잔액 변화(`err.is_none()` 일 때 `watches.len()` 과 동일).
    pub deltas: Vec<SimulatedAccountDelta>,
}

/// 부호 있는 base unit 변화량을 사람이 읽기 쉬운 문자열로 변환(`-10000`, 6 → `"-0.01"`).
pub fn format_signed_units(delta: i128, decimals: u8) -> String {
    if delta == 0 {
        return "0".into();
    }
    let sign = if delta < 0 { "-" } else { "+" };
    let abs = delta.unsigned_abs();
    if decimals == 0 {
        return format!("{sign}{abs}");
    }
    let base = 10u128.pow(decimals as u32);
    let whole = abs / base;
    let frac = abs % base;
    if frac == 0 {
        return format!("{sign}{whole}");
    }
    let frac_s = format!("{:0width$}", frac, width = decimals as usize);
    let trimmed = frac_s.trim_end_matches('0');
    format!("{sign}{whole}.{trimmed}")
}

/// RPC 계정 객체(`getMultipleAccounts` 또는 `simulateTransaction.value.accounts` 원소) → `(lamports, token_units)`.
/// `is_post` 가 true 일 때 토큰 계좌가 `null` 이면 계좌 폐쇄·누락으로 보고 fail-closed 거절한다.
pub fn parse_account_snapshot(
    val: &Value,
    kind: &WatchKind,
    is_post: bool,
) -> Result<(u64, Option<u64>), RpcError> {
    if val.is_null() {
        return match kind {
            WatchKind::NativeSol => Ok((0, None)),
            WatchKind::Token { allow_missing_pre, .. } => {
                if is_post {
                    Err(RpcError::Shape("simulated token account missing post-tx".into()))
                } else if *allow_missing_pre {
                    Ok((0, Some(0)))
                } else {
                    Err(RpcError::Shape("pre-simulation token account missing".into()))
                }
            }
        };
    }
    let Some(obj) = val.as_object() else {
        return Err(RpcError::Shape("account snapshot is not an object".into()));
    };
    let Some(lamports) = obj.get("lamports").and_then(Value::as_u64) else {
        return Err(RpcError::Shape("account lamports missing".into()));
    };
    match kind {
        WatchKind::NativeSol => Ok((lamports, None)),
        WatchKind::Token {
            mint,
            owner,
            token_program,
            ..
        } => {
            if obj.get("owner").and_then(Value::as_str) != Some(token_program.as_str()) {
                return Err(RpcError::Shape("simulated token account program mismatch".into()));
            }
            let Some(data_arr) = obj.get("data").and_then(Value::as_array) else {
                return Err(RpcError::Shape("simulated token account data missing".into()));
            };
            if data_arr.len() != 2 || data_arr[1].as_str() != Some("base64") {
                return Err(RpcError::Shape("simulated token account data is not base64".into()));
            }
            let Some(b64) = data_arr[0].as_str() else {
                return Err(RpcError::Shape("simulated token account base64 string missing".into()));
            };
            let raw = B64
                .decode(b64)
                .map_err(|_| RpcError::Shape("simulated token account base64 decode failed".into()))?;
            // SPL Token / Token-2022 Account 기본 헤더 165바이트:
            // [0..32] mint, [32..64] owner, [64..72] amount(u64 LE), [108] state(1=Initialized).
            if raw.len() < 165 {
                return Err(RpcError::Shape("simulated token account data too short".into()));
            }
            if &raw[0..32] != mint {
                return Err(RpcError::Shape("simulated token account mint mismatch".into()));
            }
            if &raw[32..64] != owner {
                return Err(RpcError::Shape("simulated token account owner mismatch".into()));
            }
            if raw[108] != 1 {
                return Err(RpcError::Shape(format!(
                    "simulated token account not initialized (state={})",
                    raw[108]
                )));
            }
            let amount = u64::from_le_bytes(raw[64..72].try_into().expect("8 bytes"));
            Ok((lamports, Some(amount)))
        }
    }
}

fn format_sim_err(err: &Value) -> String {
    match err.as_str() {
        Some(s) => s.to_string(),
        None => err.to_string(),
    }
}

/// `getMultipleAccounts` 결과와 `simulateTransaction` 결과를 동일 `context.slot` 기준으로 결합해 `SimOutcome` 산출.
/// 서로 다른 슬롯의 잔액을 빼면 외부 입출금이 섞이므로 `pre_slot != post_slot` 이면 거절한다.
pub fn parse_simulate_result_with_slots(
    pre_slot: Option<u64>,
    pre_values: &[Value],
    sim_result: &Value,
    watches: &[AccountWatch],
) -> Result<SimOutcome, RpcError> {
    if pre_values.len() != watches.len() {
        return Err(RpcError::Shape("getMultipleAccounts length mismatch".into()));
    }
    let Some(val) = sim_result.get("value").and_then(Value::as_object) else {
        return Err(RpcError::Shape("simulateTransaction missing value".into()));
    };
    let Some(err_val) = val.get("err") else {
        return Err(RpcError::Shape("simulateTransaction missing err field".into()));
    };
    let units_consumed = val.get("unitsConsumed").and_then(Value::as_u64);
    let logs: Vec<String> = val
        .get("logs")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .take(32)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    if !err_val.is_null() {
        return Ok(SimOutcome {
            err: Some(format_sim_err(err_val)),
            units_consumed,
            logs,
            deltas: Vec::new(),
        });
    }
    let post_slot = sim_result.pointer("/context/slot").and_then(Value::as_u64);
    match (pre_slot, post_slot) {
        (Some(a), Some(b)) if a > 0 && a == b => {}
        _ => {
            return Err(RpcError::Shape("simulation context slot mismatch".into()));
        }
    }
    let Some(post_arr) = val.get("accounts").and_then(Value::as_array) else {
        return Err(RpcError::Shape("simulateTransaction missing post accounts".into()));
    };
    if post_arr.len() != watches.len() {
        return Err(RpcError::Shape("simulateTransaction accounts length mismatch".into()));
    }
    let mut deltas = Vec::with_capacity(watches.len());
    for ((watch, pre_v), post_v) in watches.iter().zip(pre_values.iter()).zip(post_arr.iter()) {
        let (pre_lamports, pre_tok) = parse_account_snapshot(pre_v, &watch.kind, false)?;
        let (post_lamports, post_tok) = parse_account_snapshot(post_v, &watch.kind, true)?;
        let lamport_delta = post_lamports as i128 - pre_lamports as i128;
        let token_delta = match (pre_tok, post_tok) {
            (Some(a), Some(b)) => Some(b as i128 - a as i128),
            (None, None) => None,
            _ => return Err(RpcError::Shape("token snapshot kind mismatch".into())),
        };
        deltas.push(SimulatedAccountDelta {
            address: watch.address.clone(),
            pre_lamports,
            post_lamports,
            lamport_delta,
            pre_token_units: pre_tok,
            post_token_units: post_tok,
            token_delta,
        });
    }
    Ok(SimOutcome {
        err: None,
        units_consumed,
        logs,
        deltas,
    })
}

/// 서명 전 트랜잭션 시뮬레이션 — 클러스터(`getGenesisHash`) 확인 후 `getMultipleAccounts` 와
/// `simulateTransaction(..., sigVerify: false)` 를 병렬로 실행해 **동일 슬롯(`context.slot`)** 일 때만
/// 잔액 변화량을 산출한다(슬롯 경계 불일치 시 최대 3회 재시도, 불일치 지속 시 fail-closed).
pub async fn simulate_tx_with_deltas(
    client: &reqwest::Client,
    rpc_url: &str,
    genesis_hash: &str,
    tx_bytes: &[u8],
    watches: &[AccountWatch],
    replace_blockhash: bool,
) -> Result<SimOutcome, RpcError> {
    if watches.is_empty() {
        return Err(RpcError::Shape("no accounts to watch".into()));
    }
    for w in watches {
        if parse_pubkey(&w.address).is_none() {
            return Err(RpcError::Shape(format!("invalid watch address: {}", w.address)));
        }
    }
    let genesis = rpc_call(client, rpc_url, "getGenesisHash", json!([])).await?;
    if genesis.as_str() != Some(genesis_hash) {
        let got = genesis
            .as_str()
            .and_then(cluster_name_of)
            .unwrap_or("unknown");
        return Err(RpcError::Shape(format!("RPC is on a different cluster ({got})")));
    }
    let addrs: Vec<&str> = watches.iter().map(|w| w.address.as_str()).collect();
    let tx_b64 = B64.encode(tx_bytes);
    let mut last_err = RpcError::Shape("simulation context slot mismatch".into());
    for attempt in 0..3 {
        let (pre_res, sim_res) = tokio::join!(
            rpc_call(
                client,
                rpc_url,
                "getMultipleAccounts",
                json!([addrs, {"commitment": COMMITMENT, "encoding": "base64"}]),
            ),
            rpc_call(
                client,
                rpc_url,
                "simulateTransaction",
                json!([
                    tx_b64,
                    {
                        "encoding": "base64",
                        "sigVerify": false,
                        "replaceRecentBlockhash": replace_blockhash,
                        "commitment": COMMITMENT,
                        "accounts": {
                            "encoding": "base64",
                            "addresses": addrs,
                        }
                    }
                ]),
            ),
        );
        let pre = pre_res?;
        let sim = sim_res?;
        let pre_slot = pre.pointer("/context/slot").and_then(Value::as_u64);
        let Some(pre_arr) = pre.get("value").and_then(Value::as_array) else {
            return Err(RpcError::Shape("getMultipleAccounts missing value array".into()));
        };
        match parse_simulate_result_with_slots(pre_slot, pre_arr, &sim, watches) {
            Ok(outcome) => return Ok(outcome),
            Err(RpcError::Shape(msg)) if msg == "simulation context slot mismatch" && attempt < 2 => {
                last_err = RpcError::Shape(msg);
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            }
            Err(e) => return Err(e),
        }
    }
    Err(last_err)
}

#[cfg(test)]
mod tests;
