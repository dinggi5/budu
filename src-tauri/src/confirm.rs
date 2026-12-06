// 정산 확정.
//
// 솔라나 tx 는 블록해시가 만료되면 영원히 못 들어간다. 그래서 «정산 대기» 는 유한 시간 안에 둘 중 하나로 끝난다:
//   - 체인에 **우리 서명**(tx 의 `signatures[1]`)이 든 tx 가 있다 → 성공이면 「settled · 체인 확인」, 실패면 「reverted」
//   - 그 tx 의 마지막 유효 블록 높이가 **finalized** 된 뒤에도 없다 → 「expired · 안 나감」
// 「안 나감」(expired·reverted)이면 일일 한도를 **기록 하나당 한 번** 돌려주고(`limits::refund_once`), 작업 예산도 돌려준다.
//
// 판매자가 준 정산 tx id 는 믿지 않는다 — 그 tx 의 signatures[1] 이 우리 서명인지 본다. 못 맞추면 내 USDC 계정(ATA)의
// 서명 목록에서 우리 서명이 든 tx 를 찾는다(tx id 는 수수료 지불자의 첫 서명이라 우리 서명으로 바로 못 찾는다).
//
// 🔴 「없음」 은 **finalized 높이가 마지막 유효 높이를 넘은 뒤, finalized 기준으로 목록을 끝까지 본 뒤에만** 말한다.
//    그 높이까지의 블록이 다 확정됐으니 우리 tx 가 들어갔다면 그 목록에 있어야 한다. 목록을 끝까지 못 봤으면(페이지 상한·RPC 오류)
//    판정을 미룬다 — 「나갔는데 안 나갔다고 적고 한도를 돌려주는」 쪽이 위험한 실패다.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;

use crate::chain::{active_chain, with_pinned_chain};
use crate::history::HistoryEntry;
use crate::settings::effective_rpc;
use crate::solana::{self, rpc_call};

/// 확인 주기(초).
const TICK_SECS: u64 = 10;
/// 서명 목록 한 페이지·최대 페이지 — 1,000건 안에서 서명 시각보다 오래된 데까지 못 내려가면 판정을 미룬다.
const PAGE: u64 = 100;
const MAX_PAGES: usize = 10;
/// 블록해시를 받은 slot 보다 이만큼 이른 tx 까지 본다(RPC 노드 사이 slot 차이). 이 컴퓨터 시계로 끊으면
/// 맥 시계가 빠를 때 우리 tx 앞에서 목록을 끊고 「만료」 로 적는다.
const SLACK_SLOTS: u64 = 300;
/// 만료 판정 여유 — finalized 높이가 마지막 유효 높이를 이만큼 넘은 뒤에만 「없음」 을 말한다(노드 사이 색인 차이).
const EXPIRY_MARGIN: u64 = 32;

/// 체인이 정한 결말.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Verdict {
    /// 우리 서명이 든 tx 가 confirmed 수준에서 성공했다 — 화면엔 바로 보이지만 finalized 까지 계속 추적한다.
    SettledConfirmed { tx: String },
    /// 우리 서명이 든 tx 가 finalized 로 성공했다(tx = 그 tx id).
    Settled { tx: String },
    /// finalized 에서 실패했다 — 결제액은 안 나갔다.
    Reverted { tx: String },
    /// 마지막 유효 높이가 확정된 뒤에도 없다 — 영원히 안 나감.
    Expired,
}

/// (genesis_hash, tx id) → (signatures[1], 실패했나).
/// **finalized 확정 결과만** 캐시한다 — confirmed 는 갈래에서 떨어질 수 있으므로 캐시하면
/// 갈래에서 탈락한 tx 가 영원히 잠정 성공으로 굳어 만료 판정에 닿지 못한다.
type SeenMap = HashMap<(String, String), (String, bool)>;
static SEEN: Mutex<Option<SeenMap>> = Mutex::new(None);

fn seen_get(genesis: &str, tx: &str) -> Option<(String, bool)> {
    let g = SEEN.lock().ok()?;
    let m = g.as_ref()?;
    m.get(&(genesis.to_string(), tx.to_string())).cloned()
}

fn seen_put(genesis: &str, tx: &str, v: (String, bool)) {
    if let Ok(mut g) = SEEN.lock() {
        let m = g.get_or_insert_with(HashMap::new);
        if m.len() > 4096 {
            m.clear();
        }
        m.insert((genesis.to_string(), tx.to_string()), v);
    }
}

