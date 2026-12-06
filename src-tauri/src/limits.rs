// 거래 한도 — 단일/일일 누적 한도 검사 + 오늘 사용액 장부(~/.budu/spend.json).

use crate::i18n::{tf, ts};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::chain::{active_chain, chain_file};
use crate::store::{budu_dir, current_day, now_secs};
use std::collections::HashMap;
use std::sync::Mutex;

/// 프로세스가 본 장부 고수위 — (파일 경로) → (마지막 날, 그 날의 최소 확인 사용액).
/// 같은 프로세스 안에서 `spend.json` 을 지우거나 예전 사본으로 되감아 하루 한도를 초기화하는 시도를 가려낸다.
/// 🔴 고수위 갱신은 `SPEND_LOCK` 을 쥔 쓰기 경로만 한다 — 읽기 전용 미리보기가 환불 전 잔액을 보고
/// 고수위를 되올려 정상 환불 뒤 장부가 영영 막히는 경합을 차단한다.
static HIGH_WATER: Mutex<Option<HashMap<PathBuf, (u64, u128)>>> = Mutex::new(None);

fn high_water_check(path: &PathBuf, spend: Option<&Spend>, today: u64, update: bool) -> bool {
    let mut g = HIGH_WATER.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    if let Some(&(seen_day, seen_spent)) = map.get(path) {
        if today < seen_day {
            return false; // 시계가 과거로 되감김
        }
        if today == seen_day {
            match spend {
                Some(s) if s.day == seen_day && spent_of(s, "USDC") >= seen_spent => {
                    if update {
                        map.insert(path.clone(), (s.day, spent_of(s, "USDC")));
                    }
                    return true;
                }
                _ => return false, // 파일이 사라지거나 과거/더 작은 금액으로 되감김
            }
        }
    }
    if update {
        if let Some(s) = spend {
            map.insert(path.clone(), (s.day, spent_of(s, "USDC")));
        }
    }
    true
}

fn high_water_record(path: &std::path::Path, day: u64, spent: u128) {
    let mut g = HIGH_WATER.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashMap::new).insert(path.to_path_buf(), (day, spent));
}

fn new_reservation_id() -> String {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let r: u32 = rand::random();
    format!("res-{}-{}-{n}-{r:08x}", now_secs(), std::process::id())
}

/// 개별 예약 1건 — 서명 전 크래시 복구 및 체인 환불 시 신뢰 금액 검증에 쓴다.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Reservation {
    pub(crate) id: String,
    pub(crate) amount: String,
    /// 빈 값 = 아직 서명 전(블록해시 대기 중 크래시 시 복구 가능).
    /// `"signing"` = 서명 진입 직전. 그 외 = 실제 솔라나 서명(base58).
    #[serde(default)]
    pub(crate) signature: String,
    #[serde(default)]
    pub(crate) ts: u64,
}

/// 일일 한도 장부(spend.json) 직렬화 락. read-check-write 를 하나의 임계영역으로 묶어, 동시 결제가
/// 같은 누적액을 보고 둘 다 통과(일일 한도 우회)하는 경합을 막는다. **락은 빠른 파일 I/O 구간만**
/// 잡는다 — 느린/멈춘 RPC 가 모든 결제를 전역 정지시키지 않게, 네트워크 전송은 락 밖에서.
/// std Mutex 는 .await 를 못 넘으므로 tokio 비동기 Mutex 를 쓴다.
static SPEND_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 오늘 장부에서 누적액(base unit)을 읽는다. 부두가 내보내는 돈은 USDC 하나다 — `token` 은 부르는 쪽의 표시용
///.
fn spent_of(spend: &Spend, _token: &str) -> u128 {
    spend.usdc.parse().unwrap_or(0)
}

/// 누적액을 설정한다.
fn set_spent(spend: &mut Spend, _token: &str, v: u128) {
    spend.usdc = v.to_string();
}

