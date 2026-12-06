// 절약 — 같은 데이터를 두 번 사지 않게 한다.
//
//   - 응답 캐시: 결제하고 끝까지 받은 글자 응답을 판매자가 `Cache-Control: max-age` 로 허락한 동안만 보관한다.
//     그 사이 같은 URL(인자 없는 GET)을 다시 부르면 판매자에게 묻지도 않고 0원으로 돌려준다. 허락이 없으면
//     (헤더 없음·no-store·no-cache) 보관하지 않는다 — 신선도는 데이터를 아는 판매자가 정한다.
//     열쇠는 체인 · 지갑 계정 · AI · URL. 같은 AI 안에서는 **다른 프로젝트가 산 것도** 돌려주지만(그래서 프로젝트 영수증엔
//     처음 산 프로젝트의 결제만 남는다), **다른 AI 가 산 것은 돌려주지 않는다** — 내역(`get_history`)처럼 AI 끼리는 서로의 구매를
//     모른다. 같은 데이터라도 AI 마다 한 번씩 산다. 리다이렉트로 다른 주소가 판 내용은 보관하지 않는다.
//     만료된 파일은 다음 보관 때 같이 지운다.
//   - 절약 기록: 캐시가 답할 때마다 `savings[-체인].jsonl` 에 한 줄. GUI 가 «오늘 중복 n건 · x 절약» 으로 센다.
//   - 판매자별 빈도 한도: 같은 판매자에게 1분에 `SELLER_PER_MIN` 건을 넘게 결제하려 하면 승인 창 전에 멈춘다
//     (AI 가 같은 걸 되풀이 사는 고리를 끊는다). 돈의 상한은 여전히 GUI 의 한도·예산이 건다 — 이건 낭비 방지다.
//   - 판매자 토큰 계정(ATA) 확인 결과: «있음» 만 잠시 기억해 결제마다 RPC 두 번을 아낀다. «없음»·오류는 기억하지 않는다.
//
// 캐시는 돈이 나간 기록이 아니다 — 한도·예산·정산·내역에는 아무 영향이 없다.

use crate::fetch::FetchedBody;
use crate::policy::{self, SavingEntry};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 판매자가 더 길게 말해도 하루를 넘겨 보관하지 않는다.
pub const MAX_TTL_SECS: u64 = 24 * 3600;
/// 보관할 글자 응답의 상한(바이트) — 큰 응답은 파일로 저장되므로 여기 올 일이 드물다.
const MAX_CACHED_BYTES: usize = 512 * 1024;
/// 같은 판매자에게 1분 동안 낼 수 있는 결제 수.
pub const SELLER_PER_MIN: usize = 10;
/// 판매자 토큰 계정 «있음» 을 기억하는 시간.
const ATA_TTL: Duration = Duration::from_secs(10 * 60);

// ── Cache-Control ─────────────────────────────────────────────────────────────────────────────

/// `Cache-Control` 에서 보관해도 되는 초. 없거나 보관 금지면 None. `private` 는 이 지갑(한 사람의 캐시)엔 괜찮다.
/// `no-cache="필드"` 꼴도 금지로 본다(닫힌 쪽).
pub fn ttl_from_cache_control(v: Option<&str>) -> Option<u64> {
    let v = v?.to_ascii_lowercase();
    let mut max_age = None;
    for part in v.split(',').map(str::trim) {
        if part == "no-store" || part.starts_with("no-cache") {
            return None;
        }
        if let Some(n) = part.strip_prefix("max-age=") {
            max_age = n.trim_matches('"').parse::<u64>().ok();
        }
    }
    max_age.filter(|&n| n > 0).map(|n| n.min(MAX_TTL_SECS))
}

/// 응답 헤더 전체에서 — `Cache-Control` 이 여러 줄이면 합쳐 읽고, 이미 묵은 시간(`Age`)을 뺀다.
pub fn ttl_from_headers(h: &reqwest::header::HeaderMap) -> Option<u64> {
    let lines: Vec<&str> = h
        .get_all(reqwest::header::CACHE_CONTROL)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    if lines.is_empty() {
        return None;
    }
    let ttl = ttl_from_cache_control(Some(&lines.join(",")))?;
    let age = h
        .get(reqwest::header::AGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0);
    ttl.checked_sub(age).filter(|&n| n > 0)
}