/// `getTransaction` 결과에서 (signatures[1], 실패했나). 없거나 모양이 다르면 None (순수 — 테스트용).
/// `expected_tx` 가 비어 있지 않으면 `signatures[0]` 이 그 tx id 와 일치하는지 대조하고,
/// `meta` 객체와 `meta.err` 칸이 명시적으로 존재할 때만 성공/실패를 판정한다(누락은 None).
fn second_sig_of(v: &Value, expected_tx: &str) -> Option<(String, bool)> {
    let sigs = v.pointer("/transaction/signatures")?.as_array()?;
    let first = sigs.first()?.as_str()?;
    if !expected_tx.is_empty() && first != expected_tx {
        return None;
    }
    let sig = match sigs.get(1) {
        Some(s) => s.as_str()?.to_string(),
        None => String::new(),
    };
    let meta = v.get("meta")?.as_object()?;
    let err_val = meta.get("err")?;
    let failed = !err_val.is_null();
    Some((sig, failed))
}

async fn fetch_tx(
    c: &reqwest::Client,
    rpc: &str,
    genesis: &str,
    tx: &str,
    commitment: &str,
) -> Result<Option<(String, bool)>, ()> {
    if let Some(v) = seen_get(genesis, tx) {
        return Ok(Some(v));
    }
    let v = rpc_call(
        c,
        rpc,
        "getTransaction",
        json!([tx, {"commitment": commitment, "encoding": "json", "maxSupportedTransactionVersion": 0}]),
    )
    .await
    .map_err(|_| ())?;
    if v.is_null() {
        return Ok(None);
    }
    let got = second_sig_of(&v, tx).ok_or(())?;
    if commitment == "finalized" {
        seen_put(genesis, tx, got.clone());
    }
    Ok(Some(got))
}