/// 예약·한도 검사 실패 사유 — 화면·AI 응답용 문구와 `history.json` 저장용 구조화 코드를 함께 쥔다.
#[derive(Debug, PartialEq)]
pub(crate) struct ReserveError {
    pub(crate) message: String,
    pub(crate) code: Option<String>,
}

impl ReserveError {
    pub(crate) fn history_detail(&self) -> &str {
        self.code.as_deref().unwrap_or(&self.message)
    }
}

/// 일일 장부에 사용액을 **예약**한다(낙관적 선반영) — 락 안에서 read-check-write 를 빠른 I/O 로만.
/// 한도 통과 + 디스크 기록 성공 시 **(예약한 날, 예약 id)** 를 돌려준다.
/// 한도 초과/기록 실패면 Err — 기록이 안 됐는데 Ok 를 주면 나중에 헛환불로 다른 사용액을 깎는다.
/// 네트워크 전송은 호출자가 락 밖에서 수행하고, 실패하면 `release_reservation` 으로 되돌린다.
pub(crate) async fn reserve_spend(
    token: &str,
    value: u128,
    single: u128,
    daily: u128,
    decimals: u8,
) -> Result<(u64, String), ReserveError> {
    // 같은 지갑 폴더의 앱이 하나뿐임을 쥐지 못했으면 돈을 내보내지 않는다 — 이 잠금(SPEND_LOCK 등)은
    // 프로세스 안에서만 통해, 잠금 파일을 못 만든 채(권한 등) 앱이 둘 뜨면 장부를 서로 덮고 같은 요청을 두 번 보낼 수 있다.
    if !crate::store::app_lock_held() {
        return Err(ReserveError {
            message: ts!(
                "다른 Budu 가 같은 지갑을 쓰고 있지 않은지 확인하지 못해 결제를 막았습니다. ~/.budu/app.lock 을 만들 수 있는지(권한) 확인하고 앱을 다시 시작해 주십시오.",
                "Payments are blocked because Budu couldn't confirm it's the only copy using this wallet. Check that ~/.budu/app.lock can be created (permissions), then restart the app."
            )
            .into(),
            code: Some("reason:limit.app_lock".into()),
        });
    }
    let _g = SPEND_LOCK.lock().await;
    let mut spend = spend_for_reserve().ok_or_else(|| ReserveError {
        message: ts!(
            "오늘 쓴 금액 장부를 읽지 못해 결제를 막았습니다. 한도를 지킬 수 없어서입니다 — 내일(UTC) 새 장부로 풀리거나, 파일을 고치면 됩니다.",
            "Couldn't read today's spending ledger, so the payment was blocked — the limits can't be enforced without it. It clears with a fresh ledger tomorrow (UTC), or once the file is fixed."
        )
        .to_string(),
        code: Some("reason:limit.unreadable_spend".into()),
    })?;
    let spent = spent_of(&spend, token);
    enforce_caps_detailed(value, single, spent, daily, token, decimals, false)?;
    let before = serde_json::to_string_pretty(&spend).map_err(|e| ReserveError {
        message: e.to_string(),
        code: None,
    })?;
    let res_id = new_reservation_id();
    let next_spent = spent.saturating_add(value);
    // 옛 미추적 장부에서 처음 추적 모드로 넘어갈 때 기존 미추적 사용액을 `legacy_usdc` 에 보존해
    // 업그레이드 직전의 미정산 결제 환불이 막히지 않게 한다.
    if !spend.tracked && spent > 0 {
        spend.legacy_usdc = spent.to_string();
    }
    set_spent(&mut spend, token, next_spent);
    spend.tracked = true;
    spend.reservations.push(Reservation {
        id: res_id.clone(),
        amount: value.to_string(),
        signature: String::new(),
        ts: now_secs(),
    });
    // 기록 실패면 예약도 실패(헛환불 방지). 디스크까지 내린다 — 이 뒤에 돈이 나간다.
    let json = serde_json::to_string_pretty(&spend).map_err(|e| ReserveError {
        message: e.to_string(),
        code: None,
    })?;
    let path = spend_path().map_err(|message| ReserveError { message, code: None })?;
    commit_reservation(&path, &before, &json)
        .map(|()| {
            high_water_record(&path, spend.day, next_spent);
            (spend.day, res_id)
        })
        .map_err(|message| ReserveError { message, code: None })
}