// ── 응답 캐시 ─────────────────────────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CachedResponse {
    pub v: u32,
    pub chain_id: u64,
    /// 산 지갑 계정의 주소 — 다른 계정이 산 것은 돌려주지 않는다.
    pub account: String,
    /// 산 AI(사이드카의 `BUDU_AGENT`, 키 없는 연결은 빈 값) — 다른 AI 가 산 것은 돌려주지 않는다.
    /// 내역과 같은 원칙: AI 끼리는 서로의 구매를 모른다(같은 데이터라도 AI 마다 한 번씩 산다).
    #[serde(default)]
    pub agent: String,
    pub url: String,
    pub stored_at: u64,
    pub expires_at: u64,
    pub content_type: String,
    pub text: String,
    pub sha256: String,
    pub bytes: usize,
    /// 그때 낸 금액(USDC 십진수) — 캐시로 답하면 이만큼 아낀 것이다.
    pub amount: String,
    pub pay_to: String,
}

impl CachedResponse {
    pub fn body(&self) -> FetchedBody {
        FetchedBody {
            text: self.text.clone(),
            content_type: self.content_type.clone(),
            bytes: self.bytes,
            sha256: self.sha256.clone(),
            ..FetchedBody::default()
        }
    }
}

/// 캐시 열쇠 — 정규화한 URL(`reqwest::Url` 의 문자열)·활성 계정 주소·이 AI 의 이름.
#[derive(Clone, Debug, PartialEq)]
pub struct CacheKey {
    pub url: String,
    pub account: String,
    pub agent: String,
}

fn cache_dir() -> Result<PathBuf, String> {
    Ok(crate::wallet::budu_dir()?.join("cache"))
}

/// 캐시 파일 이름 = sha256(체인 ‖ 계정 ‖ AI ‖ URL) — URL 을 파일 이름에 그대로 두지 않는다.
fn cache_name(chain_id: u64, key: &CacheKey) -> String {
    use sha2::Digest as _;
    let mut h = sha2::Sha256::new();
    h.update(chain_id.to_le_bytes());
    h.update((key.account.len() as u64).to_le_bytes());
    h.update(key.account.as_bytes());
    h.update((key.agent.len() as u64).to_le_bytes());
    h.update(key.agent.as_bytes());
    h.update(key.url.as_bytes());
    let d = h.finalize();
    let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.json")
}

/// 보관할 만한 응답인가 — 정산 성공 · 끝까지 받음 · 글자 본문만(파일 저장·이미지는 보관 안 함).
pub fn storable(ok: bool, body: &FetchedBody) -> bool {
    ok && !body.incomplete
        && !body.save_failed
        && !body.save_pending
        && body.saved_file.is_empty()
        && body.saving_file.is_empty()
        && body.image.is_none()
        && body.bytes <= MAX_CACHED_BYTES
}

pub fn lookup_in(dir: &Path, chain_id: u64, key: &CacheKey, now: u64) -> Option<CachedResponse> {
    let path = dir.join(cache_name(chain_id, key));
    let c: CachedResponse = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    // 이름이 겹친 다른 URL·체인·계정·AI 면 쓰지 않는다. 만료된 건 지운다. v2(AI 칸 없음 — AI 끼리 공유하던 판)는 안 쓴다.
    if c.v != 3 || c.chain_id != chain_id || c.url != key.url || c.account != key.account || c.agent != key.agent {
        return None;
    }
    if now >= c.expires_at {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    Some(c)
}

pub fn store_in(dir: &Path, c: &CachedResponse) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(c).map_err(|e| e.to_string())?;
    let key = CacheKey {
        url: c.url.clone(),
        account: c.account.clone(),
        agent: c.agent.clone(),
    };
    crate::payment::write_atomic_pub(&dir.join(cache_name(c.chain_id, &key)), &bytes)
}

/// 만료됐거나 못 읽는 캐시 파일을 지운다 — 쿼리만 다른 URL 이 쌓여도 하루 넘게 남지 않게.
pub fn prune_in(dir: &Path, now: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        let keep = std::fs::read(&p)
            .ok()
            .and_then(|b| serde_json::from_slice::<CachedResponse>(&b).ok())
            .is_some_and(|c| now < c.expires_at);
        if !keep {
            let _ = std::fs::remove_file(&p);
        }
    }
}

pub fn lookup(chain_id: u64, key: &CacheKey) -> Option<CachedResponse> {
    lookup_in(&cache_dir().ok()?, chain_id, key, crate::payment::now_secs())
}

