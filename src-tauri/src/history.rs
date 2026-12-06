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
fn history_path() -> Result<PathBuf, String> {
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

/// 보관 파일에 쓸 줄들 — 넘겨받은 기록(최신순)을 **오래된 것부터** 한 줄씩. 순수 함수(테스트용).
/// `tail` = 보관 파일 끝의 기록들(오래된 순). 쓸 기록의 **앞부분이 보관 파일의 끝부분과 겹치면** 그만큼 뺀다 —
/// 덧붙인 뒤 본 파일을 쓰기 전에 죽으면 그 기록들이 본 파일에도 남아, 다음 번에 또 밀려나며 두 번 적힌다.
/// 🔴 한때 마지막 한 줄만 비교했다 — 보관에 실패해 본 파일이 cap 을 넘긴 뒤 여러 건을 한꺼번에
/// 옮기다 죽으면, 첫 기록이 마지막 줄과 달라 겹친 구간 전체가 다시 적혔다.
/// 이제 기록마다 고유 `id` 가 있어 「모든 필드가 같은 두 기록」이 없다 — 같은 초·같은 금액·같은 사유가 연달아도
/// 서로 다른 기록으로 본다. id 가 없는 옛 기록끼리는 여전히 하나로 볼 수 있다.
fn archive_lines(evicted: &[HistoryEntry], tail: &[HistoryEntry]) -> String {
    let oldest_first: Vec<&HistoryEntry> = evicted.iter().rev().collect();
    let overlap = (1..=oldest_first.len().min(tail.len()))
        .rev()
        .find(|&m| {
            tail[tail.len() - m..]
                .iter()
                .zip(&oldest_first[..m])
                .all(|(a, b)| a == *b)
        })
        .unwrap_or(0);
    let mut out = String::new();
    for e in &oldest_first[overlap..] {
        if let Ok(line) = serde_json::to_string(e) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

/// 보관 파일 끝의 기록들(오래된 순) — 끝의 256KB 만 읽는다(보관 파일은 몇 MB 까지 커질 수 있다).
/// 자른 자리가 한글 글자 중간일 수 있어 손실 허용 변환으로 읽는다(`read_to_string` 은 거기서 통째로 실패했다).
/// 잘린 첫 줄은 JSON 이 아니라 걸러진다.
fn archive_tail(path: &std::path::Path) -> Vec<HistoryEntry> {
    read_archive_tail(path, &mut |_| false)
        .map(|(v, _)| v)
        .unwrap_or_default()
}

/// `archive_tail` + 「없음」과 「있는데 못 읽음」을 가르고, 읽은 끝부분이 **파일 전체였는지**도 돌려준다
/// — 안전장치(자율 결제 중복 검사)는 못 읽었거나 앞부분을 안 본 것을 「없었다」로 치면 안 된다.
/// 없으면 Ok((빈 목록, true)), 있는데 못 읽으면 Err. **깨진 줄이 하나라도 있어도 Err** —
/// 방금 나간 결제의 줄이 깨져 있으면 건너뛴 목록은 「그 결제 없음」이 된다. 단 256KB 로 자른 자리의 첫 줄은
/// 원래 반쪽이라 봐준다(파일 전체를 읽었으면 첫 줄도 온전해야 한다).
fn archive_tail_checked(path: &std::path::Path) -> Result<(Vec<HistoryEntry>, bool), ()> {
    read_archive_tail(path, &mut |_| true)
}

/// `fail(깨진 줄)` 이 참이면 Err, 거짓이면 그 줄을 건너뛴다. 256KB 로 자른 자리의 반쪽 첫 줄은 묻지 않고 건너뛴다.
fn read_archive_tail(path: &std::path::Path, fail: &mut dyn FnMut(&str) -> bool) -> Result<(Vec<HistoryEntry>, bool), ()> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((Vec::new(), true)),
        Err(_) => return Err(()),
    };
    let len = f.metadata().map_err(|_| ())?.len();
    let start = len.saturating_sub(256 * 1024);
    f.seek(SeekFrom::Start(start)).map_err(|_| ())?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).map_err(|_| ())?;
    let text = String::from_utf8_lossy(&bytes);
    let mut list = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str(line) {
            Ok(e) => list.push(e),
            Err(_) if i == 0 && start > 0 => {}
            Err(_) if fail(line) => return Err(()),
            Err(_) => {}
        }
    }
    Ok((list, start == 0))
}