/// 예약한 장부를 디스크까지 적는다. 실패면 Err — 호출자는 돈을 내보내지 않는다.
fn commit_reservation(path: &PathBuf, before: &str, after: &str) -> Result<(), String> {
    match crate::store::write_atomic_durable(path, after.as_bytes()) {
        Ok(()) => Ok(()),
        Err(crate::store::DurableError::NotWritten(e)) => Err(e),
        // 새 장부는 제자리인데 디스크까지 못 내렸다 — 예약 전으로 되돌리고 이 결제는 거절한다.
        // 되돌리기마저 실패하면 한도만 깎인 채 남는다(사용자에게 불리할 뿐 돈은 안 나간다).
        Err(crate::store::DurableError::NotDurable(e)) => {
            let _ = crate::store::write_atomic(path, before.as_bytes());
            Err(e)
        }
    }
}

fn write_spend_durable(path: &PathBuf, spend: &Spend) -> bool {
    let Ok(json) = serde_json::to_string_pretty(spend) else {
        return false;
    };
    match crate::store::write_atomic_durable(path, json.as_bytes()) {
        Ok(()) => {
            high_water_record(path, spend.day, spent_of(spend, "USDC"));
            true
        }
        Err(crate::store::DurableError::NotDurable(_)) => {
            // 파일 교체(rename)는 이미 완료됐으므로 디렉터리 동기화를 한 번 더 시도하고,
            // 고수위도 디스크의 실제 값과 맞춘다(어긋나면 남은 프로세스 내내 장부가 막힌다).
            let synced = path
                .parent()
                .map(|d| fs::File::open(d).and_then(|f| f.sync_all()).is_ok())
                .unwrap_or(false);
            high_water_record(path, spend.day, spent_of(spend, "USDC"));
            synced
        }
        Err(crate::store::DurableError::NotWritten(_)) => false,
    }
}

/// 프로세스 안에서 이미 서명에 묶인 예약 id 집합 — 같은 실행 중 직전 스냅숏이 되살아나
/// 이미 서명된 예약이 «미서명 예약» 으로 오인·회수되는 것을 막는다.
static BOUND_RES_IDS: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);

fn mark_reservation_bound(res_id: &str) {
    if res_id.is_empty() {
        return;
    }
    if let Ok(mut g) = BOUND_RES_IDS.lock() {
        let set = g.get_or_insert_with(std::collections::HashSet::new);
        if set.len() > 2048 {
            set.clear();
        }
        set.insert(res_id.to_string());
    }
}

fn is_reservation_bound(res_id: &str) -> bool {
    BOUND_RES_IDS
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.contains(res_id)))
        .unwrap_or(false)
}

/// 서명 직전 예약을 `"signing"` 또는 실제 서명 문자열로 묶는다 —
/// `"signing"` 이후에는 서명 전 크래시 자동 환불 대상에서 빠진다.
pub(crate) async fn bind_reservation(day: u64, res_id: &str, signature: &str) -> bool {
    let _g = SPEND_LOCK.lock().await;
    let Ok(path) = spend_path() else { return false };
    let Some(mut spend) = spend_for_reserve() else {
        return false;
    };
    if spend.day != day {
        return false;
    }
    let Some(r) = spend.reservations.iter_mut().find(|r| r.id == res_id) else {
        return false;
    };
    r.signature = signature.to_string();
    mark_reservation_bound(res_id);
    write_spend_durable(&path, &spend)
}

