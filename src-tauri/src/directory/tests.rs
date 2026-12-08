use super::*;
use std::fs;
use std::net::IpAddr;

const VALID_ADDR: &str = "FTJv216m3TxgSpVJK5sr7JfoXCuUB8Wsnmyb4D7Bciww";
const VALID_DEVNET: &str = "Fu3EW25qJEQPpmCt97UqjBuEYdkkkfmxqVN8RXJxq6ei";

fn sample_partner_json() -> String {
    serde_json::json!({
        "v": 1,
        "providers": [{
            "id": "sg-ais-partner",
            "name": "싱가포르 AIS 파트너",
            "name_en": "Singapore AIS Partner",
            "operator": "Marina Data",
            "country_code": "sg",
            "port_code": "sgsin",
            "port_label": "싱가포르항 · SG",
            "port_label_en": "Singapore · SG",
            "base_url": "https://ais.example.com/",
            "org_domain": "https://ais.example.com/",
            "pay_on_success": true,
            "pay_to": { "mainnet": VALID_ADDR },
            "endpoints": [
                {
                    "path": "/ais/vessel",
                    "title": "실시간 선박 위치",
                    "title_en": "Live vessel position",
                    "price_usdc": "$0.15",
                    "billing_mode": "partner_api",
                    "fresh_secs": 300,
                    "source_label": "Marina AIS"
                }
            ]
        }]
    })
    .to_string()
}

#[test]
fn import_normalizes_saves_updates_and_removes() {
    let _d = crate::store::test_dir::use_temp("directory-partners");
    assert!(get_custom_directory().providers.is_empty());

    let saved = import_directory_partner(sample_partner_json()).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].country_code, "SG");
    assert_eq!(saved[0].port_code, "SGSIN");
    assert_eq!(saved[0].org_domain, "ais.example.com");
    assert_eq!(saved[0].endpoints[0].price_usdc, "0.15");

    let list = get_custom_directory();
    assert!(list.error.is_none());
    assert_eq!(list.providers.len(), 1);

    let after = remove_directory_partner("sg-ais-partner".into()).unwrap();
    assert!(after.is_empty());
}

#[test]
fn rejects_builtin_overwrite_bad_url_bad_addr_and_corrupt_file() {
    let _d = crate::store::test_dir::use_temp("directory-reject");

    let builtin_attack = sample_partner_json().replace("sg-ais-partner", "budu-port-krpus");
    assert!(import_directory_partner(builtin_attack).is_err());

    let http_attack = sample_partner_json().replace("https://ais.example.com/", "http://ais.example.com");
    assert!(import_directory_partner(http_attack).is_err());

    // 메인넷 + 데브넷 둘 다 있는 공급사는 HTTP 루프백 불가, 데브넷 전용만 허용
    let dual_loopback = serde_json::json!({
        "id": "dual-net",
        "name": "Dual",
        "country_code": "KR",
        "port_code": "KRPUS",
        "port_label": "부산",
        "base_url": "http://127.0.0.1:4021",
        "pay_to": { "mainnet": VALID_ADDR, "devnet": VALID_DEVNET },
        "endpoints": [{ "path": "/x", "title": "X", "price_usdc": "0.01" }]
    })
    .to_string();
    assert!(import_directory_partner(dual_loopback).is_err());

    let dev_only_loopback = serde_json::json!({
        "id": "dev-only",
        "name": "Dev Only",
        "country_code": "KR",
        "port_code": "KRPUS",
        "port_label": "부산",
        "base_url": "http://127.0.0.1:4021",
        "pay_to": { "devnet": VALID_DEVNET },
        "endpoints": [{ "path": "/x", "title": "X", "price_usdc": "0.01" }]
    })
    .to_string();
    assert!(import_directory_partner(dev_only_loopback).is_ok());

    let bad_addr = sample_partner_json().replace(VALID_ADDR, "not-a-solana-addr");
    assert!(import_directory_partner(bad_addr).is_err());

    // 구문 손상 기존 파일을 덮어쓰지 않고 거절한다.
    fs::write(partners_path().unwrap(), "{corrupt").unwrap();
    assert!(import_directory_partner(sample_partner_json()).is_err());
    assert!(get_custom_directory().error.is_some());
}

#[test]
fn rejects_semantically_corrupt_stored_file_and_oversized_write() {
    let _d = crate::store::test_dir::use_temp("directory-semantic");

    // 의미상 손상(중복 ID) 파일은 읽기·가져오기·삭제 모두 거절하고 원본을 보존한다.
    let dup = serde_json::json!([
        {
            "id": "dup-1", "name": "A", "country_code": "KR", "port_code": "KRPUS", "port_label": "부산",
            "base_url": "https://a.example", "pay_to": { "mainnet": VALID_ADDR },
            "endpoints": [{ "path": "/a", "title": "A", "price_usdc": "0.01" }]
        },
        {
            "id": "DUP-1", "name": "B", "country_code": "KR", "port_code": "KRPUS", "port_label": "부산",
            "base_url": "https://b.example", "pay_to": { "mainnet": VALID_ADDR },
            "endpoints": [{ "path": "/b", "title": "B", "price_usdc": "0.01" }]
        }
    ])
    .to_string();
    fs::write(partners_path().unwrap(), &dup).unwrap();
    assert!(get_custom_directory().error.is_some());
    assert!(import_directory_partner(sample_partner_json()).is_err());
    assert!(remove_directory_partner("dup-1".into()).is_err());
    assert_eq!(fs::read_to_string(partners_path().unwrap()).unwrap(), dup);

    // 쓰기 크기 상한 초과 시 기존 파일 보존
    fs::remove_file(partners_path().unwrap()).unwrap();
    let saved = import_directory_partner(sample_partner_json()).unwrap();
    let before = fs::read_to_string(partners_path().unwrap()).unwrap();
    assert!(write_partners_checked(&saved, 64).is_err());
    assert_eq!(fs::read_to_string(partners_path().unwrap()).unwrap(), before);
}

#[test]
fn global_ip_filter_blocks_private_loopback_link_local_and_mapped() {
    for blocked in [
        "127.0.0.1",
        "10.0.0.1",
        "172.16.0.1",
        "192.168.1.10",
        "169.254.169.254",
        "100.64.0.1",
        "198.18.0.1",
        "192.0.0.1",
        "192.88.99.1",
        "0.0.0.0",
        "::1",
        "fc00::1",
        "fe80::1",
        "64:ff9b::10.0.0.1",
        "64:ff9b:1::1",
        "100::1",
        "2001:db8::1",
        "2001::1",
        "2002:7f00:1::1",
        "3fff::1",
        "::ffff:127.0.0.1",
        "::ffff:1.1.1.1",
    ] {
        let ip: IpAddr = blocked.parse().unwrap();
        assert!(!is_global_ip(ip), "expected blocked: {blocked}");
    }
    for allowed in ["1.1.1.1", "185.199.108.153", "2606:4700:4700::1111"] {
        let ip: IpAddr = allowed.parse().unwrap();
        assert!(is_global_ip(ip), "expected allowed: {allowed}");
    }
}

#[test]
fn domain_judge_blocks_redirect_and_wallet_mismatch() {
    let body = format!(r#"{{"v":1,"name":"Marina Data","wallets":["{VALID_ADDR}"]}}"#);
    assert_eq!(judge_domain_body(200, &body, VALID_ADDR).state, "ok");
    assert_eq!(judge_domain_body(302, &body, VALID_ADDR).state, "redirect");
    assert_eq!(judge_domain_body(200, &body, "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk").state, "wallet");
    assert_eq!(judge_domain_body(404, "", VALID_ADDR).state, "missing");
}