/// 밀려난 기록을 보관 파일 끝에 덧붙인다. 한 번의 쓰기로(줄 사이에서 끊기지 않게).
/// 앞선 쓰기가 줄 중간에 죽어 파일이 개행으로 안 끝나면 개행부터 — 새 줄이 반쪽 줄에 붙어 같이 버려지지 않게.
fn append_archive(path: &std::path::Path, evicted: &[HistoryEntry]) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let mut body = archive_lines(evicted, &archive_tail(path));
    if body.is_empty() {
        return Ok(());
    }
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .read(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    if len > 0 {
        let mut last = [0u8; 1];
        f.seek(SeekFrom::Start(len - 1))
            .map_err(|e| e.to_string())?;
        f.read_exact(&mut last).map_err(|e| e.to_string())?;
        if last[0] != b'\n' {
            body.insert(0, '\n');
        }
    }
    f.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())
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

/// 위임장 사용액을 못 센 이유 — 화면·AI에게 고칠 길을 다르게 말한다(`agents.rs usage_reason`).
#[derive(Debug, PartialEq)]
pub(crate) enum UsageError {
    /// 본 파일을 못 읽음·위임장을 준 뒤 깨져 옆으로 치움·보관 파일을 못 읽음.
    Unreadable,
    /// 보관 파일에 이 위임장 줄기와 관련 있어 보이는 깨진 줄이 있다(`damage_touches`). 값 = 보관 파일 경로.
    ArchiveDamaged(PathBuf),
}

/// 위임장 사용액 — (전체, 오늘) USDC base unit. 그 위임장 줄기(`ids`)가 적힌 서명 기록 중 «안 나감» 이 아닌 것만 센다
/// (정산 대기·정산·정산 실패·모름). 만료·되돌림으로 닫힌 결제는 저절로 빠진다 — 따로 환불 장부가 필요 없다.
/// 본 파일 + 보관 파일(넘친 기록도 센다). 오늘 = 예약한 날(없으면 기록 시각)의 UTC 일. 셀 수 없으면 Err — 부르는 쪽이 막는다.
pub(crate) fn mandate_usage(ids: &[String], since: u64, today: u64) -> Result<(u64, u64), UsageError> {
    if ids.is_empty() {
        return Ok((0, 0));
    }
    let hot = history_path().map_err(|_| UsageError::Unreadable)?;
    // 닫힌 쪽 — 못 읽는 본 파일, 위임장을 준 뒤 깨져 옆으로 치운 본 파일엔 이 위임장으로 나간 결제가 있었을 수 있다.
    if history_unreadable(&hot) || set_aside_recently(&hot, now_secs(), now_secs().saturating_sub(since)) {
        return Err(UsageError::Unreadable);
    }
    let mut list = read_history_at(&hot);
    let arch = crate::policy::history_archive_path(&hot);
    // 보관 파일의 깨진 줄 — 이 줄기와 관련 있어 보이면 막는다(그 줄이 이 위임장으로 나간 결제였을 수 있다).
    // 관련 없어 보이면 건너뛴다: 한 줄 깨졌다고 모든 AI 예산을 멈추지 않는다. 판정 근거가 남지 않을 만큼 잘린 줄은 알 길이 없다.
    let mut damaged: Vec<String> = Vec::new();
    let mut note = |line: &str| {
        if damage_touches(line, ids) {
            damaged.push(line.to_string());
        }
        false
    };
    // 보관 파일 끝(256KB)이 줄기 첫 판 시각보다 옛 기록까지 닿으면 그걸로 충분하고, 아니면 보관 파일 전체를 읽는다
    // — 끝만 읽으면 오래 쓴 위임장의 옛 결제가 창 밖으로 밀려 사용액이 줄었다(예산 상한이 사라짐).
    let (tail, whole) = read_archive_tail(&arch, &mut note).map_err(|_| UsageError::Unreadable)?;
    if whole || tail.first().is_some_and(|e| e.ts < since) {
        list.extend(tail);
    } else {
        damaged.clear(); // 끝부분에서 본 줄은 아래 전체 읽기에서 다시 본다
        for (raw, e) in read_archive_rows(&arch).map_err(|_| UsageError::Unreadable)? {
            match e {
                Some(e) => list.push(e),
                None => {
                    let line = String::from_utf8_lossy(&raw);
                    if damage_touches(&line, ids) {
                        damaged.push(line.into_owned());
                    }
                }
            }
        }
    }
    // 덧붙이다 죽은 반쪽 줄은 다음 덧붙이기가 온전한 줄로 다시 적는다(`append_archive`) — 그 서명이 온전한 줄에 있으면 봐준다.
    // 서명(detail)은 직렬화에서 위임장 칸보다 앞이라, 위임장 칸이 보이는 반쪽 줄엔 서명이 통째로 들어 있다.
    let recorded = |sig: &str| list.iter().any(|e| e.detail == sig);
    if damaged.iter().any(|l| !damaged_detail(l).is_some_and(&recorded)) {
        return Err(UsageError::ArchiveDamaged(arch));
    }
    sum_mandate(&list, ids, today).map_err(|()| UsageError::Unreadable)
}