/// 서명 전/기록 실패 시 `reserve_spend` 로 선반영했던 특정 예약을 id 기준으로 되돌린다(디스크 동기화 포함).
pub(crate) async fn release_reservation(day: u64, res_id: &str) -> bool {
    let _g = SPEND_LOCK.lock().await;
    let Ok(path) = spend_path() else { return false };
    let Some(mut spend) = spend_for_reserve() else {
        return false;
    };
    if spend.day != day {
        return true; // 다른 날 → 이미 리셋됨
    }
    let Some(pos) = spend.reservations.iter().position(|r| r.id == res_id) else {
        return true; // 이미 해제됨
    };
    let removed = spend.reservations.remove(pos);
    let value = removed.amount.parse::<u128>().unwrap_or(0);
    let spent = spent_of(&spend, "USDC");
    set_spent(&mut spend, "USDC", spent.saturating_sub(value));
    write_spend_durable(&path, &spend)
}

/// 서명에 도달하지 못한 채(블록해시 대기 중 크래시 등) 2분 넘게 남은 미서명 예약을 회수한다.
/// 호출자는 진행 중인 승인이 없을 때만 부른다.
pub(crate) async fn recover_unsigned_reservations() {
    if !crate::store::app_lock_held() {
        return;
    }
    let _g = SPEND_LOCK.lock().await;
    let Ok(path) = spend_path() else { return };
    let Some(mut spend) = spend_for_reserve() else {
        return;
    };
    let now = now_secs();
    let mut reclaimed = 0u128;
    spend.reservations.retain(|r| {
        if r.signature.is_empty() && !is_reservation_bound(&r.id) && r.ts > 0 && now.saturating_sub(r.ts) >= 120 {
            reclaimed = reclaimed.saturating_add(r.amount.parse::<u128>().unwrap_or(0));
            false
        } else {
            true
        }
    });
    if reclaimed > 0 {
        let spent = spent_of(&spend, "USDC");
        set_spent(&mut spend, "USDC", spent.saturating_sub(reclaimed));
        let _ = write_spend_durable(&path, &spend);
    }
}

/// 체인 확인이 확정한 「돈이 안 나간 결제」의 한도를 **기록 하나당 한 번만** 돌려준다(디스크 동기화 포함).
/// `spend.tracked == true` 이면 앱이 직접 적어 둔 예약(`reservations`)과 서명이 일치할 때만, 그 예약의 금액만 돌려준다 —
/// 외부 프로세스가 내역 파일의 금액이나 `refund_due` 를 고쳐 한도를 늘리는 길을 막는다.
/// 반환 = **끝났나**: 돌려줬거나 돌려줄 게 없으면 true, 장부를 못 읽었거나 디스크까지 못 내려 다시 해야 하면 false.
pub(crate) async fn refund_once(token: &str, value: u128, day: u64, key: &str, signature: &str) -> bool {
    if !crate::store::app_lock_held() {
        return false;
    }
    let _g = SPEND_LOCK.lock().await;
    let Ok(path) = spend_path() else { return false };
    let Some(mut spend) = spend_for_reserve() else {
        return false;
    };
    if !apply_refund_once_sig(&mut spend, token, value, day, key, signature) {
        return true; // 날짜가 지났거나 이미 돌려줬거나 일치하는 예약이 없음 — 할 일 없음
    }
    write_spend_durable(&path, &spend)
}

/// `refund_once` 의 판단 (순수 — 테스트용).
#[cfg(test)]
fn apply_refund_once(spend: &mut Spend, token: &str, value: u128, day: u64, key: &str) -> bool {
    apply_refund_once_sig(spend, token, value, day, key, "")
}