/// 결제한 응답을 보관한다. 실패해도 결제 결과엔 영향이 없다(다음에 다시 살 뿐).
pub fn store(chain_id: u64, key: &CacheKey, ttl: u64, body: &FetchedBody, amount: &str, pay_to: &str) {
    let now = crate::payment::now_secs();
    let c = CachedResponse {
        v: 3,
        chain_id,
        account: key.account.clone(),
        agent: key.agent.clone(),
        url: key.url.clone(),
        stored_at: now,
        expires_at: now + ttl.min(MAX_TTL_SECS),
        content_type: body.content_type.clone(),
        text: body.text.clone(),
        sha256: body.sha256.clone(),
        bytes: body.bytes,
        amount: amount.to_string(),
        pay_to: pay_to.to_string(),
    };
    if let Ok(dir) = cache_dir() {
        // 만료 파일 정리는 이 사이드카에서 한 시간에 한 번 — 보관마다 캐시 파일을 전부 읽지 않게.
        static LAST_PRUNE: Mutex<u64> = Mutex::new(0);
        let due = {
            let mut last = LAST_PRUNE.lock().unwrap_or_else(|p| p.into_inner());
            let due = *last == 0 || now >= *last + 3600 || now < *last;
            if due {
                *last = now;
            }
            due
        };
        if due {
            prune_in(&dir, now);
        }
        let _ = store_in(&dir, &c);
    }
}

// ── 절약 기록 ─────────────────────────────────────────────────────────────────────────────────

/// 절약 기록이 이만큼 커지면 이틀 안의 줄만 남기고 다시 쓴다(화면은 «오늘» 만 센다).
/// 다른 사이드카가 줄이는 순간에 덧붙인 줄은 잃을 수 있다 — 표시용 기록이라 잠금을 두지 않는다.
const SAVINGS_TRIM_BYTES: u64 = 256 * 1024;
const SAVINGS_KEEP_SECS: u64 = 2 * 24 * 3600;

pub fn append_saving_in(path: &Path, e: &SavingEntry) -> Result<(), String> {
    use std::io::Write as _;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() > SAVINGS_TRIM_BYTES) {
        if let Ok(text) = std::fs::read_to_string(path) {
            let since = e.ts.saturating_sub(SAVINGS_KEEP_SECS);
            let mut kept = String::new();
            for x in policy::read_savings_since(&text, since) {
                if let Ok(l) = serde_json::to_string(&x) {
                    kept.push_str(&l);
                    kept.push('\n');
                }
            }
            let _ = crate::payment::write_atomic_pub(path, kept.as_bytes());
        }
    }
    let mut line = serde_json::to_string(e).map_err(|e| e.to_string())?;
    line.push('\n');
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut f| f.write_all(line.as_bytes()))
        .map_err(|e| e.to_string())
}

fn safe_display_url(raw: &str) -> String {
    let Ok(mut u) = reqwest::Url::parse(raw) else {
        return raw.to_string();
    };
    let _ = u.set_username("");
    let _ = u.set_password(None);
    u.set_query(None);
    u.set_fragment(None);
    u.to_string()
}

pub fn record_saving(chain_id: u64, c: &CachedResponse, job: &str) {
    let e = SavingEntry {
        ts: crate::payment::now_secs(),
        url: policy::clip_resource(&safe_display_url(&c.url)),
        amount: c.amount.clone(),
        pay_to: c.pay_to.clone(),
        job: policy::clip_job(job),
        agent: crate::agent::agent_id().unwrap_or_default(),
    };
    if let Ok(dir) = crate::wallet::budu_dir() {
        let _ = append_saving_in(&dir.join(policy::savings_file_name(chain_id)), &e);
    }
}

// ── 판매자별 빈도 한도 ────────────────────────────────────────────────────────────────────────

/// 돈이 나갔거나 나갈 수 있는 x402 기록만 센다(거절·막힘·만료는 빼고).
fn counts_as_paid(status: &str) -> bool {
    matches!(status, "signed" | "settled" | "settle_failed" | "unknown")
}

/// 지난 60초 동안 이 판매자에게 낸 결제 수(내역 기준).
pub fn recent_to_seller(history: &[policy::HistoryEntry], pay_to: &str, now: u64) -> usize {
    history
        .iter()
        // `resource` 가 있는 줄 = x402 결제(«unknown» 은 직접 보내기에도 쓰는 상태라 섞이지 않게).
        .filter(|e| e.to == pay_to && !e.resource.is_empty() && e.ts + 60 > now && counts_as_paid(&e.status))
        .count()
}

