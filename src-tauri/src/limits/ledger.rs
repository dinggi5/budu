// 일일 사용액 장부(~/.budu/spend.json) 파일 읽기/쓰기, 고수위, 예약 id 추적.

use super::*;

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

pub(super) fn high_water_record(path: &std::path::Path, day: u64, spent: u128) {
    let mut g = HIGH_WATER.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashMap::new)
        .insert(path.to_path_buf(), (day, spent));
}

pub(super) fn new_reservation_id() -> String {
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

/// 일일 한도 장부(spend.json) 직렬화 락. read-check-write 를 하나의 임계영역으로 묶어, 동시 결제가
/// 같은 누적액을 보고 둘 다 통과(일일 한도 우회)하는 경합을 막는다. **락은 빠른 파일 I/O 구간만**
/// 잡는다 — 느린/멈춘 RPC 가 모든 결제를 전역 정지시키지 않게, 네트워크 전송은 락 밖에서.
/// std Mutex 는 .await 를 못 넘으므로 tokio 비동기 Mutex 를 쓴다.
pub(super) static SPEND_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 오늘 장부에서 누적액(base unit)을 읽는다. 부두가 내보내는 돈은 USDC 하나다 — `token` 은 부르는 쪽의 표시용.
pub(super) fn spent_of(spend: &Spend, _token: &str) -> u128 {
    spend.usdc.parse().unwrap_or(0)
}

/// 누적액을 설정한다.
pub(super) fn set_spent(spend: &mut Spend, _token: &str, v: u128) {
    spend.usdc = v.to_string();
}

pub(crate) fn spend_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join(chain_file("spend")))
}

/// 쓰기 경로(`SPEND_LOCK` 내부) 전용 오늘 장부 읽기 — 고수위를 확인하고 갱신한다.
pub(super) fn spend_for_reserve() -> Option<Spend> {
    read_spend_checked(true)
}

/// 읽기 전용 미리보기(`get_today_spend`, `precheck_usdc`) — 고수위와 대조만 하고 절대 갱신하지 않는다.
pub(super) fn spend_for_preview() -> Option<Spend> {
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
pub(super) fn judge_spend(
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
                && s.reservations
                    .iter()
                    .all(|r| !r.id.is_empty() && amount_ok(&r.amount))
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

/// 예약한 장부를 디스크까지 적는다. 실패면 Err — 호출자는 돈을 내보내지 않는다.
pub(super) fn commit_reservation(path: &PathBuf, before: &str, after: &str) -> Result<(), String> {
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

pub(super) fn write_spend_durable(path: &PathBuf, spend: &Spend) -> bool {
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

pub(super) fn mark_reservation_bound(res_id: &str) {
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

pub(super) fn is_reservation_bound(res_id: &str) -> bool {
    BOUND_RES_IDS
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.contains(res_id)))
        .unwrap_or(false)
}