fn apply_refund_once_sig(
    spend: &mut Spend,
    token: &str,
    value: u128,
    day: u64,
    key: &str,
    signature: &str,
) -> bool {
    if spend.day != day || key.is_empty() || spend.refunded.iter().any(|k| k == key) {
        return false;
    }
    if !signature.is_empty() && spend.refunded.iter().any(|k| k == signature) {
        return false;
    }
    let refund_amount = if spend.tracked {
        // 추적 장부: 앱이 직접 기록한 예약(서명 일치)을 우선 환불하고, 일치하는 예약이 없으면
        // 업그레이드 직전 미추적 사용액(`legacy_usdc`) 잔여분 안에서만 허용한다.
        let pos = if !signature.is_empty() {
            spend.reservations.iter().position(|r| r.signature == signature)
        } else {
            spend.reservations.iter().position(|r| r.id == key)
        };
        if let Some(idx) = pos {
            let removed = spend.reservations.remove(idx);
            removed.amount.parse::<u128>().unwrap_or(0)
        } else {
            let legacy = spend.legacy_usdc.parse::<u128>().unwrap_or(0);
            if value == 0 || legacy < value {
                return false;
            }
            spend.legacy_usdc = legacy.saturating_sub(value).to_string();
            value
        }
    } else {
        value
    };
    let spent = spent_of(spend, token);
    set_spent(spend, token, spent.saturating_sub(refund_amount));
    spend.refunded.push(key.to_string());
    if !signature.is_empty() && signature != key {
        spend.refunded.push(signature.to_string());
    }
    true
}

/// 설정에서 한도를 확인하지 못했다는 표시 — `settings::salvage_limits` 가 못 살린 칸에 넣는다. 빈 값이라 설정 화면의
/// 칸이 비어 보이고, 저장하려면 숫자를 넣어야 한다(검증이 빈 값을 거부한다).
pub(crate) const LIMIT_UNKNOWN: &str = "";

/// 결제 직전 한도 읽기 — 「모름」이면 막는다. 금액 파서와 따로 두는 이유: 빈 **금액**은 형식 오류지만 빈 **한도**는
/// 「설정을 못 읽었다」라 사람이 할 일이 다르다.
pub(crate) fn parse_limit_usdc(s: &str, dec: u8) -> Result<u128, String> {
    limit_known(s)?;
    parse_usdc_nonneg(s, dec)
}

fn limit_known(s: &str) -> Result<(), String> {
    if s.trim() == LIMIT_UNKNOWN {
        return Err(ts!(
            "설정에서 한도를 읽지 못해 결제를 막았습니다. 설정에서 한도를 다시 저장해 주십시오.",
            "Payments are blocked because your limits couldn't be read. Save your limits again in Settings."
        )
        .into());
    }
    Ok(())
}

/// USDC 금액/한도 문자열을 base unit 으로 파싱한다. **음수는 거부**한다(「-0」 은 0).
/// 규칙의 정본은 `policy::parse_amount`(MCP 와 같은 함수) — 여기는 사람에게 할 말만 고른다.
/// (옛 alloy `parse_units` 는 음수를 2의 보수 거대 수로, 넘친 소수 자리를 조용히 버려서 한도가 「무제한」으로 둔갑했다.)
pub(crate) fn parse_usdc_nonneg(s: &str, dec: u8) -> Result<u128, String> {
    use crate::policy::AmountError as E;
    crate::policy::parse_amount(s, dec).map_err(|e| match e {
        E::NotNumber => ts!("숫자로 입력해 주십시오", "Enter a number").to_string(),
        E::TooManyDecimals => tf!(
            "소수점 아래는 {dec}자리까지만 쓸 수 있습니다",
            "Use at most {dec} digits after the decimal point"
        ),
        E::TooLarge => ts!("금액이 너무 큽니다", "That amount is too large").to_string(),
        E::Negative => ts!(
            "음수 금액은 허용되지 않습니다",
            "A negative amount isn't allowed"
        )
        .to_string(),
    })
}

/// base unit → 십진수, 소수 자리를 다 채운다("1.000000"). 끝 0 을 지우려면 `policy::format_amount`.
fn format_units(v: u128, dec: u8) -> String {
    if dec == 0 {
        return v.to_string();
    }
    let base = 10u128.pow(dec as u32);
    format!("{}.{:0width$}", v / base, v % base, width = dec as usize)
}