/// 깨진 줄에서 서명(detail) 값 — 닫는 따옴표까지 온전할 때만.
fn damaged_detail(line: &str) -> Option<&str> {
    let i = line.find("\"detail\":\"")? + "\"detail\":\"".len();
    let rest = &line[i..];
    let v = &rest[..rest.find('"')?];
    (!v.is_empty() && !v.contains('\\')).then_some(v)
}

/// 깨진 보관 줄이 이 위임장 줄기와 관련 있어 보이나 — 줄기의 판 id 가 들어 있거나, 위임장 칸이 비어 있지 않다(다른 판이라도 닫힌 쪽).
fn damage_touches(line: &str, ids: &[String]) -> bool {
    if ids.iter().any(|id| !id.is_empty() && line.contains(id.as_str())) {
        return true;
    }
    line.match_indices("\"mandate\"").any(|(i, k)| {
        let rest = line[i + k.len()..].trim_start();
        rest.strip_prefix(':').map(str::trim_start).is_some_and(|v| v.starts_with('"') && !v.starts_with("\"\""))
    })
}

/// 사용액 합 (순수 함수 — 테스트용). 본 파일·보관 파일 겹침은 서명(detail)으로 한 번만.
/// 위임장에 속한 기록의 금액이 파싱되지 않으면 0 으로 삼키지 않고 Err(())(닫힌 쪽).
fn sum_mandate(list: &[HistoryEntry], ids: &[String], today: u64) -> Result<(u64, u64), ()> {
    let mut seen = std::collections::HashSet::new();
    let (mut all, mut day) = (0u64, 0u64);
    for e in list.iter().filter(|e| !e.mandate.is_empty() && ids.contains(&e.mandate)) {
        if !matches!(e.status.as_str(), "signed" | "settled" | "settle_failed" | "unknown") {
            continue;
        }
        if !seen.insert(e.detail.clone()) {
            continue;
        }
        let u = crate::job::usdc_units(&e.amount).ok_or(())?;
        all = all.saturating_add(u);
        let d = if e.reserved_day > 0 { e.reserved_day } else { e.ts / 86_400 };
        if d == today {
            day = day.saturating_add(u);
        }
    }
    Ok((all, day))
}