/// 내 ATA 의 서명 목록 — slot 이 `since_slot` 보다 충분히 이른 tx 가 나올 때까지(또는 목록 끝까지).
/// 목록 원소 중 서명·슬롯·정렬(비증가)이 하나라도 깨져 있으면 페이지 전체를 불명(Err)으로 처리해 거짓 만료를 막는다.
async fn list_ata(
    c: &reqwest::Client,
    rpc: &str,
    ata: &str,
    since_slot: u64,
    commitment: &str,
) -> Result<(Vec<String>, Seen), ()> {
    let mut out = Vec::new();
    let mut before: Option<String> = None;
    let mut prev_slot: Option<u64> = None;
    for _ in 0..MAX_PAGES {
        let mut cfg = json!({"limit": PAGE, "commitment": commitment});
        if let Some(b) = &before {
            cfg["before"] = json!(b);
        }
        let v = rpc_call(c, rpc, "getSignaturesForAddress", json!([ata, cfg]))
            .await
            .map_err(|_| ())?;
        let items = v.as_array().ok_or(())?;
        for it in items {
            let sig = it.get("signature").and_then(Value::as_str).ok_or(())?;
            if !solana::is_signature(sig) {
                return Err(());
            }
            let slot = it.get("slot").and_then(Value::as_u64).filter(|&s| s > 0).ok_or(())?;
            if let Some(ps) = prev_slot {
                if slot > ps {
                    return Err(()); // 슬롯 순서 역전 — 페이지 불신
                }
            }
            prev_slot = Some(slot);
            // 블록해시를 받기 충분히 전의 slot 이면 그 뒤(더 오래된 것)는 볼 필요가 없다 — 그 블록해시로 만든 tx 는 그 뒤에만 들어간다.
            if since_slot > 0 && slot.saturating_add(SLACK_SLOTS) < since_slot {
                return Ok((out, Seen::Cutoff));
            }
            out.push(sig.to_string());
        }
        if (items.len() as u64) < PAGE {
            return Ok((out, Seen::Exhausted));
        }
        let last_sig = items.last().and_then(|i| i.get("signature")).and_then(Value::as_str).ok_or(())?;
        before = Some(last_sig.to_string());
    }
    Ok((out, Seen::Partial))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Seen {
    Cutoff,
    Exhausted,
    /// 페이지 상한에 걸려 끝까지 못 봤다.
    Partial,
}

/// 목록의 tx 들에서 우리 서명을 찾는다. 하나라도 못 읽으면 Err(판정 보류).
async fn find_ours(
    c: &reqwest::Client,
    rpc: &str,
    genesis: &str,
    txs: &[String],
    ours: &str,
    commitment: &str,
) -> Result<Option<(String, bool)>, ()> {
    for tx in txs {
        match fetch_tx(c, rpc, genesis, tx, commitment).await? {
            Some((second, failed)) if second == ours => return Ok(Some((tx.clone(), failed))),
            Some(_) => {}
            // 목록엔 있는데 아직 못 받는 tx — 판정 보류(그게 우리 것일 수 있다).
            None => return Err(()),
        }
    }
    Ok(None)
}

/// 「목록에 없음」 을 믿어도 되나 — RPC 의 가장 오래된 슬롯(`minimumLedgerSlot`)이 서명 슬롯 이하일 때만.
/// 서명 슬롯 0(모름)은 잘라 낸 노드에서 거짓 만료·환불을 낼 수 있어 원장 범위로 만료를 증명하지 않는다.
fn ledger_covers(min_ledger: Option<u64>, sign_slot: u64) -> bool {
    sign_slot > 0 && min_ledger.is_some_and(|m| m <= sign_slot)
}

/// 목록을 다 봤다고 믿을 수 있나 (순수 — 테스트용).
fn covered(seen: Seen, min_ledger: Option<u64>, sign_slot: u64) -> bool {
    match seen {
        Seen::Cutoff => true,
        Seen::Exhausted => ledger_covers(min_ledger, sign_slot),
        Seen::Partial => false,
    }
}

fn verdict_of(tx: String, failed: bool) -> Verdict {
    if failed {
        Verdict::Reverted { tx }
    } else {
        Verdict::Settled { tx }
    }
}

/// 최종 판정(성공 확정·실패 확정)은 finalized 에서만 내린다.
/// 만료 높이 전에는 confirmed 성공을 `SettledConfirmed` 로 잠정 표시하고, 만료 높이를 넘긴 뒤에는
/// finalized 확인 실패 시 잠정 성공으로 굳히지 않고 None 으로 넘겨 ATA finalized 전수 스캔으로 판정한다.
#[allow(clippy::too_many_arguments)]
async fn verdict_checked(
    c: &reqwest::Client,
    rpc: &str,
    genesis: &str,
    ours: &str,
    tx: String,
    failed: bool,
    commitment: &str,
    expired: bool,
) -> Option<Verdict> {
    if commitment == "finalized" {
        return Some(verdict_of(tx, failed));
    }
    match fetch_tx(c, rpc, genesis, &tx, "finalized").await {
        Ok(Some((second, f))) if second == ours => Some(verdict_of(tx, f)),
        _ if !failed && !expired => Some(Verdict::SettledConfirmed { tx }),
        _ => None,
    }
}

/// 기록 하나의 결말을 찾는다. None = 아직 모름(다음 차례에 다시).
async fn judge(
    c: &reqwest::Client,
    rpc: &str,
    genesis: &str,
    mint: &str,
    e: &HistoryEntry,
    finalized: u64,
    min_ledger: Option<u64>,
) -> Option<Verdict> {
    let ours = e.detail.as_str();
    let expired = finalized > e.valid_until.saturating_add(EXPIRY_MARGIN);
    // ① 판매자가 준 tx id — 만료 높이를 넘긴 뒤에는 finalized 로 직접 확인해 갈래 탈락 tx 가 굳지 않게 한다.
    if solana::is_signature(&e.settle_tx) {
        let hint_commit = if expired { "finalized" } else { "confirmed" };
        if let Ok(Some((second, failed))) = fetch_tx(c, rpc, genesis, &e.settle_tx, hint_commit).await {
            if second == ours {
                if let Some(v) = verdict_checked(c, rpc, genesis, ours, e.settle_tx.clone(), failed, hint_commit, expired).await {
                    return Some(v);
                }
            }
        }
    }
    // ② 내 USDC 계정의 서명 목록에서 우리 서명이 든 tx 를 찾는다.
    let ata = solana::associated_token_address(&e.from, mint)?;
    // 만료가 확정됐으면 finalized 기준으로 끝까지 본다 — 「없음」 을 말하려면 그래야 한다.
    let commitment = if expired { "finalized" } else { "confirmed" };
    let (txs, seen) = list_ata(c, rpc, &ata, e.sign_slot, commitment).await.ok()?;
    match find_ours(c, rpc, genesis, &txs, ours, commitment).await {
        Ok(Some((tx, failed))) => verdict_checked(c, rpc, genesis, ours, tx, failed, commitment, expired).await,
        // 「없음」 의 증거: 서명 슬롯보다 이른 tx 까지 내려갔거나(Cutoff — 아카이브 노드도 이걸로 닫힌다), 목록이 그냥 끝났으면
        // 그 노드의 원장이 서명 슬롯부터 있을 때만. 기록을 잘라 낸 RPC 는 우리 tx 보다 뒤에서 목록이 끝나도 «끝까지 봤다» 로 보인다.
        Ok(None) if expired && covered(seen, min_ledger, e.sign_slot) => Some(Verdict::Expired),
        _ => None,
    }
}

/// 한 차례 — 활성 체인의 확인할 기록을 다 본다.
pub(crate) async fn tick() {
    if !crate::store::app_lock_held() {
        return;
    }
    let chain = active_chain();
    with_pinned_chain(chain.chain_id, async move {
        // 진행 중인 승인이 없을 때만 서명 전 크래시로 남은 미서명 예약을 회수한다.
        if !crate::ipc::approval_in_flight() {
            crate::limits::recover_unsigned_reservations().await;
        }
        // 지난 차례에 「안 나감」 을 적고 돌려주기 전에 멈췄던 것부터 마저 돌려준다.
        settle_refunds().await;
        let candidates = crate::history::chain_candidates();
        if candidates.is_empty() {
            return;
        }
        let Ok(c) = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
        else {
            return;
        };
        let rpc = effective_rpc();
        // 지정 RPC 가 이 클러스터인지 — 다른 클러스터에서 「없음」 을 보고 만료로 적으면 안 된다.
        match rpc_call(&c, &rpc, "getGenesisHash", json!([])).await {
            Ok(Value::String(g)) if g == chain.genesis_hash => {}
            _ => return,
        }
        let Some(finalized) = rpc_call(&c, &rpc, "getBlockHeight", json!([{"commitment": "finalized"}]))
            .await
            .ok()
            .and_then(|v| v.as_u64())
        else {
            return;
        };
        let min_ledger = rpc_call(&c, &rpc, "minimumLedgerSlot", json!([])).await.ok().and_then(|v| v.as_u64());
        let mut by_account: HashMap<u32, Vec<(String, Verdict)>> = HashMap::new();
        for (index, e) in &candidates {
            if let Some(v) = judge(&c, &rpc, chain.genesis_hash, chain.usdc_mint, e, finalized, min_ledger).await {
                by_account.entry(*index).or_default().push((e.detail.clone(), v));
            }
        }
        let mut changed_any = false;
        for (index, verdicts) in by_account {
            // 작업 예산(메모리)은 디스크의 임의 `refund_due` 가 아니라 방금 체인에서 직접 검증한
            // finalized 만료·실패 판정으로만 돌려준다.
            for (sig, v) in &verdicts {
                if matches!(v, Verdict::Expired | Verdict::Reverted { .. }) {
                    crate::job::release_signature(sig);
                }
            }
            if !crate::history::apply_chain_verdicts(index, &verdicts).is_empty() {
                changed_any = true;
            }
        }
        // 「안 나감」 은 결말과 같은 쓰기에 `refund_due` 로 적혀 있다 — 여기서 돌려주고 표시를 내린다.
        settle_refunds().await;
        if changed_any {
            CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    })
    .await;
}

/// `refund_due` 가 남은 기록을 돌려주고 표시를 내린다. 돌려주기는 기록 키(한도)로 한 번만이라 두 번 불려도 안전하다.
/// 장부를 못 읽거나 못 써서 다 못 돌려줬으면 표시를 남겨 다음 차례에 다시 한다.
async fn settle_refunds() {
    let mut done: HashMap<u32, Vec<String>> = HashMap::new();
    for (index, e) in crate::history::refunds_due() {
        if refund(&e).await {
            done.entry(index).or_default().push(e.detail.clone());
        }
    }
    // 계정(파일)마다 한 번에 내린다 — 보관 파일은 통째로 다시 쓰니 건마다 쓰지 않는다.
    for (index, sigs) in done {
        crate::history::clear_refund_due(index, &sigs);
    }
}

/// 「안 나감」 으로 닫힌 결제의 일일 한도를 기록 하나당 한 번 돌려준다(예약한 날의 장부에만).
/// 작업 예산은 디스크 복구 경로에서 풀지 않고 체인 검증 직후(`tick`)에만 푼다.
/// 반환 = 끝났나(다시 할 일 없음). 금액을 못 읽는 기록은 다시 해도 못 읽으니 끝난 것으로 친다.
async fn refund(e: &HistoryEntry) -> bool {
    let dec = active_chain().usdc_decimals;
    let Ok(value) = crate::limits::parse_usdc_nonneg(&e.amount, dec) else {
        return true;
    };
    let key = if e.id.is_empty() { e.detail.as_str() } else { e.id.as_str() };
    e.reserved_day == 0 || crate::limits::refund_once("USDC", value, e.reserved_day, key, &e.detail).await
}

/// 확인이 내역을 바꿨다는 표식 — 화면이 1초 폴링에서 가져가 내역·잔액을 다시 읽는다.
static CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 화면이 묻는다 — 체인 확인이 내역을 바꿨나(묻는 순간 표식을 지운다).
#[tauri::command]
pub(crate) fn take_chain_updates() -> bool {
    CHANGED.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// 확인 스레드를 띄운다 (setup 에서 한 번). 자기 스레드에서 차례마다 비동기 한 덩이를 끝까지 돌린다.
pub(crate) fn spawn() {
    std::thread::spawn(|| loop {
        tauri::async_runtime::block_on(tick());
        std::thread::sleep(std::time::Duration::from_secs(TICK_SECS));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 기록을 잘라 낸 RPC 의 «없음» 은 만료로 믿지 않는다.
    #[test]
    fn expiry_needs_ledger_coverage() {
        assert!(ledger_covers(Some(100), 150));
        assert!(ledger_covers(Some(150), 150));
        assert!(!ledger_covers(Some(200), 150), "노드 기록이 서명 슬롯보다 뒤에서 시작");
        assert!(!ledger_covers(None, 150), "못 읽었으면 미룬다");
        assert!(!ledger_covers(None, 0), "슬롯 0(모름)은 원장 범위 증명 불가");
        assert!(covered(Seen::Cutoff, Some(999), 150), "서명 슬롯보다 이른 tx 까지 봤으면 노드 원장과 무관");
        assert!(!covered(Seen::Exhausted, Some(999), 150));
        assert!(!covered(Seen::Partial, Some(0), 150));
    }

    // finalized 확정 결과만 캐시하고 제네시스 해시로 구분한다.
    #[test]
    fn seen_cache_respects_genesis() {
        let tx = "seen-cache-test-tx";
        seen_put("gen-dev", tx, ("ours".into(), false));
        assert_eq!(seen_get("gen-dev", tx), Some(("ours".into(), false)));
        assert_eq!(seen_get("gen-main", tx), None);
    }

    #[test]
    fn second_signature_and_failure_are_read() {
        let ok = json!({"transaction": {"signatures": ["FEE", "OURS"]}, "meta": {"err": null}});
        assert_eq!(second_sig_of(&ok, "FEE"), Some(("OURS".into(), false)));
        // 요청한 tx id 와 signatures[0] 이 다르면 거부.
        assert_eq!(second_sig_of(&ok, "OTHER"), None);
        // meta 나 meta.err 가 빠지면 성공으로 오판하지 않고 None.
        assert_eq!(second_sig_of(&json!({"transaction": {"signatures": ["FEE", "OURS"]}}), "FEE"), None);
        assert_eq!(second_sig_of(&json!({"transaction": {"signatures": ["FEE", "OURS"]}, "meta": {}}), "FEE"), None);
        let bad = json!({"transaction": {"signatures": ["FEE", "OURS"]}, "meta": {"err": {"InstructionError": [2, "Custom"]}}});
        assert_eq!(second_sig_of(&bad, "FEE"), Some(("OURS".into(), true)));
        // 서명이 하나뿐인 tx(입금 등)는 「우리 것 아님」 — 빈 서명으로 읽혀 캐시된다(판정을 막지 않는다).
        assert_eq!(second_sig_of(&json!({"transaction": {"signatures": ["FEE"]}, "meta": {"err": null}}), "FEE"), Some((String::new(), false)));
        assert_eq!(second_sig_of(&json!({"transaction": {}}), ""), None);
    }

    /// 🔴 만료 판정 실물: 서명만 하고 **아무 데도 안 보낸** 결제는 마지막 유효 높이가 확정된 뒤 `Expired` 로 닫힌다.
    /// 그 전에는 None(판정 보류)이어야 한다. 1~2분 걸린다.
    /// `cargo test --lib live_unsent_signature_expires -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_unsent_signature_expires() {
        use crate::policy::SvmTerms;
        let c = reqwest::Client::new();
        let chain = crate::chain::SOLANA_DEVNET;
        let rpc = chain.default_rpc;
        let kp = crate::keys::keypair_for_account(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
            0,
        )
        .unwrap();
        let terms = SvmTerms {
            network: crate::x402::caip2_of(chain.genesis_hash),
            asset: solana::USDC_MINT_DEVNET.into(),
            pay_to: "2wKupLR9q6wXYppw8Gr2NvWxKBUqm4PPJKkQfoxHDBg4".into(),
            amount: "10000".into(),
            fee_payer: "CKPKJWNdJEqa81x7CkZ14BVPiY6y16Sxs7owznqtWYp5".into(),
            memo: None,
        };
        let (sig, lvh, slot) = with_pinned_chain(chain.chain_id, async {
            let mut pay = crate::x402::resolve_terms(&terms, &terms.pay_to, "0.01", kp.public_key()).unwrap();
            let lb = solana::fetch_latest_blockhash(&c, rpc, chain.genesis_hash).await.unwrap();
            pay.blockhash = lb.blockhash;
            let (_tx, sig) = crate::svm_x402::sign_payment(&kp, &pay).unwrap();
            (bs58::encode(sig).into_string(), lb.last_valid_block_height, lb.slot)
        })
        .await;
        let e = HistoryEntry {
            ts: crate::store::now_secs(),
            status: "signed".into(),
            detail: sig.clone(),
            from: kp.address(),
            valid_until: lvh,
            sign_slot: slot,
            amount: "0.01".into(),
            ..Default::default()
        };
        let height = || async {
            rpc_call(&c, rpc, "getBlockHeight", json!([{"commitment": "finalized"}]))
                .await
                .unwrap()
                .as_u64()
                .unwrap()
        };
        let h0 = height().await;
        let min_ledger = rpc_call(&c, rpc, "minimumLedgerSlot", json!([])).await.ok().and_then(|v| v.as_u64());
        println!("signed {sig}\nvalid until {lvh}, finalized now {h0}");
        assert_eq!(judge(&c, rpc, chain.genesis_hash, solana::USDC_MINT_DEVNET, &e, h0, min_ledger).await, None, "만료 전엔 보류");
        let mut verdict = None;
        for _ in 0..40 {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let h = height().await;
            if h > lvh + EXPIRY_MARGIN {
                verdict = judge(&c, rpc, chain.genesis_hash, solana::USDC_MINT_DEVNET, &e, h, min_ledger).await;
                println!("finalized {h} > {lvh} → {verdict:?}");
                if verdict.is_some() {
                    break;
                }
            }
        }
        assert_eq!(verdict, Some(Verdict::Expired));
    }

    /// 🔴 데브넷 실물: 판매자 tx id 의 signatures[1] 이 그때 저장한 우리 서명과 같고, 성공으로 읽힌다.
    /// `cargo test --lib live_confirm_reads_devnet_payment -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_confirm_reads_devnet_payment() {
        let c = reqwest::Client::new();
        let rpc = crate::chain::SOLANA_DEVNET.default_rpc;
        let gen = crate::chain::SOLANA_DEVNET.genesis_hash;
        // 실결제 — 판매자가 준 tx id.
        let tx = "5fe1Q947rzY4FZqwn5Ztwf2yc9rBzzpm63DstCzH4Rv4QzSHFMMZ1PvHfg3tMPqWCFJoNigjoV4NJTxdRTTfV5ur";
        let got = fetch_tx(&c, rpc, gen, tx, "confirmed").await.unwrap().unwrap();
        println!("signatures[1] = {}  failed = {}", got.0, got.1);
        assert!(!got.1);
        assert!(solana::is_signature(&got.0));
        // 그 서명을 우리 것으로 두고 ATA 목록에서 다시 찾는다(테스트 지갑 = abandon×11 about 계정 0).
        let owner = crate::keys::keypair_for_account(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
            0,
        )
        .unwrap()
        .address();
        let ata = solana::associated_token_address(&owner, solana::USDC_MINT_DEVNET).unwrap();
        let (txs, seen) = list_ata(&c, rpc, &ata, 0, "finalized").await.unwrap(); // slot 모름 → 끝까지
        println!("ATA {ata}: {} txs, seen={seen:?}", txs.len());
        let found = find_ours(&c, rpc, gen, &txs, &got.0, "finalized").await;
        println!("found = {found:?}");
        assert!(matches!(found, Ok(Some((ref t, false))) if t == tx));
    }
}