/// 오늘 누적 사용액 장부. 금액은 USDC base unit(6자리) 십진 문자열. 옛 장부의 `eth` 칸은 읽을 때 무시한다.
/// `day`(UTC 일 단위)가 바뀌면 자동 리셋한다.
#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Spend {
    pub(crate) day: u64,
    pub(crate) usdc: String,
    /// 오늘 **체인 확인으로** 환불해 준 내역 기록의 열쇠 — 같은 기록을 두 번 돌려주지 않는 근거.
    /// 환불을 「내역 파일에 결말을 적었는가」에 매달면, 사본 둘(본 파일·보관 파일) 중 하나만 써지는 실패에서 두 번 주거나
    /// 영영 안 줬다. 장부 한 파일 안에서 「빼기」와 「적어 두기」를 같이 쓰므로 둘이 갈리지 않는다. 날이 바뀌면 같이 비워진다.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) refunded: Vec<String>,
    /// 앱이 기록한 개별 예약 목록(서명 전 크래시 복구 및 체인 환불 금액 검증용).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) reservations: Vec<Reservation>,
    /// 이 장부가 개별 예약 추적을 쓰는지(옛 장부 호환용).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) tracked: bool,
    /// 같은 날 추적 모드로 올라오기 전의 미추적 누적 사용액(해당 날 업그레이드 전 결제 환불 상한).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) legacy_usdc: String,
}

/// 프론트로 주는 오늘 사용액 (보기 좋은 십진수).
#[derive(Serialize)]
pub(crate) struct SpendView {
    usdc: String,
}

pub(crate) fn spend_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(chain_file("spend")))
}

/// 쓰기 경로(`SPEND_LOCK` 내부) 전용 오늘 장부 읽기 — 고수위를 확인하고 갱신한다.
fn spend_for_reserve() -> Option<Spend> {
    read_spend_checked(true)
}

/// 읽기 전용 미리보기(`get_today_spend`, `precheck_usdc`) — 고수위와 대조만 하고 절대 갱신하지 않는다.
fn spend_for_preview() -> Option<Spend> {
    read_spend_checked(false)
}

