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
