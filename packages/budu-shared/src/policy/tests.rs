use super::*;

/// 한도 금액 — 부호·끝 0·넘친 소수·너무 긴 정수. GUI 와 MCP 가 이 한 함수로 읽는다.
#[test]
fn amount_parse_and_format() {
    use AmountError::*;
    assert_eq!(parse_amount("5", 6), Ok(5_000_000));
    assert_eq!(parse_amount(" .5 ", 6), Ok(500_000));
    assert_eq!(parse_amount("1.000000", 6), Ok(1_000_000));
    assert_eq!(parse_amount("1.0000000", 6), Ok(1_000_000));
    assert_eq!(parse_amount("+1", 6), Ok(1_000_000));
    assert_eq!(parse_amount("-0.00", 6), Ok(0));
    assert_eq!(parse_amount("007", 6), Ok(7_000_000));
    for bad in ["", ".", "+-1", "--0", "1e3", "abc", "1,000", "1_000", "1.2.3"] {
        assert_eq!(parse_amount(bad, 6), Err(NotNumber), "{bad}");
    }
    assert_eq!(parse_amount("1.0000001", 6), Err(TooManyDecimals));
    assert_eq!(parse_amount("-1", 6), Err(Negative));
    assert_eq!(parse_amount(&"9".repeat(33), 6), Err(TooLarge));
    assert!(parse_amount(&"9".repeat(32), 6).is_ok());
    assert_eq!(format_amount(19_750_000, 6), "19.75");
    assert_eq!(format_amount(20_000_000, 6), "20");
    assert_eq!(format_amount(1, 6), "0.000001");
    assert_eq!(format_amount(0, 6), "0");
    for d in [DEFAULT_SINGLE_USDC, DEFAULT_DAILY_USDC, DEFAULT_AUTO_APPROVE_USDC] {
        assert!(parse_amount(d, 6).is_ok());
    }
}

/// 작업 이름표는 숨은 문자를 버리고 공백을 접고 80자에서 자른다.
#[test]
fn clip_job_cleans_and_caps() {
    assert_eq!(clip_job("  HMM 오슬로호\t 12/18  부산 입항 "), "HMM 오슬로호 12/18 부산 입항");
    assert_eq!(clip_job("오슬로\u{202E}호\u{200B}"), "오슬로호");
    assert_eq!(clip_job("\n\r "), "");
    assert_eq!(clip_job(&"가".repeat(200)).chars().count(), MAX_JOB_CHARS);
}