fn read_spend_checked(update_high_water: bool) -> Option<Spend> {
    let path = spend_path().ok()?;
    let today = current_day();
    let raw = match fs::read_to_string(&path) {
        Ok(t) => Some(Ok(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some(Err(())),
    };
    let mtime_day = fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() / 86_400);
    let judged = judge_spend(raw, mtime_day, today);
    if !high_water_check(&path, judged.as_ref(), today, update_high_water) {
        return None;
    }
    judged
}

/// `spend_for_reserve` 의 판단 (순수 — 테스트용). `raw` = None(파일 없음) | Ok(본문) | Err(있는데 못 읽음).
fn judge_spend(
    raw: Option<Result<String, ()>>,
    mtime_day: Option<u64>,
    today: u64,
) -> Option<Spend> {
    let fresh = Spend {
        day: today,
        usdc: "0".into(),
        ..Default::default()
    };
    let amount_ok = |v: &str| !v.trim().is_empty() && v.parse::<u128>().is_ok();
    let parsed = match raw {
        None => return Some(fresh),
        Some(Ok(t)) => serde_json::from_str::<Spend>(&t).ok().filter(|s| {
            amount_ok(&s.usdc)
                && (s.legacy_usdc.is_empty() || amount_ok(&s.legacy_usdc))
                && s.reservations.iter().all(|r| !r.id.is_empty() && amount_ok(&r.amount))
                && {
                    let sum: u128 = s
                        .reservations
                        .iter()
                        .filter_map(|r| r.amount.parse::<u128>().ok())
                        .fold(0u128, u128::saturating_add);
                    sum <= spent_of(s, "USDC")
                }
        }),
        Some(Err(())) => None,
    };
    match parsed {
        Some(s) if s.day == today => Some(s),
        // 과거 날 장부만 새 날로 넘긴다 — 미래 날(시계 역전)을 0 으로 초기화하면 시계 보정으로 하루 한도가 풀린다.
        Some(s) if s.day < today => Some(fresh),
        Some(_) => None,
        None if mtime_day.is_some_and(|d| d < today) => Some(fresh),
        None => None,
    }
}

/// 단일 + 일일 누적 한도를 검사한다 (체인에 보내기 전에). 통과하면 Ok.
/// 한도가 0이면 "무제한"으로 보고 그 검사를 건너뛴다.
#[cfg(test)]
pub(crate) fn enforce_caps(
    amount: u128,
    single_cap: u128,
    spent_today: u128,
    daily_cap: u128,
    unit: &str,
    decimals: u8,
) -> Result<(), String> {
    enforce_caps_detailed(amount, single_cap, spent_today, daily_cap, unit, decimals, false)
        .map_err(|e| e.message)
}

fn enforce_caps_detailed(
    amount: u128,
    single_cap: u128,
    spent_today: u128,
    daily_cap: u128,
    unit: &str,
    decimals: u8,
    precheck: bool,
) -> Result<(), ReserveError> {
    let prefix = if precheck { "precheck.limit" } else { "limit" };
    if single_cap != 0 && amount > single_cap {
        let s = crate::policy::format_amount(single_cap, decimals);
        return Err(ReserveError {
            message: tf!(
                "단일 거래 한도({s} {unit})를 초과했습니다",
                "Over the per-payment limit ({s} {unit})"
            ),
            code: Some(format!("reason:{prefix}.single|{s}|{unit}")),
        });
    }
    if daily_cap != 0 && spent_today.saturating_add(amount) > daily_cap {
        let remaining = daily_cap.saturating_sub(spent_today);
        let r = crate::policy::format_amount(remaining, decimals);
        return Err(ReserveError {
            message: tf!(
                "오늘 한도를 초과했습니다 — 남은 한도 {r} {unit}",
                "Over today's limit — {r} {unit} left"
            ),
            code: Some(format!("reason:{prefix}.daily|{r}|{unit}")),
        });
    }
    Ok(())
}

/// 오늘 누적 사용액을 보기 좋은 십진수로 돌려준다.
/// 🔴 장부를 못 읽으면 **오류**다 — 0 을 돌려주면 결제는 막히는데 화면은 「오늘 남은 한도」를 꽉 찬 값으로 보인다. 판정은 결제 검사와 같은 `spend_for_reserve`.
#[tauri::command]
pub(crate) fn get_today_spend() -> Result<SpendView, String> {
    let s = spend_for_preview().ok_or_else(|| {
        ts!(
            "오늘 쓴 금액 기록을 읽지 못했습니다.",
            "Couldn't read today's spending record."
        )
        .to_string()
    })?;
    let usdc_raw: u128 = s.usdc.parse().unwrap_or(0);
    Ok(SpendView {
        usdc: format_units(usdc_raw, active_chain().usdc_decimals),
    })
}

/// 승인 창에 보여 줄 한도 상황 — 전부 보기 좋은 십진수. 빈 값 = 그 한도 없음(0 = 무제한).
#[derive(Serialize, Debug, PartialEq)]
pub(crate) struct LimitRoom {
    /// 건당 한도.
    single: String,
    /// 일일 한도.
    daily: String,
    /// 오늘 이미 쓴 금액.
    spent: String,
    /// 이 결제를 하고 나면 오늘 남는 한도(일일 한도가 없으면 빈 값).
    left_after: String,
}

/// 한도 상황을 계산한다 (순수 — 테스트용). 한도를 넘으면 `enforce_caps` 와 같은 문구로 Err.
#[cfg(test)]
fn room_for(
    amount: u128,
    single: u128,
    daily: u128,
    spent: u128,
    decimals: u8,
) -> Result<LimitRoom, String> {
    room_for_detailed(amount, single, daily, spent, decimals).map_err(|e| e.message)
}

fn room_for_detailed(
    amount: u128,
    single: u128,
    daily: u128,
    spent: u128,
    decimals: u8,
) -> Result<LimitRoom, ReserveError> {
    enforce_caps_detailed(amount, single, spent, daily, "USDC", decimals, true)?;
    let fmt = |v: u128| crate::policy::format_amount(v, decimals);
    let cap = |v: u128| if v == 0 { String::new() } else { fmt(v) };
    Ok(LimitRoom {
        single: cap(single),
        daily: cap(daily),
        spent: fmt(spent),
        left_after: if daily == 0 {
            String::new()
        } else {
            fmt(daily.saturating_sub(spent.saturating_add(amount)))
        },
    })
}

/// 🔴 **승인 창 전 한도 검사**.
/// 예약하지 않고 **읽기만** 한다 — 실제 방어선은 여전히 서명 직전의 `reserve_spend` 다(그 사이 다른 결제가 끼면 거기서 막힌다).
/// 한도를 넘으면 `Over`, 한도·장부·금액을 못 읽으면 `Unreadable`(둘 다 서명 단계도 어차피 막는다). 둘을 가르는 건 AI·사람에게
/// 할 말이 달라서다 — 장부가 깨진 걸 «한도 초과» 라고 하면 원인을 잘못 안다.
#[derive(Debug, PartialEq)]
pub(crate) enum Precheck {
    Over { message: String, code: Option<String> },
    Unreadable { message: String, code: Option<String> },
}

pub(crate) fn precheck_usdc(amount_usdc: &str) -> Result<LimitRoom, Precheck> {
    let dec = active_chain().usdc_decimals;
    let amount = parse_usdc_nonneg(amount_usdc.trim(), dec).map_err(|message| Precheck::Unreadable {
        message,
        code: Some("reason:precheck.limit.invalid_amount".into()),
    })?;
    let settings = crate::settings::read_settings_for_active_chain();
    let parse_lim = |v: &str| {
        parse_limit_usdc(v, dec).map_err(|message| Precheck::Unreadable {
            message,
            code: Some("reason:precheck.limit.unreadable_setting".into()),
        })
    };
    let single = parse_lim(&settings.single_usdc)?;
    let daily = parse_lim(&settings.daily_usdc)?;
    let spend = spend_for_preview().map(Ok).unwrap_or_else(|| {
        Err(Precheck::Unreadable {
            message: ts!(
                "오늘 쓴 금액 장부를 읽지 못해 결제를 막았습니다. 한도를 지킬 수 없어서입니다 — 내일(UTC) 새 장부로 풀리거나, 파일을 고치면 됩니다.",
                "Couldn't read today's spending ledger, so the payment was blocked — the limits can't be enforced without it. It clears with a fresh ledger tomorrow (UTC), or once the file is fixed."
            )
            .to_string(),
            code: Some("reason:precheck.limit.unreadable_spend".into()),
        })
    })?;
    room_for_detailed(amount, single, daily, spent_of(&spend, "USDC"), dec).map_err(|e| Precheck::Over {
        message: e.message,
        code: e.code,
    })
}

/// 승인 창이 «건당 한도 · 오늘 남은 한도» 를 그리려고 부른다. 넘으면 Err(문구) — 그런 요청은 원래 창이 안 뜬다
/// (`ipc::refuse_over_limit`). 창이 뜬 뒤 다른 결제로 한도가 줄었으면 여기서 그 문구가 보이고, 서명 단계가 막는다.
#[tauri::command]
pub(crate) fn limit_room(amount: String) -> Result<LimitRoom, String> {
    precheck_usdc(&amount).map_err(|e| match e {
        Precheck::Over { message, .. } | Precheck::Unreadable { message, .. } => message,
    })
}

#[cfg(test)]
mod tests;