/// 이 에이전트의 최근 기록 n 건(새것 먼저) — AI 연결 화면.
/// 내역 화면(`get_history`)과 같은 거름 — 주인이 다른 기록은 빼고, 사유에 섞인 URL 의 비밀은 가린다.
pub(crate) fn recent_for_agent(agent: &str, n: usize) -> Vec<HistoryEntry> {
    let Ok(hot) = history_path() else { return Vec::new() };
    let owner = crate::wallet::active_account().map(|a| a.address).unwrap_or_default();
    let mut list: Vec<HistoryEntry> = read_history_at(&hot)
        .into_iter()
        .filter(|e| e.agent == agent && crate::policy::history_owned_by(e, &owner))
        .collect();
    list.sort_by_key(|e| std::cmp::Reverse(e.ts));
    list.truncate(n);
    redact_details(list)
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
    if recent_in_memory().iter().any(|e| e.detail == sig && is_signature_row(&e.status)) {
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

/// 이 프로세스가 최근에 적으려 한 「나갔거나 나갔을 수 있는」 기록 — (체인, 기록). 10분 창만큼만 든다.
/// 중복 검사는 디스크 내역만 봤다 — 송금 뒤 내역 저장이 실패하면(디스크 꽉 참 등) 방금 나간 결제가 없는 셈이 되어
/// 같은 결제가 다시 자율로 나갔다. 자율 결제는 이 프로세스에서만 나가므로 메모리 사본이면 그 구멍을 닫는다.
static RECENT_PAID: std::sync::Mutex<Vec<(u64, HistoryEntry)>> = std::sync::Mutex::new(Vec::new());

fn remember_recent(entry: &HistoryEntry) {
    if !counts_as_paid(&entry.status) {
        return;
    }
    let chain = crate::chain::active_chain().chain_id;
    let mut list = RECENT_PAID.lock().unwrap_or_else(|e| e.into_inner());
    let now = now_secs();
    list.retain(|(_, e)| now.saturating_sub(e.ts) <= REPEAT_WINDOW_SECS);
    list.push((chain, entry.clone()));
}

fn forget_recent(id: &str) {
    RECENT_PAID
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(_, e)| e.id != id);
}

fn recent_in_memory() -> Vec<HistoryEntry> {
    let chain = crate::chain::active_chain().chain_id;
    RECENT_PAID
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(c, _)| *c == chain)
        .map(|(_, e)| e.clone())
        .collect()
}

/// 깨진 내역을 `window` 안에 옆으로 치웠나 — 치운 파일에 방금 나간 결제가 있었을 수 있는데
/// 새로 시작한 본 파일엔 없다. 치운 시각은 이름(`<본 이름>.broken.<초>.json`)에 있다.
fn set_aside_recently(hot: &std::path::Path, now: u64, window: u64) -> bool {
    let (Some(dir), Some(stem)) = (hot.parent(), hot.file_stem().and_then(|s| s.to_str())) else {
        return true; // 경로를 못 풀면 증명 못 함 — 사람에게
    };
    let Ok(rd) = fs::read_dir(dir) else {
        return true;
    };
    let prefix = format!("{stem}.broken.");
    rd.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(".json"))
            .and_then(|secs| secs.parse::<u64>().ok())
            .is_some_and(|at| now.saturating_sub(at) <= window)
    })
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

// ── 같은 결제를 짧은 시간에 두 번 ────────────────────────────────────────────────────

/// 자율 결제를 사람 앞으로 돌리는 창 — 같은 받는 곳·같은 금액이 이 안에 이미 나갔으면(10분).
pub(crate) const REPEAT_WINDOW_SECS: u64 = 600;

/// 「돈이 나갔거나 나갔을 수 있는」 기록인가 — 차단·실패·되돌려짐·만료는 아니다.
fn counts_as_paid(status: &str) -> bool {
    // 「정산 실패」도 넣는다 — 서버 말만으로는 서명이 죽지 않는다. 체인 확인이 결말을 적을 때까지는 나갔을 수 있다.
    matches!(status, "sent" | "signed" | "settled" | "unknown" | "settle_failed")
}

