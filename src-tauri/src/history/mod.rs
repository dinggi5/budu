// 거래 내역 + x402 정산 추적.
//
// 모든 송금/서명 시도(성공·차단·실패)를 ~/.budu/history.json 에 남긴다 (감사 로그).
// x402 정산 tx 해시는 MCP만 안다(GUI가 서명 → MCP가 제출 → 페이실리테이터 온체인 정산 →
// MCP가 PAYMENT-RESPONSE로 받음). MCP가 ~/.budu/x402_settlements.json 에 {nonce, tx, success}를
// 기록하면, GUI 폴링이 읽어 매칭되는 "signed" 내역(detail=nonce)을 "settled"+tx 로 갱신한다.

use serde::Deserialize;
use std::fs;
use std::path::PathBuf;

use crate::settings::redact_urls;
use crate::store::{budu_dir, now_secs, write_json};
use crate::wallet::{account_file, account_file_name};

pub(crate) mod archive;
mod confirm;
mod guard;
mod mandate;
mod repeat;
mod settle;

use archive::*;
pub(crate) use confirm::{apply_chain_verdicts, chain_candidates, clear_refund_due, needs_chain_check, refunds_due};
#[cfg(test)]
use confirm::apply_verdict;
pub(crate) use guard::{known_pay_tos, origin_of, recent_burst, RAPID_MAX};
#[cfg(test)]
use guard::{burst_in, paid_in_all, pay_tos_of, target_of, Burst, Paid};
pub(crate) use mandate::{mandate_usage, recent_for_agent, UsageError};
#[cfg(test)]
use mandate::{damage_touches, damaged_detail, sum_mandate};
pub(crate) use repeat::{
    autopay_needs_human_for_repeat, autopay_needs_human_for_repeat_of, counts_as_paid,
    recent_same_payment, REPEAT_WINDOW_SECS,
};
use repeat::{forget_recent, recent_in_memory, remember_recent, set_aside_recently};
#[cfg(test)]
use repeat::{archive_covers_window, last_same_payment};
pub(crate) use settle::*;

/// 🔴 **내역 파일의 읽기-수정-쓰기를 한 줄로 세운다**. 내역은 통째로 읽어 한 줄 넣고
/// 통째로 쓴다 — 두 송금이 거의 같이 끝나면 둘 다 같은 목록을 읽고, 나중에 쓴 쪽이 먼저 쓴 기록을 지운다.
/// 정산 반영(`apply_x402_settlements`)도 같은 파일을 고친다. 내역을 쓰는 건 이 프로세스(GUI)뿐이라
/// 프로세스 안 잠금이면 된다. 독살(poison)돼도 계속 쓴다 — 기록을 멈추는 편이 더 나쁘다.
static HISTORY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn history_guard() -> std::sync::MutexGuard<'static, ()> {
    HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// 송금 시도 1건의 기록 — 형식의 정본은 `policy::HistoryEntry`(MCP·CLI 가 같은 타입으로 읽는다).
pub(crate) use crate::policy::HistoryEntry;

/// 내역 본 파일이 품는 최신 기록 수 — 넘치면 보관 파일로 옮긴다(`policy::HISTORY_HOT_CAP`).
const HISTORY_CAP: usize = crate::policy::HISTORY_HOT_CAP;

/// 활성 계정(작업이 고정했으면 그 계정)의 내역 파일 (체인별 + 계정별).
/// 내역은 주소의 것이다 — 계정 2 의 화면에 계정 1 의 송금이 보이면 안 된다.
pub(crate) fn history_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(account_file("history")))
}

/// 특정 체인·계정의 내역 파일 — x402 정산 반영이 체인을 고정해 모든 계정을 훑을 때 쓴다.
fn history_path_for_chain(chain_id: u64, index: u32) -> Result<PathBuf, String> {
    let base = crate::policy::chain_file_name(chain_id, "history");
    Ok(budu_dir()?.join(account_file_name(&base, index)))
}

/// 특정 계정의 내역 파일 — 활성(또는 고정) 체인의 계정을 읽을 때 쓴다.
fn history_path_for(index: u32) -> Result<PathBuf, String> {
    history_path_for_chain(crate::chain::active_chain().chain_id, index)
}

