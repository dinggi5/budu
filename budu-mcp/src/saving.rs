// 절약 — 같은 데이터를 두 번 사지 않게 한다.
//
//   - 응답 캐시: 결제하고 끝까지 받은 글자 응답을 판매자가 `Cache-Control: max-age` 로 허락한 동안만 보관한다.
//     그 사이 같은 URL(인자 없는 GET)을 다시 부르면 판매자에게 묻지도 않고 0원으로 돌려준다. 허락이 없으면
//     (헤더 없음·no-store·no-cache) 보관하지 않는다 — 신선도는 데이터를 아는 판매자가 정한다.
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
pub fn ttl_from_cache_control(v: Option<&str>) -> Option<u64> {
    let v = v?.to_ascii_lowercase();
    let mut max_age = None;
    for part in v.split(',').map(str::trim) {
        if part == "no-store" || part == "no-cache" {
            return None;
        }
        if let Some(n) = part.strip_prefix("max-age=") {
            max_age = n.trim_matches('"').parse::<u64>().ok();
        }
    }
    max_age.filter(|&n| n > 0).map(|n| n.min(MAX_TTL_SECS))
}

// ── 응답 캐시 ─────────────────────────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CachedResponse {
    pub v: u32,
    pub chain_id: u64,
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

fn cache_dir() -> Result<PathBuf, String> {
    Ok(crate::wallet::budu_dir()?.join("cache"))
}

/// 캐시 파일 이름 = sha256(체인 ‖ URL) — URL 을 파일 이름에 그대로 두지 않는다.
fn cache_name(chain_id: u64, url: &str) -> String {
    use sha2::Digest as _;
    let mut h = sha2::Sha256::new();
    h.update(chain_id.to_le_bytes());
    h.update(url.as_bytes());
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

pub fn lookup_in(dir: &Path, chain_id: u64, url: &str, now: u64) -> Option<CachedResponse> {
    let path = dir.join(cache_name(chain_id, url));
    let c: CachedResponse = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    // 이름이 겹친 다른 URL·체인이면 쓰지 않는다. 만료된 건 지운다.
    if c.v != 1 || c.chain_id != chain_id || c.url != url {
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
    crate::payment::write_atomic_pub(&dir.join(cache_name(c.chain_id, &c.url)), &bytes)
}

pub fn lookup(chain_id: u64, url: &str) -> Option<CachedResponse> {
    lookup_in(&cache_dir().ok()?, chain_id, url, crate::payment::now_secs())
}

/// 결제한 응답을 보관한다. 실패해도 결제 결과엔 영향이 없다(다음에 다시 살 뿐).
pub fn store(chain_id: u64, url: &str, ttl: u64, body: &FetchedBody, amount: &str, pay_to: &str) {
    let now = crate::payment::now_secs();
    let c = CachedResponse {
        v: 1,
        chain_id,
        url: url.to_string(),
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
        let _ = store_in(&dir, &c);
    }
}

// ── 절약 기록 ─────────────────────────────────────────────────────────────────────────────────

pub fn append_saving_in(path: &Path, e: &SavingEntry) -> Result<(), String> {
    use std::io::Write as _;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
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

pub fn record_saving(chain_id: u64, c: &CachedResponse, job: &str) {
    let e = SavingEntry {
        ts: crate::payment::now_secs(),
        url: policy::clip_resource(&c.url),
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
        .filter(|e| e.to == pay_to && e.ts + 60 > now && counts_as_paid(&e.status))
        .count()
}

pub fn seller_rate_exceeded(pay_to: &str) -> bool {
    let history = crate::wallet::read_history(policy::HISTORY_HOT_CAP);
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
    }

    fn sample(url: &str, expires_at: u64) -> CachedResponse {
        CachedResponse {
            v: 1,
            chain_id: 103,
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
        assert_eq!(lookup_in(&d, 103, "http://localhost:4021/wave", 150), Some(c.clone()));
        assert_eq!(lookup_in(&d, 101, "http://localhost:4021/wave", 150), None, "다른 체인");
        assert_eq!(lookup_in(&d, 103, "http://localhost:4021/tide", 150), None, "다른 URL");
        assert_eq!(lookup_in(&d, 103, "http://localhost:4021/wave", 200), None, "만료");
        assert!(!d.join(cache_name(103, &c.url)).exists(), "만료된 건 지운다");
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
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn seller_rate_counts_only_recent_paid() {
        let e = |to: &str, ts: u64, st: &str| policy::HistoryEntry {
            to: to.into(),
            ts,
            status: st.into(),
            ..policy::HistoryEntry::default()
        };
        let h = vec![
            e("S", 1000, "settled"),
            e("S", 990, "signed"),
            e("S", 1000, "blocked"),
            e("T", 1000, "settled"),
            e("S", 900, "settled"),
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