fn norm_resource_key(raw: &str) -> String {
    let clipped = crate::policy::clip_resource(raw);
    match reqwest::Url::parse(&clipped) {
        Ok(mut u) => {
            let _ = u.set_username("");
            let _ = u.set_password(None);
            u.set_query(None);
            u.set_fragment(None);
            crate::policy::clip_resource(u.as_str())
        }
        Err(_) => clipped,
    }
}

/// 같은 토큰·받는 곳·금액의 결제가 `window` 안에 있었으면 몇 초 전인지 (순수 함수 — 테스트용).
/// 금액은 숫자로 비교한다("0.01" 과 "0.010" 은 같다). 기록 쪽 금액을 `parse` 가 못 읽으면 **같은 것으로 본다**
/// — 「다르다」로 치면 깨진 금액 한 칸이 중복 검사를 연다. 모르면 사람에게.
#[allow(clippy::too_many_arguments)]
fn last_same_payment(
    list: &[HistoryEntry],
    token: &str,
    to: &str,
    amount: &str,
    now: u64,
    window: u64,
    resource: Option<&str>,
    parse: impl Fn(&str) -> Option<u128>,
) -> Option<u64> {
    let want = parse(amount)?;
    // 결제 대상 URL 까지 같아야 「같은 결제」 로 보는 경우(작업 예산). 옛 사이드카의 쿼리 포함 기록과도 일치하게 정규화한다.
    let job_path = resource.is_some();
    let resource = resource.map(norm_resource_key);
    list.iter()
        .filter(|e| counts_as_paid(&e.status))
        // 작업 예산: 앞의 같은 결제가 **체인에서 확정됐고(`checked`) 내용도 받았으면** 재시도가 아니라 새로 사는 것이다.
        // 판매자가 임의의 tx id 를 돌려준 것만으로는 중복 확인을 풀지 않는다 — `confirm.rs` 가 체인에서 우리 서명을 확인한 뒤에만.
        .filter(|e| !(job_path && e.status == "settled" && e.checked && e.delivered && !e.undelivered))
        .filter(|e| resource.as_deref().is_none_or(|r| norm_resource_key(&e.resource) == r))
        // 받는 주소는 정확히 같아야 같은 결제다 — base58 은 대소문자가 다르면 다른 주소.
        .filter(|e| e.token == token && e.to.trim() == to.trim())
        .filter(|e| e.ts <= now && now - e.ts <= window)
        .filter(|e| parse(&e.amount).is_none_or(|a| a == want))
        .map(|e| now - e.ts)
        .min()
}

/// 지금 계정(작업이 고정했으면 그 계정)의 기록 `list` 에서 `last_same_payment`.
fn same_payment_in(
    mut list: Vec<HistoryEntry>,
    token: &str,
    to: &str,
    amount: &str,
    resource: Option<&str>,
) -> Option<u64> {
    let owner = crate::wallet::active_account()
        .map(|a| a.address)
        .unwrap_or_default();
    list.retain(|e| crate::policy::history_owned_by(e, &owner));
    let dec = crate::chain::active_chain().usdc_decimals;
    last_same_payment(
        &list,
        token,
        to,
        amount,
        now_secs(),
        REPEAT_WINDOW_SECS,
        resource,
        |a| crate::limits::parse_usdc_nonneg(a, dec).ok(),
    )
}

/// 본 파일 + **보관 파일 끝부분**에서 같은 결제(승인 창의 「N분 전에…」 줄 — 보여 주기용이라 못 읽으면 없음).
/// 「10분 창이면 본 파일(최신 200건)로 충분하다」는 가정이었다 — AI가 차단당하는 시도를
/// 10분 안에 200번 넘게 쌓으면 방금 나간 결제가 보관 파일로 밀려나, 같은 결제가 다시 자율로 나갔다.
pub(crate) fn recent_same_payment(token: &str, to: &str, amount: &str) -> Option<u64> {
    let hot = history_path().ok()?;
    let mut list = read_history_at(&hot);
    list.extend(archive_tail(&crate::policy::history_archive_path(&hot)));
    same_payment_in(list, token, to, amount, None)
}