fn read_history_at(path: &PathBuf) -> Vec<HistoryEntry> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// 내역 파일이 **있는데** 못 읽거나 깨졌는가 — 없는 것(아직 기록 없음)과 가른다.
fn history_unreadable(path: &PathBuf) -> bool {
    match fs::read_to_string(path) {
        Ok(s) => serde_json::from_str::<Vec<HistoryEntry>>(&s).is_err(),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// 새 기록을 맨 앞에 넣고, cap 을 넘친 오래된 기록을 떼어 돌려준다 (순수 함수 — 파일 I/O 없음, 테스트용).
/// 반환 = (본 파일에 남길 목록, 보관 파일로 옮길 기록 — 최신순).
fn with_entry(
    mut list: Vec<HistoryEntry>,
    entry: HistoryEntry,
    cap: usize,
) -> (Vec<HistoryEntry>, Vec<HistoryEntry>) {
    list.insert(0, entry);
    let evicted = if list.len() > cap {
        list.split_off(cap)
    } else {
        Vec::new()
    };
    (list, evicted)
}

/// 송금 시도 1건을 내역에 추가한다. 실패해도 송금 흐름은 막지 않는다(로그는 부가 기능).
///
/// 🔴 두 가지 조용한 유실을 막는다:
/// - **200건 넘친 기록** — 보관 파일에 덧붙이고, 덧붙이기가 실패하면 **자르지 않는다**
///   (본 파일이 잠시 200건을 넘을 뿐, 다음 기록 때 다시 옮긴다).
/// - **깨진 본 파일** — 빈 목록으로 읽고 덮어쓰면 옛 기록이 통째로 사라진다. 깨진 파일은 `….broken.<초>.json` 으로
///   옆에 치우고 새로 시작한다 — 기록은 멈추지 않고 옛 파일은 남는다.
///   치우지도 못하면(권한 등) 이번 기록을 포기한다 — 덮어쓰는 것보다 낫다.
///
/// 기록마다 고유 번호(`id`)와 주인 주소(`from` — 작업이 고정한 계정)를 싣는다.
pub(crate) fn log_attempt(token: &str, to: &str, amount: &str, status: &str, detail: &str) {
    log_entry(token, to, amount, status, detail);
}

/// `log_attempt` + 결제 대상 URL·에이전트·위임장 — 승인 창 전에 막은 x402 결제처럼 무엇을, 어느 AI가 사려 했는지가
/// 남아야 할 때(위임장 밖이면 AI 연결 화면이 그 AI의 «막힘» 으로 보인다).
#[allow(clippy::too_many_arguments)]
pub(crate) fn log_attempt_for_agent(
    token: &str,
    to: &str,
    amount: &str,
    status: &str,
    detail: &str,
    resource: &str,
    job: &str,
    agent: &str,
    mandate: &str,
) {
    let extra = RowExtra {
        resource,
        job,
        agent,
        mandate,
        ..Default::default()
    };
    let _ = log_entry_with(token, to, amount, status, detail, false, extra);
}

/// 기록 한 줄에 덧붙는 칸들 — 인자가 계속 늘어 순서 실수가 날 자리라 이름으로 넘긴다.
#[derive(Default, Clone, Copy)]
pub(crate) struct RowExtra<'a> {
    /// 한도를 예약한 날. 0 = 예약 없음.
    pub(crate) reserved_day: u64,
    /// 결제 대상 URL(표시용).
    pub(crate) resource: &'a str,
    /// 작업 이름표.
    pub(crate) job: &'a str,
    /// 서명한 tx 의 마지막 유효 블록 높이. 0 = 서명 아님.
    pub(crate) valid_until: u64,
    /// 블록해시를 받은 slot. 0 = 모름.
    pub(crate) sign_slot: u64,
    /// 요청한 등록 에이전트 이름(빈 값 = 키 없는 연결).
    pub(crate) agent: &'a str,
    /// 덮은 위임장 id.
    pub(crate) mandate: &'a str,
    pub(crate) biz_cipher: &'a str,
    /// 실제 서명자 주소(비어 있으면 활성 계정에서 조회).
    pub(crate) from: &'a str,
}

/// x402 서명 기록(「정산 대기」) — 예약한 날을 같이 싣는다. 만료로 확정되면 그 날에만 환불한다.
/// 같은 체인·계정에 이 서명(detail)이 이미 기록돼 있나 — 동일한 조건·판매자 메모·블록해시로
/// 두 승인이 같은 솔라나 트랜잭션 서명을 만들어 한도를 두 번 예약하는 것을 막는다.
pub(crate) fn signature_exists(sig: &str) -> bool {
    if sig.is_empty() {
        return false;
    }
    if recent_in_memory()
        .iter()
        .any(|e| e.detail == sig && is_signature_row(&e.status))
    {
        return true;
    }
    let _g = history_guard();
    let Ok(path) = history_path() else {
        return false;
    };
    read_history_at(&path)
        .iter()
        .any(|e| e.detail == sig && is_signature_row(&e.status))
}

/// **디스크까지 적는다** — 서명은 내보내면 판매자가 정산할 수 있는 돈이라, 기록 없이 나가면 다시
/// 켠 뒤 같은 결제가 「처음」처럼 보인다. 반환은 `log_pending` 과 같다: `Err(Some)` = 줄은 제자리(디스크까지는 모름),
/// `Err(None)` = 못 적음. 호출자는 어느 쪽이든 서명을 내보내지 않는다.
pub(crate) fn log_signed(
    token: &str,
    to: &str,
    amount: &str,
    nonce: &str,
    extra: RowExtra<'_>,
) -> Result<String, Option<String>> {
    log_entry_with(token, to, amount, "signed", nonce, true, extra)
}

/// 한 줄을 적고 그 id 를 돌려준다(저장 실패면 None).
fn log_entry(token: &str, to: &str, amount: &str, status: &str, detail: &str) -> Option<String> {
    log_entry_with(token, to, amount, status, detail, false, RowExtra::default()).ok()
}

/// `durable` = 디스크까지 내린다 — **제출 직전의 「확인 필요」 줄**(`log_pending`)만 쓴다.
/// 보통 원자 쓰기는 rename 까지라, tx 를 낸 직후 전원이 나가면 이 줄이 사라질 수 있었다 — 체인엔 송금이 있는데
/// 내역·10분 중복 검사엔 없어서 같은 결제가 한 번 더 나갈 수 있다.
/// 디스크까지 못 내렸으면 실패로 돌려 제출하지 않는다. 디렉터리 동기화만 실패한
/// 드문 경우엔 줄이 제자리에 남아 「확인 필요」로 보인다 — 보수 쪽(돈은 안 나갔다).
fn log_entry_with(
    token: &str,
    to: &str,
    amount: &str,
    status: &str,
    detail: &str,
    durable: bool,
    extra: RowExtra<'_>,
) -> Result<String, Option<String>> {
    let entry = HistoryEntry {
        ts: now_secs(),
        token: token.into(),
        to: to.into(),
        amount: amount.into(),
        status: status.into(),
        detail: detail.into(),
        id: new_record_id(),
        from: if !extra.from.trim().is_empty() {
            extra.from.trim().to_string()
        } else {
            crate::wallet::active_account()
                .map(|a| a.address)
                .unwrap_or_default()
        },
        reserved_day: extra.reserved_day,
        resource: crate::policy::clip_resource(extra.resource),
        job: crate::policy::clip_job(extra.job),
        valid_until: extra.valid_until,
        sign_slot: extra.sign_slot,
        agent: extra.agent.into(),
        mandate: extra.mandate.into(),
        biz_cipher: extra.biz_cipher.into(),
        ..Default::default()
    };
    // 디스크와 따로 메모리에도 — 저장이 실패해도 10분 중복 검사가 방금 나간 결제를 본다.
    remember_recent(&entry);
    let id = entry.id.clone();
    let _g = history_guard();
    let path = history_path().map_err(|_| None)?;
    match record_at_with(&path, entry, HISTORY_CAP, durable) {
        Ok(()) => Ok(id),
        Err(RecordError::InPlace(e)) => {
            eprintln!("[history] 기록을 디스크까지 못 내림: {e}");
            Err(Some(id))
        }
        Err(RecordError::NotWritten(e)) => {
            eprintln!("[history] 기록 실패: {e}");
            // 먼저 적기(durable)를 못 했으면 호출자는 내지 않는다 — 메모리 표식도 뺀다(안 낸 결제가
            // 10분 동안 「확인 필요」로 남아 같은 자율 결제를 사람에게 돌렸다). 뒤에 적는 기록(`durable` 아님)은 돈이 이미
            // 나간 뒤라 표식을 남긴다.
            if durable {
                forget_recent(&id);
            }
            Err(None)
        }
    }
}

/// `record_at_with` 의 실패 — 줄이 제자리에 갔는지가 뒷수습을 가른다.
enum RecordError {
    NotWritten(String),
    /// 새 내역은 제자리인데 디스크까지 못 내렸다(durable 쓰기만).
    InPlace(String),
}

impl From<String> for RecordError {
    fn from(e: String) -> Self {
        RecordError::NotWritten(e)
    }
}

/// 기록 고유 번호 — 나노초 시각 + 프로세스 + 프로세스 안 순번(같은 나노초·재시작에도 겹치지 않게).
fn new_record_id() -> String {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{nanos:x}-{:x}-{n:x}", std::process::id())
}

/// `log_attempt` 의 본체 — 경로를 받는다(테스트가 실지갑을 안 건드리게).
#[cfg(test)]
fn record_at(path: &PathBuf, entry: HistoryEntry, cap: usize) -> Result<(), String> {
    record_at_with(path, entry, cap, false).map_err(|e| match e {
        RecordError::NotWritten(m) | RecordError::InPlace(m) => m,
    })
}

fn record_at_with(
    path: &PathBuf,
    entry: HistoryEntry,
    cap: usize,
    durable: bool,
) -> Result<(), RecordError> {
    if history_unreadable(path) {
        let aside = path.with_extension(format!("broken.{}.json", now_secs()));
        fs::rename(path, &aside).map_err(|e| e.to_string())?;
    }
    let (mut list, evicted) = with_entry(read_history_at(path), entry, cap);
    if !evicted.is_empty()
        && append_archive(&crate::policy::history_archive_path(path), &evicted).is_err()
    {
        list.extend(evicted); // 옮기지 못했으면 자르지 않는다
    }
    if !durable {
        return Ok(write_json(path.clone(), &list)?);
    }
    let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    crate::store::write_atomic_durable(path, json.as_bytes()).map_err(|e| match e {
        crate::store::DurableError::NotWritten(m) => RecordError::NotWritten(m),
        crate::store::DurableError::NotDurable(m) => RecordError::InPlace(m),
    })
}

/// detail 의 URL 을 가린다(출력용). 이번 패치 이전이 기록한 비redact 에러에 RPC URL·키가
/// 들어 있어도 GUI 로 다시 새지 않게 — 순수 함수라 파일 I/O 없이 검증 가능.
fn redact_details(mut list: Vec<HistoryEntry>) -> Vec<HistoryEntry> {
    for e in &mut list {
        e.detail = redact_urls(&e.detail);
    }
    list
}

/// 활성 계정이 보낸 기록을 최신순으로 돌려준다(입금은 섞지 않는다).
///
/// `limit` = 돌려줄 줄 수(화면의 「더 보기」가 늘린다). 보낸 기록은 본 파일 다음에 보관 파일까지 읽는다.
#[tauri::command]
pub(crate) fn get_history(limit: Option<usize>) -> Vec<HistoryEntry> {
    let limit = limit.unwrap_or(HISTORY_CAP);
    // 주인이 다른 기록은 뺀다 — 지갑을 지우고 다른 시드를 가져오면 같은 파일 이름에 옛 기록이 남는다.
    let owner = crate::wallet::active_account()
        .map(|a| a.address)
        .unwrap_or_default();
    let sent = history_path()
        .map(|p| crate::policy::read_sent_history(&p, limit, &owner))
        .unwrap_or_default();
    let mut list = redact_details(sent);
    list.truncate(limit);
    list
}

/// 승인 창이 묻는다 — 「방금 같은 결제가 나갔나」(몇 초 전). 사람이 중복 결제를 알아보게 한 줄을 띄운다.
#[tauri::command]
pub(crate) fn recent_same_payment_secs(token: String, to: String, amount: String) -> Option<u64> {
    recent_same_payment(&token, &to, &amount)
}

/// 특정 체인·계정의 과거 실제 결제(송금·서명·정산) 받는 주소와 판매자 URL 목록 — 유사 주소 코퍼스용.
/// 본 파일과 보관 파일 전체를 `history_guard` 아래에서 함께 읽어, 보관 이동 경합이나 256KiB 절단으로
/// 오래된 주소가 누락되지 않게 한다. 일부 파일·줄이 손상돼도 읽을 수 있는 주소는 그대로 돌려주고
/// 두 번째 값(`unreadable`)을 `true` 로 알린다.
pub(crate) fn paid_addresses_for(
    chain_id: u64,
    account_index: u32,
    owner: &str,
) -> (Vec<(String, String)>, bool) {
    let _g = history_guard();
    let Ok(hot) = history_path_for_chain(chain_id, account_index) else {
        return (Vec::new(), true);
    };
    let mut unreadable = history_unreadable(&hot);
    let mut entries = if unreadable {
        Vec::new()
    } else {
        read_history_at(&hot)
    };
    match read_archive_rows(&crate::policy::history_archive_path(&hot)) {
        Ok(rows) => {
            for (_, parsed) in rows {
                match parsed {
                    Some(e) => entries.push(e),
                    None => unreadable = true,
                }
            }
        }
        Err(_) => unreadable = true,
    }
    let out = entries
        .into_iter()
        .filter(|e| crate::policy::history_owned_by(e, owner))
        .filter(|e| counts_as_paid(&e.status))
        .map(|e| (e.to, e.resource))
        .collect();
    (out, unreadable)
}

#[cfg(test)]
mod tests;
