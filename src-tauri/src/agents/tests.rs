use super::*;

fn m(budget: &str, daily: &str, sellers: &[&str], expires_at: u64) -> MandateBody {
    MandateBody {
        v: 1,
        kind: a::MANDATE_KIND.into(),
        id: "m-1".into(),
        chain_id: 101,
        from: "ME".into(),
        signer_role: "wallet".into(),
        agent: "claude-code".into(),
        agent_key: "K".into(),
        budget: budget.into(),
        daily: daily.into(),
        sellers: sellers.iter().map(|s| s.to_string()).collect(),
        expires_at,
        issued_at: 0,
        prev: String::new(),
        revoked: false,
    }
}

#[test]
fn mandate_fence() {
    // 예산 0.20, 하루 0.05, 판매자 S 만, 시각 1000 까지
    let x = m("200000", "50000", &["S"], 1000);
    assert!(check_at(&x, "S", 10_000, 500, (0, 0)).is_ok());
    assert!(check_at(&x, "T", 10_000, 500, (0, 0)).is_err(), "허용 밖 판매자");
    assert!(check_at(&x, "S", 10_000, 1001, (0, 0)).is_err(), "만료");
    assert!(check_at(&x, "S", 10_000, 1000, (0, 0)).is_ok(), "만료 경계는 >");
    assert!(check_at(&x, "S", 10_000, 500, (195_000, 0)).is_err(), "예산 넘음");
    assert!(check_at(&x, "S", 10_000, 500, (190_000, 0)).is_ok(), "예산 딱 맞음");
    assert!(check_at(&x, "S", 10_000, 500, (0, 40_000)).is_ok(), "하루 딱 맞음");
    assert!(check_at(&x, "S", 10_000, 500, (0, 40_001)).is_err(), "하루 넘음");
    // 0 = 제한 없음, 빈 판매자 = 아무 판매자
    let open = m("0", "0", &[], 0);
    assert!(check_at(&open, "ANY", u64::MAX / 2, u64::MAX / 2, (u64::MAX / 4, 0)).is_ok());
}

fn signed(k: &ed25519_dalek::SigningKey, body: &MandateBody) -> SignedNote {
    use ed25519_dalek::Signer as _;
    let message = serde_json::to_string(body).unwrap();
    let bytes = a::offchain_message(message.as_bytes()).unwrap();
    SignedNote { message, signer: bs58::encode(k.verifying_key().to_bytes()).into_string(), sig: bs58::encode(k.sign(&bytes).to_bytes()).into_string() }
}

/// 사슬: 고친 판은 줄기를 잇고(사용액은 줄기 전체), 끝낸 판은 끊고, 옛 줄을 끝에 다시 덧붙여도 지금 판이 안 바뀐다.
#[test]
fn mandate_chain_links_edits_breaks_on_end_and_ignores_replays() {
    let w = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
    let from = bs58::encode(w.verifying_key().to_bytes()).into_string();
    let mk = |id: &str, prev: &str, at: u64, revoked: bool| MandateBody { id: id.into(), prev: prev.into(), issued_at: at, revoked, from: from.clone(), ..m("100", "0", &[], 0) };
    let n1 = signed(&w, &mk("a", "", 10, false));
    let n2 = signed(&w, &mk("b", "a", 20, false)); // 고침
    let (last, ids, since) = chain_of(vec![n1.clone(), n2.clone()], "claude-code", 101, &from);
    assert_eq!(last.unwrap().1.id, "b");
    assert_eq!(ids, vec!["a", "b"]);
    assert_eq!(since, 10);
    // 옛 줄 a 를 끝에 다시 붙여도 사슬에 안 맞아 무시
    let (last, ids, _) = chain_of(vec![n1.clone(), n2.clone(), n1.clone()], "claude-code", 101, &from);
    assert_eq!(last.unwrap().1.id, "b");
    assert_eq!(ids, vec!["a", "b"]);
    // 끝낸 판 → 지금 위임장 없음, 다음 판은 새 줄기
    let n3 = signed(&w, &mk("c", "b", 30, true));
    let n4 = signed(&w, &mk("d", "c", 40, false));
    let (last, ids, _) = chain_of(vec![n1.clone(), n2.clone(), n3.clone()], "claude-code", 101, &from);
    assert!(last.unwrap().1.revoked);
    assert!(ids.is_empty());
    let (last, ids, since) = chain_of(vec![n1, n2, n3, n4], "claude-code", 101, &from);
    assert_eq!(last.unwrap().1.id, "d");
    assert_eq!(ids, vec!["d"]);
    assert_eq!(since, 40);
}