/// 읽은 보관 끝부분이 10분 창을 다 덮는가 (순수 함수 — 테스트용). 파일 전체를 읽었으면 덮는다.
/// 끝부분만 읽었으면 그 가장 오래된 기록이 창 밖이어야 덮는다 — 보관 파일은 밀려난 순서(오래된 순)로 쌓이니
/// 그보다 앞은 더 오래됐다. 끝부분에 기록이 하나도 없으면 증명할 수 없다.
/// 창 밖은 **엄격히 넘어야**(`>`) 한다 — `last_same_payment` 는 정확히 창 길이 전도 창 안으로 세서, 가장 오래된 게
/// 딱 그 초면 잘린 앞쪽에 같은 초의 기록이 더 있을 수 있다.
fn archive_covers_window(tail: &[HistoryEntry], whole: bool, now: u64, window: u64) -> bool {
    whole
        || tail
            .iter()
            .map(|e| e.ts)
            .min()
            .is_some_and(|oldest| now.saturating_sub(oldest) > window)
}

/// 자율 결제의 문 — 같은 결제가 10분 안에 있었거나, **그걸 확인할 수 없으면** 사람에게 넘긴다.
/// 확인할 수 없는 셋: 본 파일이 있는데 못 읽음 · 보관 파일이 있는데 못 읽음 ·
/// 보관 파일이 커서 끝 256KB 에 10분 창이 다 안 들어옴.
/// 못 읽는 내역을 「중복 없음」으로 치면 안전장치가 조용히 열린다(「못 읽으면 빈 값」).
pub(crate) fn autopay_needs_human_for_repeat(token: &str, to: &str, amount: &str) -> bool {
    autopay_needs_human_for_repeat_of(token, to, amount, None)
}

/// `autopay_needs_human_for_repeat` + `resource` 가 있으면 결제 대상 URL 까지 같은 기록만 「같은 결제」 로 본다(작업 예산).
pub(crate) fn autopay_needs_human_for_repeat_of(
    token: &str,
    to: &str,
    amount: &str,
    resource: Option<&str>,
) -> bool {
    let Ok(hot) = history_path() else {
        return true;
    };
    if history_unreadable(&hot) || set_aside_recently(&hot, now_secs(), REPEAT_WINDOW_SECS) {
        return true;
    }
    let Ok((tail, whole)) = archive_tail_checked(&crate::policy::history_archive_path(&hot)) else {
        return true;
    };
    if !archive_covers_window(&tail, whole, now_secs(), REPEAT_WINDOW_SECS) {
        return true;
    }
    let mut list = read_history_at(&hot);
    list.extend(tail);
    // 메모리 사본은 서명 순간의 «정산 대기» 그대로다 — 디스크 기록이 정산·내용 받음으로 바뀌어도 사본은 안 바뀐다.
    // 작업 예산은 그 결말을 보고 판정하므로 디스크에 같은 id 가 있으면 디스크 쪽을 믿는다. 디스크에 없으면
    // (내역 저장 실패 — 사본이 있는 이유) 사본이 남아 사람에게 간다.
    let memory = recent_in_memory();
    if resource.is_some() {
        let on_disk: std::collections::HashSet<String> =
            list.iter().filter(|e| !e.id.is_empty()).map(|e| e.id.clone()).collect();
        list.extend(memory.into_iter().filter(|e| e.id.is_empty() || !on_disk.contains(&e.id)));
    } else {
        list.extend(memory);
    }
    same_payment_in(list, token, to, amount, resource).is_some()
}

/// 승인 창이 묻는다 — 「방금 같은 결제가 나갔나」(몇 초 전). 사람이 중복 결제를 알아보게 한 줄을 띄운다.
#[tauri::command]
pub(crate) fn recent_same_payment_secs(token: String, to: String, amount: String) -> Option<u64> {
    recent_same_payment(&token, &to, &amount)
}

mod settle;
pub(crate) use settle::*;

#[cfg(test)]
mod tests;