pub fn seller_rate_exceeded(pay_to: &str) -> bool {
    let history = crate::wallet::read_history(policy::HISTORY_HOT_CAP);
    recent_to_seller(&history, pay_to, crate::payment::now_secs()) >= SELLER_PER_MIN
}

/// 특정 체인·계정 기준으로 지난 60초 동안 이 판매자에게 낸 결제 수가 상한을 넘었는지 검사한다.
/// 지갑 폴더를 읽지 못하면 닫힌 쪽(`true`)으로 막아 빈도 한도 우회를 차단한다.
pub fn seller_rate_exceeded_for(chain_id: u64, account_index: u32, owner: &str, pay_to: &str) -> bool {
    let Ok(dir) = crate::wallet::budu_dir() else {
        return true;
    };
    let base = policy::chain_file_name(chain_id, "history");
    let path = dir.join(policy::account_file_name(&base, account_index));
    let history = policy::read_sent_history_where(&path, policy::HISTORY_HOT_CAP, owner, |_| true);
    recent_to_seller(&history, pay_to, crate::payment::now_secs()) >= SELLER_PER_MIN
}

// ── 판매자 토큰 계정(ATA) ─────────────────────────────────────────────────────────────────────

type AtaKey = (u64, String, String);
static ATA_SEEN: Mutex<Option<HashMap<AtaKey, Instant>>> = Mutex::new(None);

pub fn ata_known(chain_id: u64, pay_to: &str, mint: &str) -> bool {
    let key = (chain_id, pay_to.to_string(), mint.to_string());
    let mut g = ATA_SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    match map.get(&key) {
        Some(t) if t.elapsed() < ATA_TTL => true,
        Some(_) => {
            map.remove(&key);
            false
        }
        None => false,
    }
}

