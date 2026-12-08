use super::*;
use std::fs;

const VALID_ADDR: &str = "FTJv216m3TxgSpVJK5sr7JfoXCuUB8Wsnmyb4D7Bciww";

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

    let bad_addr = sample_partner_json().replace(VALID_ADDR, "not-a-solana-addr");
    assert!(import_directory_partner(bad_addr).is_err());

    // 깨진 기존 파일을 덮어쓰지 않고 거절한다.
    fs::write(partners_path().unwrap(), "{corrupt").unwrap();
    assert!(import_directory_partner(sample_partner_json()).is_err());
    assert!(get_custom_directory().error.is_some());
}

#[test]
fn domain_judge_blocks_redirect_and_wallet_mismatch() {
    let body = format!(r#"{{"v":1,"name":"Marina Data","wallets":["{VALID_ADDR}"]}}"#);
    assert_eq!(judge_domain_body(200, &body, VALID_ADDR).state, "ok");
    assert_eq!(judge_domain_body(302, &body, VALID_ADDR).state, "redirect");
    assert_eq!(judge_domain_body(200, &body, "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk").state, "wallet");
    assert_eq!(judge_domain_body(404, "", VALID_ADDR).state, "missing");
}
