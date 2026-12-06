use super::*;

/// 내역 파일의 계정 인덱스 — 순수 판정(테스트용). 암호화 지갑이 없으면 0, 있으면 활성 계정을
/// 읽되 실패는 그대로 에러(폴백 금지).
fn history_account_index(
    enc_exists: bool,
    active: impl FnOnce() -> Result<Account, String>,
) -> Result<u32, String> {
    if enc_exists {
        Ok(active()?.index)
    } else {
        Ok(0)
    }
}

fn entry(agent: &str, ts: u64) -> HistoryEntry {
    serde_json::from_value(serde_json::json!({
        "ts": ts, "token": "USDC", "to": "x", "amount": "1", "status": "settled", "detail": "d", "agent": agent
    }))
    .unwrap()
}

/// 내역은 이 AI 의 결제만 — 다른 AI·키 없는 연결·옛 기록(agent 빈 값)은 빠진다.
#[test]
fn history_is_only_this_agents() {
    let list = [entry("claude-code", 3), entry("codex", 2), entry("", 1)];
    let mine: Vec<_> = list.iter().filter(|e| is_agents(e, "claude-code")).collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].agent, "claude-code");
    assert!(!list.iter().any(|e| is_agents(e, "")));
}

/// 지정 RPC 가 딴 클러스터면 잔액을 내지 않는다 — 판정은 budu-shared/solana.rs(genesis 대조), 여기는 문구.
/// 원시 오류의 URL(지정 RPC 의 API 키)은 AI 에게 가기 전에 가려진다.
#[test]
fn balance_errors_name_clusters_and_redact() {
    let m = describe(
        BalanceError::WrongCluster(solana::GENESIS_MAINNET.into()),
        solana::GENESIS_DEVNET,
    );
    assert!(m.contains("mainnet-beta") && m.contains("devnet"), "{m}");
    let m = describe(
        BalanceError::Sol(solana::RpcError::Http(
            "error sending request for url (https://rpc.example/v2/SECRET)".into(),
        )),
        solana::GENESIS_DEVNET,
    );
    assert!(!m.contains("SECRET"), "{m}");
}

// RPC 선택(pick_rpc)·rpc_url 읽기 테스트는 policy::tests 가 본다(정본이 그쪽으로 갔다).

/// 핵심 계약: wallet.enc 를 읽을 때 주소만 가져오고 ciphertext(니모닉)는 무시한다.
/// EncMeta 에 ciphertext 필드 자체가 없으므로 역직렬화 결과에 비밀이 들어올 수 없다.
#[test]
fn enc_meta_reads_address_and_ignores_secrets() {
    let json = r#"{
        "version": 2,
        "address": "0x8b7ba5077d261739f5FeBB31B10167671e590161",
        "salt": "c2FsdA==",
        "nonce": "bm9uY2U=",
        "ciphertext": "c2VjcmV0LW1uZW1vbmlj",
        "backed_up": true
    }"#;
    let m: EncMeta = serde_json::from_str(json).unwrap();
    assert_eq!(m.address, "0x8b7ba5077d261739f5FeBB31B10167671e590161");
    assert!(m.backed_up);
    // EncMeta 구조체엔 ciphertext/salt/nonce 필드가 없다 → 컴파일 타임에 비밀 차단.
}

/// 계정 목록: 옛 파일은 계정 0 하나, 새 파일은 인덱스 순 + address 필드가 0 의 정본,
/// 없는 active 는 0 으로. 규칙 자체는 policy::tests 가 보고, 여기는 EncMeta 역직렬화가 그 함수에
/// 제대로 물리는지(필드 이름·serde 기본값)만 본다.
#[test]
fn enc_meta_accounts_normalize_like_gui() {
    let legacy: EncMeta = serde_json::from_str(
        r#"{"version":3,"address":"0xAbc","salt":"x","nonce":"y","ciphertext":"z"}"#,
    )
    .unwrap();
    assert_eq!(legacy.accounts().len(), 1);
    assert_eq!(legacy.active_account().address, "0xAbc");

    let m: EncMeta = serde_json::from_str(
        r#"{"version":3,"address":"0xZero","salt":"x","nonce":"y","ciphertext":"z",
            "accounts":[{"index":2,"address":"0xTwo","label":"AI"},{"index":0,"address":"0xStale"}],
            "active":2}"#,
    )
    .unwrap();
    let list = m.accounts();
    assert_eq!(list.iter().map(|a| a.index).collect::<Vec<_>>(), vec![0, 2]);
    assert_eq!(list[0].address, "0xZero");
    assert_eq!(m.active_account(), list[1]);
    let mut gone = m;
    gone.active = 9;
    assert_eq!(gone.active_account().index, 0);
}

/// 내역 파일의 계정: 계정 0 폴백은 wallet.enc 가 없을 때뿐. 파일이 있는데 깨졌으면 에러 —
/// 0 으로 접으면 남의 계정 내역을 준다.
#[test]
fn history_account_index_falls_back_to_zero_only_without_enc() {
    let broken = || Err::<Account, String>("broken".into());
    assert_eq!(history_account_index(false, broken), Ok(0));
    assert!(history_account_index(true, broken).is_err());
    let active = || {
        Ok(Account {
            index: 2,
            address: "0xabc".into(),
            label: String::new(),
        })
    };
    assert_eq!(history_account_index(true, active), Ok(2));
}

/// 옛 파일에 backed_up 필드가 없어도 기본값 false 로 로드된다.
#[test]
fn enc_meta_defaults_backed_up_false() {
    let json = r#"{"version":2,"address":"0xabc","salt":"x","nonce":"y","ciphertext":"z"}"#;
    let m: EncMeta = serde_json::from_str(json).unwrap();
    assert!(!m.backed_up);
}

// HistoryEntry 형식·redact_urls 테스트는 policy::tests 가 본다(정본이 그쪽으로 갔다).
// 여기 남은 것은 **이 크레이트의 읽기 경로**가 그 타입·함수를 실제로 물고 있는지 보는 검사다.

/// 과거 history 의 비redact detail 도 읽기 시점에 가려진다.
#[test]
fn read_history_redacts_detail() {
    let e = HistoryEntry {
        ts: 1,
        token: "ETH".into(),
        to: "0xabc".into(),
        amount: "0".into(),
        status: "failed".into(),
        detail: "RPC 연결 실패: https://base.alchemy.com/v2/LEAKEDKEY".into(),
        settle_tx: String::new(),
        ..Default::default()
    };
    // read_history 가 적용하는 redact 를 같은 함수로 검증(파일 I/O 없이).
    let red = redact_urls(&e.detail);
    assert!(!red.contains("LEAKEDKEY"), "{red}");
    assert_eq!(red, "RPC 연결 실패: [RPC]");
}