pub fn remember_ata(chain_id: u64, pay_to: &str, mint: &str) {
    let mut g = ATA_SEEN.lock().unwrap_or_else(|p| p.into_inner());
    g.get_or_insert_with(HashMap::new)
        .insert((chain_id, pay_to.to_string(), mint.to_string()), Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("budu-saving-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn cache_control_rules() {
        assert_eq!(ttl_from_cache_control(None), None);
        assert_eq!(ttl_from_cache_control(Some("public, max-age=1800")), Some(1800));
        assert_eq!(ttl_from_cache_control(Some("private, Max-Age=900")), Some(900));
        assert_eq!(ttl_from_cache_control(Some("max-age=1800, no-store")), None);
        assert_eq!(ttl_from_cache_control(Some("no-cache")), None);
        assert_eq!(ttl_from_cache_control(Some("max-age=0")), None);
        assert_eq!(ttl_from_cache_control(Some("max-age=abc")), None);
        assert_eq!(ttl_from_cache_control(Some("max-age=999999")), Some(MAX_TTL_SECS));
        assert_eq!(ttl_from_cache_control(Some(r#"max-age=60, no-cache="set-cookie""#)), None);
    }

    #[test]
    fn headers_join_lines_and_subtract_age() {
        use reqwest::header::{HeaderMap, HeaderValue, AGE, CACHE_CONTROL};
        let mut h = HeaderMap::new();
        h.append(CACHE_CONTROL, HeaderValue::from_static("max-age=3600"));
        assert_eq!(ttl_from_headers(&h), Some(3600));
        h.insert(AGE, HeaderValue::from_static("600"));
        assert_eq!(ttl_from_headers(&h), Some(3000));
        h.insert(AGE, HeaderValue::from_static("4000"));
        assert_eq!(ttl_from_headers(&h), None, "이미 묵음");
        h.remove(AGE);
        h.append(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        assert_eq!(ttl_from_headers(&h), None, "두 번째 줄의 no-store");
        assert_eq!(ttl_from_headers(&HeaderMap::new()), None);
    }

    fn key(url: &str, account: &str) -> CacheKey {
        CacheKey {
            url: url.into(),
            account: account.into(),
            agent: "claude-code".into(),
        }
    }

    fn sample(url: &str, expires_at: u64) -> CachedResponse {
        CachedResponse {
            v: 3,
            chain_id: 103,
            account: "ACC".into(),
            agent: "claude-code".into(),
            url: url.into(),
            stored_at: 100,
            expires_at,
            content_type: "application/json".into(),
            text: "{\"a\":1}".into(),
            sha256: "ab".into(),
            bytes: 7,
            amount: "0.01".into(),
            pay_to: "P".into(),
        }
    }

    #[test]
    fn cache_roundtrip_expiry_and_chain() {
        let d = tmp("cache");
        let c = sample("http://localhost:4021/wave", 200);
        store_in(&d, &c).unwrap();
        let k = key("http://localhost:4021/wave", "ACC");
        assert_eq!(lookup_in(&d, 103, &k, 150), Some(c.clone()));
        assert_eq!(lookup_in(&d, 101, &k, 150), None, "다른 체인");
        assert_eq!(lookup_in(&d, 103, &key("http://localhost:4021/tide", "ACC"), 150), None, "다른 URL");
        assert_eq!(lookup_in(&d, 103, &key("http://localhost:4021/wave", "OTHER"), 150), None, "다른 계정");
        let codex = CacheKey { agent: "codex".into(), ..key("http://localhost:4021/wave", "ACC") };
        assert_eq!(lookup_in(&d, 103, &codex, 150), None, "다른 AI 가 산 것");
        let keyless = CacheKey { agent: String::new(), ..key("http://localhost:4021/wave", "ACC") };
        assert_eq!(lookup_in(&d, 103, &keyless, 150), None, "키 없는 연결도 남");
        assert_eq!(lookup_in(&d, 103, &k, 200), None, "만료");
        assert!(!d.join(cache_name(103, &k)).exists(), "만료된 건 지운다");
        // 다른 URL 의 만료 파일은 정리 때 지운다.
        store_in(&d, &sample("http://x/1", 50)).unwrap();
        store_in(&d, &sample("http://x/2", 300)).unwrap();
        prune_in(&d, 100);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "만료된 x/1 은 지워졌다");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_complete_text_bodies_are_storable() {
        let ok = FetchedBody { text: "x".into(), bytes: 1, ..FetchedBody::default() };
        assert!(storable(true, &ok));
        assert!(!storable(false, &ok), "정산 실패");
        assert!(!storable(true, &FetchedBody { incomplete: true, ..ok.clone() }));
        assert!(!storable(true, &FetchedBody { saved_file: "/f".into(), ..ok.clone() }));
        assert!(!storable(true, &FetchedBody { save_pending: true, ..ok.clone() }));
        assert!(!storable(true, &FetchedBody { bytes: MAX_CACHED_BYTES + 1, ..ok }));
    }

    #[test]
    fn savings_lines_append() {
        let d = tmp("savings");
        let p = d.join("savings.jsonl");
        let e = SavingEntry { ts: 9, url: "u".into(), amount: "0.01".into(), ..SavingEntry::default() };
        append_saving_in(&p, &e).unwrap();
        append_saving_in(&p, &e).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(policy::read_savings_since(&text, 0).len(), 2);
        // 커지면 이틀 안의 줄만 남긴다.
        let old = SavingEntry { ts: 1, url: "x".repeat(1000), amount: "0.01".into(), ..SavingEntry::default() };
        let mut big = String::new();
        for _ in 0..300 {
            big.push_str(&serde_json::to_string(&old).unwrap());
            big.push('\n');
        }
        std::fs::write(&p, big).unwrap();
        let now = SavingEntry { ts: SAVINGS_KEEP_SECS + 10, ..e };
        append_saving_in(&p, &now).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(policy::read_savings_since(&text, 0).len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn seller_rate_counts_only_recent_paid() {
        let e = |to: &str, ts: u64, st: &str| policy::HistoryEntry {
            to: to.into(),
            ts,
            status: st.into(),
            resource: "http://seller/x".into(),
            ..policy::HistoryEntry::default()
        };
        let h = vec![
            e("S", 1000, "settled"),
            e("S", 990, "signed"),
            e("S", 1000, "blocked"),
            e("T", 1000, "settled"),
            e("S", 900, "settled"),
            // 직접 보내기의 «unknown» 은 x402 횟수가 아니다.
            policy::HistoryEntry { resource: String::new(), ..e("S", 1000, "unknown") },
        ];
        assert_eq!(recent_to_seller(&h, "S", 1010), 2);
    }

    #[test]
    fn ata_memory_is_per_key() {
        assert!(!ata_known(103, "A", "M"));
        remember_ata(103, "A", "M");
        assert!(ata_known(103, "A", "M"));
        assert!(!ata_known(101, "A", "M"));
        assert!(!ata_known(103, "B", "M"));
    }
}