/// 새 칸(job·valid_until·undelivered)은 옛 기록에 없어도 읽히고, 빈 값은 쓰지 않는다.
#[test]
fn history_entry_new_fields_are_optional() {
    let old: HistoryEntry = serde_json::from_str(r#"{"ts":1,"token":"USDC","to":"a","amount":"1","status":"signed","detail":"s"}"#).unwrap();
    assert!(old.job.is_empty() && old.valid_until == 0 && !old.undelivered);
    let json = serde_json::to_string(&old).unwrap();
    assert!(!json.contains("job") && !json.contains("valid_until") && !json.contains("undelivered"));
}

/// 🔴 내 것만 지우고, 남의 요청은 제자리에 그대로 둔다(내용·이름 모두).
#[test]
fn remove_request_if_mine_leaves_others_alone() {
    let dir = std::env::temp_dir().join(format!("budu-req-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("payment_request.json");
    std::fs::write(&p, r#"{"id":"B","to":"0x1"}"#).unwrap();
    assert!(!remove_request_if_mine(&p, "A"));
    assert_eq!(
        std::fs::read_to_string(&p).unwrap(),
        r#"{"id":"B","to":"0x1"}"#
    );
    assert!(remove_request_if_mine(&p, "B"));
    assert!(!p.exists());
    assert!(!remove_request_if_mine(&p, "B")); // 없으면 아무 일 없음
    // 떼어 온 사본이 남지 않는다(IPC 잠금 파일 `.payment_ipc.lock` 만 남을 수 있다).
    let leftovers = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name() != ".payment_ipc.lock")
        .count();
    assert_eq!(leftovers, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

// ~/.budu 이름.
#[test]
fn budu_dir_name() {
    assert_eq!(
        budu_dir_in(Path::new("/Users/x")),
        PathBuf::from("/Users/x/.budu")
    );
}

// history 파일 형식 — settle_tx 없는 옛 기록도 기본값으로 호환.
#[test]
fn history_entry_roundtrips() {
    let json = r#"{"ts":1780623842,"token":"USDC","to":"0xabc","amount":"1","status":"sent","detail":"0xhash"}"#;
    let e: HistoryEntry = serde_json::from_str(json).unwrap();
    assert_eq!(e.token, "USDC");
    assert_eq!(e.status, "sent");
    assert_eq!(e.ts, 1780623842);
    assert_eq!(e.settle_tx, "");
    let back: HistoryEntry = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(back.to, "0xabc");
}

// URL(경로의 API 키)이 에러 메시지에서 통째로 가려져야 한다.
#[test]
fn redact_hides_url_api_key() {
    assert_eq!(
        redact_urls("RPC 연결 실패: https://base-sepolia.g.alchemy.com/v2/SUPERSECRETKEY"),
        "RPC 연결 실패: [RPC]",
    );
    // reqwest 처럼 괄호 안에 URL 이 박힌 경우 — 키는 사라지고 뒤 메시지는 남는다.
    let red =
        redact_urls("error sending request for url (https://h/v2/KEY): connection closed");
    assert!(!red.contains("KEY"), "키가 남음: {red}");
    assert!(
        red.contains("[RPC]") && red.contains("connection closed"),
        "형태 깨짐: {red}"
    );
}

// host 대소문자 정규화·query 콤마 뒤 키·ws/wss 우회를 막아야 한다.
#[test]
fn redact_handles_case_subdelims_and_ws() {
    assert_eq!(
        redact_urls("x HTTPS://BASE.g.ALCHEMY.com/v2/KEY y"),
        "x [RPC] y"
    ); // 대소문자
    let red = redact_urls("https://rpc.example/rpc?x=a,api_key=SECRET done");
    assert!(!red.contains("SECRET"), "콤마 뒤 키가 남음: {red}");
    assert_eq!(red, "[RPC] done");
    assert_eq!(redact_urls("wss://node/abc end"), "[RPC] end"); // websocket RPC
}

// URL 아닌 텍스트·빈 scheme 은 그대로 둔다(멀티바이트 안전).
#[test]
fn redact_leaves_non_urls() {
    assert_eq!(
        redact_urls("주소 파싱 실패: bad input"),
        "주소 파싱 실패: bad input"
    );
    assert_eq!(redact_urls("just :// floating"), "just :// floating");
    assert_eq!(
        redact_urls("잔액 조회 실패: https://x/y 입니다"),
        "잔액 조회 실패: [RPC] 입니다"
    );
}

// settings.json 본문 → chain_id. 깨진 JSON·필드 없는 옛 파일은 테스트넷으로 접는다.
// 🔴 다른 필드가 깨져도 chain_id 는 그대로 — 화면(Settings 파싱)도 이 답을 따라야 한다.
#[test]
fn chain_id_in_reads_only_chain_id() {
    assert_eq!(chain_id_in(r#"{"chain_id":101}"#), SOLANA_MAINNET_ID);
    assert_eq!(chain_id_in(r#"{"chain_id":103}"#), SOLANA_DEVNET_ID);
    assert_eq!(chain_id_in(r#"{"single_usdc":"5"}"#), FALLBACK_CHAIN_ID); // 필드 없음
    assert_eq!(chain_id_in("{ 깨진 JSON"), FALLBACK_CHAIN_ID);
    assert_eq!(chain_id_in(""), FALLBACK_CHAIN_ID);
    // 타입 틀림(문자열) → 못 읽음 → 폴백.
    assert_eq!(chain_id_in(r#"{"chain_id":"101"}"#), FALLBACK_CHAIN_ID);
    // 한도 필드가 빠졌거나 타입이 틀린 파일 — Settings 로는 못 읽지만 체인은 읽힌다.
    assert_eq!(
        chain_id_in(r#"{"single_usdc":5,"chain_id":101}"#),
        SOLANA_MAINNET_ID
    );
    // 정규화하지 않는다 — 미지원 id(옛 EVM 8453 포함)는 그대로(지원 판단은 ChainConfig 탐색 몫).
    assert_eq!(chain_id_in(r#"{"chain_id":8453}"#), 8453);
    // 🔴 폴백은 실돈 클러스터가 아니다.
    assert_ne!(FALLBACK_CHAIN_ID, SOLANA_MAINNET_ID);
}

// 🔴 신규(파일 없음)와 깨진 파일(있는데 못 읽음)은 다른 답이어야 한다. 신규 기본이
// 메인넷이 된 순간 「깨졌으면 기본값」 경로는 테스트넷 사용자를 조용히 실돈 체인으로 옮기는 문이 된다.
#[test]
fn chain_id_for_splits_new_legacy_and_broken() {
    assert_eq!(
        chain_id_for(&SettingsFile::Missing, || false),
        NEW_INSTALL_CHAIN_ID
    );
    assert_eq!(
        chain_id_for(&SettingsFile::Missing, || true),
        FALLBACK_CHAIN_ID
    );
    // 있는데 못 읽음 → 폴백. 지갑 유무는 묻지도 않는다.
    assert_eq!(
        chain_id_for(&SettingsFile::Unreadable, || unreachable!()),
        FALLBACK_CHAIN_ID
    );
    // 본문이 있으면 지갑 유무와 무관하게 chain_id_in.
    let text = |s: &str| SettingsFile::Text(s.to_string());
    assert_eq!(
        chain_id_for(&text(r#"{"chain_id":101}"#), || unreachable!()),
        SOLANA_MAINNET_ID
    );
    assert_eq!(
        chain_id_for(&text("{ 깨진 JSON"), || unreachable!()),
        FALLBACK_CHAIN_ID
    );
    // 신규 설치는 메인넷, 폴백(기존·깨짐)은 여전히 데브넷 — 둘이 갈려야 기존 사용자가 옮겨지지 않는다.
    assert_eq!(NEW_INSTALL_CHAIN_ID, SOLANA_MAINNET_ID);
    assert_ne!(NEW_INSTALL_CHAIN_ID, FALLBACK_CHAIN_ID);
}

// settings.json 본문 → rpc_url. 한도 필드가 깨져 Settings 로는 못 읽는 파일에서도 지정 RPC 는
// 그대로 — GUI(Settings 파싱)와 MCP(단독 읽기)가 같은 답을 내야 한다.
#[test]
fn rpc_url_in_reads_only_rpc_url() {
    assert_eq!(
        rpc_url_in(r#"{"rpc_url":"https://example.invalid/v2/KEY"}"#),
        "https://example.invalid/v2/KEY"
    );
    // 앞뒤 공백은 잘린다(양쪽 effective_rpc 가 trim 하던 값).
    assert_eq!(
        rpc_url_in(r#"{"rpc_url":"  https://x.invalid  "}"#),
        "https://x.invalid"
    );
    assert_eq!(rpc_url_in(r#"{"chain_id":101}"#), ""); // 필드 없음(옛 파일) = 공식
    assert_eq!(rpc_url_in(r#"{"rpc_url":""}"#), "");
    assert_eq!(rpc_url_in("{ 깨진 JSON"), "");
    assert_eq!(rpc_url_in(""), "");
    // 타입 틀림 → 못 읽음 → 공식.
    assert_eq!(rpc_url_in(r#"{"rpc_url":7}"#), "");
    // 실물 하네스의 그 파일 — single_usdc 가 빠져 Settings 파싱은 실패하지만 RPC 는 살아 있다.
    assert_eq!(
        rpc_url_in(
            r#"{"daily_usdc":"20","single_eth":"0.01","daily_eth":"0.05","chain_id":101,"rpc_url":"http://127.0.0.1:8545"}"#
        ),
        "http://127.0.0.1:8545"
    );
    // 🔴 chain_id 를 못 알아보는 파일은 지정 RPC 도 버린다 — 체인은 데브넷으로
    // 접히는데 RPC 는 메인넷 것이면 「연습용」 화면 뒤에서 메인넷에 붙는다.
    let custom = r#""rpc_url":"https://base-mainnet.example/v2/KEY""#;
    // 타입 틀림·null·미지원·음수 — 전부 「못 알아봄」.
    assert_eq!(
        rpc_url_in(&format!(r#"{{"chain_id":"101",{custom}}}"#)),
        ""
    );
    assert_eq!(rpc_url_in(&format!(r#"{{"chain_id":null,{custom}}}"#)), "");
    assert_eq!(rpc_url_in(&format!(r#"{{"chain_id":1,{custom}}}"#)), ""); // 미지원
    assert_eq!(rpc_url_in(&format!(r#"{{"chain_id":-1,{custom}}}"#)), "");
    // 키 중복·실수 — Value 로 읽으면 마지막 값이 조용히 이기지만 파생은 거부한다.
    assert_eq!(
        rpc_url_in(&format!(r#"{{"chain_id":103,"chain_id":101,{custom}}}"#)),
        ""
    );
    assert_eq!(
        rpc_url_in(&format!(
            r#"{{"chain_id":101,{custom},"rpc_url":"https://other.invalid"}}"#
        )),
        ""
    );
    assert_eq!(
        rpc_url_in(&format!(r#"{{"chain_id":101.0,{custom}}}"#)),
        ""
    );
    // 지원 체인이면 유지, 필드가 없는 파일도 유지(기본 체인 — chain_id_in 과 같은 답).
    for id in SUPPORTED_CHAIN_IDS {
        assert_eq!(
            rpc_url_in(&format!(r#"{{"chain_id":{id},{custom}}}"#)),
            "https://base-mainnet.example/v2/KEY"
        );
    }
    assert_eq!(
        rpc_url_in(&format!("{{{custom}}}")),
        "https://base-mainnet.example/v2/KEY"
    );
    // 파일 갈래: 없음·못 읽음은 빈 값, 본문은 rpc_url_in.
    assert_eq!(rpc_url_for(&SettingsFile::Missing), "");
    assert_eq!(rpc_url_for(&SettingsFile::Unreadable), "");
    assert_eq!(
        rpc_url_for(&SettingsFile::Text(
            r#"{"rpc_url":"https://x.invalid"}"#.to_string()
        )),
        "https://x.invalid"
    );
}

// 🔴 구조 계약: **지정 RPC 를 살린 파일이면 `chain_id_in` 이 알아본 체인**
// (지원 목록 안)이어야 한다. 한쪽만 못 읽는 파일이 하나라도 있으면 「연습용」 화면 뒤에서 메인넷
// RPC 에 서명이 나갈 수 있다. 새 케이스는 여기에 보태라 — 두 함수가 서로 다른 파서를 쓰기 시작하면
// 여기서 잡힌다.
#[test]
fn rpc_kept_implies_chain_recognized() {
    let rpc = r#""rpc_url":"https://base-mainnet.example/v2/KEY""#;
    let cases = [
        format!("{{{rpc}}}"),
        format!(r#"{{"chain_id":101,{rpc}}}"#),
        format!(r#"{{"chain_id":103,{rpc}}}"#),
        format!(r#"{{"chain_id":101,{rpc}}}"#),
                    format!(r#"{{"chain_id":1,{rpc}}}"#),
        format!(r#"{{"chain_id":"101",{rpc}}}"#),
        format!(r#"{{"chain_id":null,{rpc}}}"#),
        format!(r#"{{"chain_id":101.0,{rpc}}}"#),
        format!(r#"{{"chain_id":-101,{rpc}}}"#),
        format!(r#"{{"chain_id":103,"chain_id":101,{rpc}}}"#),
        format!(r#"{{"chain_id":101,"chain_id":103,{rpc}}}"#),
        format!(r#"{{"chain_id":101,{rpc},{rpc}}}"#),
        format!(r#"{{"single_usdc":5,"chain_id":101,{rpc}}}"#),
        format!(r#"[{{"chain_id":101,{rpc}}}]"#),
        "{ 깨진 JSON".to_string(),
    ];
    for text in &cases {
        let kept = !rpc_url_in(text).is_empty();
        let chain = chain_id_in(text);
        if kept {
            assert!(
                SUPPORTED_CHAIN_IDS.contains(&chain),
                "RPC 는 살았는데 체인은 못 알아봄: {text}"
            );
        }
    }
    // 살아남는 쪽도 실제로 있다(전부 버리는 구현이 이 검사를 공짜로 통과하지 않게).
    assert!(!rpc_url_in(&cases[1]).is_empty());
    assert!(!rpc_url_in(&cases[0]).is_empty());
}

// RPC 선택. 환경변수로 체인을 갈아탄 경우엔 settings 의 커스텀 RPC 를 버린다 —
// 그 URL 은 **딴 체인의 엔드포인트**라 그대로 쓰면 잔액 조회가 조용히 죽는다.
#[test]
fn pick_rpc_drops_custom_when_env_forces_other_chain() {
    let custom = "https://base-mainnet.example/v2/KEY";
    let default = "https://sepolia.base.org";
    // 평소: 커스텀이 있으면 커스텀.
    assert_eq!(pick_rpc(custom, false, default), custom);
    // 커스텀이 비면 언제나 기본값.
    assert_eq!(pick_rpc("", false, default), default);
    assert_eq!(pick_rpc("", true, default), default);
    // 환경변수가 다른 체인을 강제 → 커스텀을 버리고 그 체인의 기본 RPC 로.
    assert_eq!(pick_rpc(custom, true, default), default);
}

// 파일 → 세 갈래. Unreadable 은 「디렉터리를 파일처럼 읽기」로 만든다(권한 조작 없이 재현).
#[test]
fn settings_file_read_classifies_io() {
    let dir = std::env::temp_dir().join(format!("budu-policy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(
        SettingsFile::read(&dir.join("settings.json")),
        SettingsFile::Missing
    );
    std::fs::write(dir.join("settings.json"), r#"{"chain_id":101}"#).unwrap();
    assert_eq!(
        SettingsFile::read(&dir.join("settings.json")),
        SettingsFile::Text(r#"{"chain_id":101}"#.to_string())
    );
    assert_eq!(SettingsFile::read(&dir), SettingsFile::Unreadable);
    // 지갑 유무: wallet.enc 만 본다 — 옛 평문 wallet.json 은 지갑이 아니다.
    assert!(!wallet_exists_in(&dir));
    std::fs::write(dir.join("wallet.json"), "{}").unwrap();
    assert!(!wallet_exists_in(&dir));
    std::fs::write(dir.join("wallet.enc"), "{}").unwrap();
    assert!(wallet_exists_in(&dir));
    std::fs::remove_dir_all(&dir).unwrap();
}

// 체인별·계정별 파일 이름: 기본 체인·계정 0 은 기존 이름 그대로(무손실), 그 외는 접미.
#[test]
fn data_file_names_keep_defaults_and_suffix_others() {
    assert_eq!(chain_file_name(SOLANA_DEVNET_ID, "history"), "history.json");
    assert_eq!(
        chain_file_name(SOLANA_MAINNET_ID, "history"),
        "history-101.json"
    );
    assert_eq!(chain_file_name(SOLANA_MAINNET_ID, "spend"), "spend-101.json");
    assert_eq!(
        account_file_name("history-8453.json", 0),
        "history-8453.json"
    );
    assert_eq!(account_file_name("history.json", 2), "history-a2.json");
    assert_eq!(
        account_file_name("history-8453.json", 3),
        "history-8453-a3.json"
    );
    // 둘을 이어 쓰는 실제 경로.
    assert_eq!(
        account_file_name(&chain_file_name(SOLANA_MAINNET_ID, "history"), 2),
        "history-101-a2.json"
    );
}

// 계정 정규화: 옛 파일(목록 없음)은 계정 0 하나, 주소는 address 필드.
#[test]
fn legacy_wallet_normalizes_to_single_account() {
    let list = normalize_accounts("0xAbc", &[]);
    assert_eq!(
        list,
        vec![Account {
            index: 0,
            address: "0xAbc".into(),
            label: String::new()
        }]
    );
    assert_eq!(pick_active(&list, 0).address, "0xAbc");
    assert_eq!(pick_active(&list, 7).index, 0); // 없는 계정 → 0
}

// 인덱스 순 정렬, 계정 0 의 주소는 address 필드가 이긴다(라벨은 목록 것), 중복 인덱스는 하나로,
// 활성이 목록에 없으면 계정 0.
#[test]
fn accounts_sorted_zero_from_address_and_active_fallback() {
    let listed = vec![
        Account {
            index: 2,
            address: "0xTwo".into(),
            label: "AI".into(),
        },
        Account {
            index: 0,
            address: "0xStale".into(),
            label: "나".into(),
        },
        Account {
            index: 1,
            address: "0xOne".into(),
            label: String::new(),
        },
        Account {
            index: 2,
            address: "0xDup".into(),
            label: String::new(),
        },
    ];
    let list = normalize_accounts("0xZero", &listed);
    assert_eq!(
        list.iter().map(|a| a.index).collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    assert_eq!(list[0].address, "0xZero"); // 정본은 address 필드
    assert_eq!(list[0].label, "나");
    assert_eq!(list[2].address, "0xTwo"); // 중복은 먼저 온 것(안정 정렬)
    assert_eq!(pick_active(&list, 2).address, "0xTwo");
    assert_eq!(pick_active(&list, 9).index, 0);
}

// 🔴 결제 시도 기록 — 다시 승인해도 되는 건 「기록 없음」과 「확실한 실패」뿐.
#[test]
fn attempt_retry_and_timeout_rules() {
    let mk = |state: &str| AttemptRecord {
        v: 1,
        id: "1".into(),
        state: state.into(),
        kind: "transfer".into(),
        chain_id: 5042,
        started: 1,
        updated: 1,
        status: String::new(),
        tx_hash: String::new(),
        detail: String::new(),
        x402: None,
        mandate: None,
        mandate_id: None,
    };
    assert!(attempt_allows_retry(None));
    assert!(attempt_allows_retry(Some(&mk(ATTEMPT_FAILED))));
    // 자율이 사람에게 넘긴 것 — 사람이 곧 승인할 수 있어야 하고, 시간 초과면 아무것도 안 나갔다.
    assert!(attempt_allows_retry(Some(&mk(ATTEMPT_HANDED))));
    assert_eq!(
        after_timeout(Some(&mk(ATTEMPT_HANDED))),
        AfterTimeout::NothingSent
    );
    for s in [ATTEMPT_SENDING, ATTEMPT_DONE, ATTEMPT_UNKNOWN, "weird"] {
        assert!(
            !attempt_allows_retry(Some(&mk(s))),
            "{s} 는 다시 승인하면 안 된다"
        );
    }
    assert_eq!(after_timeout(None), AfterTimeout::NothingSent);
    assert_eq!(
        after_timeout(Some(&mk(ATTEMPT_FAILED))),
        AfterTimeout::NothingSent
    );
    assert_eq!(
        after_timeout(Some(&mk(ATTEMPT_SENDING))),
        AfterTimeout::StillSending
    );
    assert_eq!(
        after_timeout(Some(&mk(ATTEMPT_DONE))),
        AfterTimeout::Finished
    );
    assert_eq!(
        after_timeout(Some(&mk(ATTEMPT_UNKNOWN))),
        AfterTimeout::Finished
    );
    // 옛 필드만 있는 기록도 읽힌다(결과 필드는 기본값).
    let r: AttemptRecord = serde_json::from_str(
        r#"{"v":1,"id":"9","state":"sending","kind":"x402","chain_id":1,"started":1,"updated":1}"#,
    )
    .unwrap();
    assert_eq!(r.status, "");
    assert!(r.x402.is_none());
}

// id 가 경로를 벗어나지 못한다.
/// 🔴 결제 시도 기록은 「없음」과 「있는데 깨짐」을 가른다.
#[test]
fn read_attempt_separates_missing_from_broken() {
    let d = std::env::temp_dir().join(format!("budu-attempt-{}-{:?}", std::process::id(), std::thread::current().id()));
    std::fs::create_dir_all(d.join(APPROVALS_DIR)).unwrap();
    assert_eq!(read_attempt_at(&d, "1789"), Ok(None));
    std::fs::write(attempt_path(&d, "1789").unwrap(), "{\"v\":1,\"id\":").unwrap();
    assert!(read_attempt_at(&d, "1789").is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn savings_file_and_reader() {
    assert_eq!(savings_file_name(SOLANA_DEVNET_ID), "savings.jsonl");
    assert_eq!(savings_file_name(SOLANA_MAINNET_ID), "savings-101.jsonl");
    let text = "{\"ts\":5,\"url\":\"u\",\"amount\":\"0.01\"}\nbroken\n{\"ts\":20,\"url\":\"v\",\"amount\":\"0.05\",\"job\":\"j\"}\n";
    let got = read_savings_since(text, 10);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].url, "v");
    assert_eq!(got[0].job, "j");
}

#[test]
fn attempt_paths_refuse_odd_ids() {
    let d = Path::new("/h/.budu");
    assert_eq!(
        attempt_path(d, "1789").unwrap(),
        PathBuf::from("/h/.budu/approvals/1789.json")
    );
    for bad in ["", "../x", "a/b", "1.json", &"9".repeat(65)] {
        assert!(attempt_path(d, bad).is_none(), "{bad}");
    }
    assert!(
        !lease_lapsed(false, Some(10_000)),
        "옛 MCP 요청엔 임대 규칙이 없다"
    );
    assert!(
        !lease_lapsed(true, None),
        "수정 시각을 못 읽으면 끊겼다고 단정하지 않는다"
    );
    assert!(!lease_lapsed(true, Some(REQUEST_LEASE_SECS)));
    assert!(lease_lapsed(true, Some(REQUEST_LEASE_SECS + 1)));
    assert!(!attempt_prunable(APPROVAL_KEEP_SECS));
    assert!(attempt_prunable(APPROVAL_KEEP_SECS + 1));
}

#[test]
fn format_reason_code_renders_both_languages() {
    assert_eq!(
        format_reason_code("reason:precheck.limit.single|5|USDC", false).as_deref(),
        Some("승인 창 전 한도 검사 — 단일 거래 한도(5 USDC)를 초과했습니다")
    );
    assert_eq!(
        format_reason_code("reason:precheck.limit.single|5|USDC", true).as_deref(),
        Some("Limit check before approval — Over the per-payment limit (5 USDC)")
    );
    assert_eq!(
        format_reason_code("reason:limit.daily|0.5|USDC", true).as_deref(),
        Some("Over today's limit — 0.5 USDC left")
    );
    assert_eq!(
        format_reason_code("reason:mandate.budget|0.20", false).as_deref(),
        Some("AI 예산 밖 — AI 예산을 넘습니다(남은 0.20 USDC)")
    );
    assert_eq!(
        format_reason_code("reason:mandate.budget|0.20", true).as_deref(),
        Some("Outside the mandate — it's over the mandate budget (0.20 USDC left)")
    );
    assert_eq!(
        format_reason_code("reason:lock.emergency", true).as_deref(),
        Some("Emergency lock (x402 signature)")
    );
    assert_eq!(format_reason_code("plain text", true), None);
    assert_eq!(format_reason_code("reason:unknown.code", false), None);
    assert_eq!(format_reason_code("reason:mandate.budget|", true), None);
    assert_eq!(format_reason_code("reason:limit.single|5|", true), None);
    assert_eq!(
        format_reason_code("  reason:lock.emergency  ", true).as_deref(),
        Some("Emergency lock (x402 signature)")
    );
}

/// 거른 뒤의 건수로 보관 파일을 연다 — 남의 기록 200건이 본 파일을 채워도 보관 파일의 제 기록이 나온다.
#[test]
fn filtered_history_reaches_the_archive() {
    let dir = std::env::temp_dir().join(format!("budu-hist-where-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let hot = dir.join("history.json");
    let e = |agent: &str, ts: u64| -> HistoryEntry {
        serde_json::from_value(serde_json::json!({
            "ts": ts, "token": "USDC", "to": "x", "amount": "1", "status": "settled", "detail": format!("d{ts}"), "agent": agent
        }))
        .unwrap()
    };
    let others: Vec<HistoryEntry> = (0..200).map(|i| e("codex", 1000 + i)).collect();
    std::fs::write(&hot, serde_json::to_string(&others).unwrap()).unwrap();
    std::fs::write(history_archive_path(&hot), format!("{}\n", serde_json::to_string(&e("claude-code", 5)).unwrap())).unwrap();
    let mine = read_sent_history_where(&hot, 20, "", |x| x.agent == "claude-code");
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].ts, 5);
    assert_eq!(read_sent_history(&hot, 20, "").len(), 20);
    let _ = std::fs::remove_dir_all(&dir);
}