#[test]
fn mandate_file_damage_fails_closed_but_forgives_a_torn_tail() {
    let line = r#"{"message":"x","signer":"s","sig":"g"}"#;
    assert_eq!(parse_notes(&format!("{line}\n{line}\n")).unwrap().len(), 2);
    assert_eq!(parse_notes(&format!("{line}\n{{\"mess")).unwrap().len(), 1, "끊긴 마지막 조각은 봐준다");
    assert_eq!(parse_notes(&format!("{line}\n{line}")).unwrap().len(), 2, "줄바꿈만 빠진 온전한 마지막 줄은 살린다");
    assert!(parse_notes(&format!("garbage\n{line}\n")).is_err(), "가운데 깨진 줄은 닫힌 쪽");
    assert!(parse_notes("").unwrap().is_empty());
}

#[test]
fn verdict_separates_keyless_registered_unregistered_and_tampered() {
    use ed25519_dalek::{Signer as _, SigningKey};
    let k = SigningKey::from_bytes(&[9; 32]);
    let pk = bs58::encode(k.verifying_key().to_bytes()).into_string();
    let mut req = crate::ipc::tests::req_created(1);
    req.from = "ME".into();
    assert_eq!(verdict_with(&req, &a::Registry::default()), Verdict::Keyless);
    let sig = k.sign(&a::request_signing_bytes(&req.agent_fields()).unwrap());
    req.agent = Some(a::AgentSig { id: "claude-code".into(), pubkey: pk.clone(), sig: bs58::encode(sig.to_bytes()).into_string() });
    let reg = a::Registry { agents: vec![a::RegEntry { id: "claude-code".into(), pubkey: pk.clone(), registered_at: 0 }] };
    assert_eq!(verdict_with(&req, &reg), Verdict::Registered { id: "claude-code".into(), pubkey: pk.clone() });
    // 등록부에 없는 키, 다른 이름으로 등록된 키
    assert!(matches!(verdict_with(&req, &a::Registry::default()), Verdict::Unregistered { .. }));
    let reg_codex = a::Registry { agents: vec![a::RegEntry { id: "codex".into(), pubkey: pk.clone(), registered_at: 0 }] };
    assert!(matches!(verdict_with(&req, &reg_codex), Verdict::Unregistered { .. }));
    // 서명 뒤에 금액을 바꾸면 틀린 서명
    let mut tampered = req.clone();
    tampered.amount = "9.99".into();
    assert_eq!(verdict_with(&tampered, &reg), Verdict::BadSig);
    // 계정 칸을 비운 채 서명한 요청 — 서명 자체는 맞아도 막는다(계정 0 의 AI 예산을 건너뛰는 길).
    let mut blank = req.clone();
    blank.from = String::new();
    let sig = k.sign(&a::request_signing_bytes(&blank.agent_fields()).unwrap());
    blank.agent = Some(a::AgentSig { id: "claude-code".into(), pubkey: pk.clone(), sig: bs58::encode(sig.to_bytes()).into_string() });
    assert!(a::verify_request(&blank.agent_fields(), blank.agent.as_ref().unwrap()), "서명은 맞다");
    assert_eq!(verdict_with(&blank, &reg), Verdict::BadSig);
}
