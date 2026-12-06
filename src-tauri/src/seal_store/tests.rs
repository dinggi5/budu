use super::*;

fn lim(s: &str, d: &str, a: &str) -> SealLimits {
    SealLimits {
        single_usdc: s.into(),
        daily_usdc: d.into(),
        auto_approve_usdc: a.into(),
    }
}

fn v(auto: &str) -> Sealed {
    Sealed {
        limits: [("101".to_string(), lim("5", "20", auto))].into(),
        auto_trusted_only: true,
        ..Default::default()
    }
}

/// 앱 밖의 변경 = 기록보다 느슨하거나 기록이 지워짐. 자율이 꺼져 있어도 똑같다(꺼 둔 채 넣고 나중에 켜게 만드는 길).
#[test]
fn danger_regardless_of_autopay() {
    let sealed = v("1");
    let mut loose = v("1");
    loose.auto_trusted_only = false;
    assert!(danger(&loose, Some(&sealed), false));
    assert!(!danger(&v("1"), Some(&sealed), false));
    assert!(!danger(&v("0"), Some(&sealed), false), "조이기만 함");
    let mut off = v("0");
    off.auto_trusted_only = false;
    assert!(danger(&off, Some(&sealed), false), "자율을 꺼도 푼 칸은 푼 칸");
    assert!(danger(&v("1"), None, true), "표시는 있는데 기록이 지워짐");
    assert!(danger(&v("0"), None, true));
    assert!(!danger(&v("1"), None, false), "처음(옛 지갑)");
}

const PHRASE: &str = "test test test test test test test test test test test junk";
const EVIL: &str = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk";

fn set_auto(v: &str) {
    let mut s = crate::settings::read_settings();
    for l in s.limits.values_mut() {
        l.auto_approve_usdc = v.into();
    }
    crate::settings::save_settings(&s.normalize()).unwrap();
}

fn put_trusted_outside(list: &[&str]) {
    let p = budu_dir()
        .unwrap()
        .join(crate::policy::chain_file_name(crate::chain::active_chain().chain_id, "trusted"));
    crate::store::write_json(p, &list).unwrap();
}

fn reset_seen_for_current_dir(phrase: &str) {
    if let Ok(a0) = account0_of(phrase) {
        if let Some(key) = state_key(&a0) {
            let mut st = state();
            st.latest.remove(&key);
            st.protected.remove(&key);
            st.missing.remove(&key);
        }
    }
}

/// 한 바퀴 — 옛 지갑의 첫 잠금 해제가 보호를 세우고, 앱 밖에서 주소를 넣으면 자율 결제가 멈추고 팝업, [되돌리기] 로 풀린다.
/// 기록을 지우거나 옛 기록으로 되감으면 «지워짐», [바뀐 값 사용] 으로 다시 서명. 앱 밖에서 조이기만 했으면 잠금 해제가 받아들이고,
/// 자율이 꺼져 있어도 푼 칸은 받아들이지 않는다. 잠긴 채(세션 없음) 보호 대상 칸을 바꾸는 앱 안의 변경은 방향과 무관하게 `SEAL_NEEDS_UNLOCK`.
#[test]
fn protection_round_trip() {
    let _d = crate::store::test_dir::use_temp("seal-flow");
    crate::wallet::import_wallet("pw123456".into(), PHRASE.into()).unwrap();
    std::fs::remove_file(seal::seal_path(&budu_dir().unwrap())).unwrap(); // 옛 지갑처럼 — 기록 없음
    reset_seen_for_current_dir(PHRASE);
    set_auto("1");

    assert!(on_unlock(PHRASE, false), "처음 → 지금 값으로 세운다");
    assert!(autopay_ok(PHRASE));
    assert_eq!(check(Some(PHRASE)).state, "ok");

    put_trusted_outside(&[EVIL]);
    assert!(!autopay_ok(PHRASE), "앱 밖에서 넣은 주소 → 자율 멈춤");
    let c = check(Some(PHRASE));
    assert_eq!(c.state, "changed");
    assert!(c.items.iter().any(|i| i.label.contains("HAgk…Kpqk")), "{c:?}");
    assert!(on_unlock(PHRASE, true));
    assert!(!autopay_ok(PHRASE), "잠금 해제가 받아들이지 않는다");

    seal_revert().unwrap();
    assert!(autopay_ok(PHRASE));
    assert!(crate::trusted::read_trusted_for(crate::chain::active_chain().chain_id)
        .unwrap()
        .is_empty());

    // 잠긴 채 — 넓히는 변경도 조이는 변경도 잠금부터(서명 없이 둔 조임은 앱 밖에서 조용히 되돌릴 수 있다). 안 바뀌면 그냥.
    let e = crate::trusted::add_trusted_addr(EVIL.into(), None).unwrap_err();
    assert_eq!(e, SEAL_NEEDS_UNLOCK);
    assert!(
        crate::trusted::remove_trusted_addr(EVIL.into(), None).is_ok(),
        "없는 주소 빼기 = 바뀐 것 없음"
    );
    let tighten = |v: &mut Sealed| v.limits.values_mut().for_each(|l| l.daily_usdc = "1".into());
    assert_eq!(Change::begin(tighten, None).err().as_deref(), Some(SEAL_NEEDS_UNLOCK));
    assert!(
        Change::begin(tighten, Some(PHRASE.to_string().into())).unwrap().reseal.is_some(),
        "비밀번호에서 푼 니모닉이면 다시 서명"
    );

    // 옛 기록으로 되감기 — 이 프로세스가 본 것보다 오래된 기록은 «지워짐».
    let path = seal::seal_path(&budu_dir().unwrap());
    let old = std::fs::read(&path).unwrap();
    seal_now(PHRASE).unwrap();
    std::fs::write(&path, &old).unwrap();
    assert!(!autopay_ok(PHRASE), "되감은 기록");
    assert_eq!(check(Some(PHRASE)).state, "missing");
    seal_now(PHRASE).unwrap();
    assert!(autopay_ok(PHRASE));

    // 기록을 지우면 — 재잠금 해제 없이도 곧장 «지워짐» 으로 감지한다.
    std::fs::remove_file(seal::seal_path(&budu_dir().unwrap())).unwrap();
    assert!(!autopay_ok(PHRASE));
    let c = check(Some(PHRASE));
    assert_eq!(c.state, "missing");
    assert!(!c.digest.is_empty());
    assert!(on_unlock(PHRASE, true));
    let c = check(Some(PHRASE));
    assert_eq!(c.state, "missing");
    assert!(
        !c.items.is_empty() && c.items.iter().all(|i| i.before.is_empty()),
        "지금 값을 보여 준다: {c:?}"
    );
    let wl = ts!("화이트리스트 자율 결제", "Whitelist autopay");
    assert!(
        c.items.iter().any(|i| i.label == wl),
        "토글은 꺼져 있어도 보인다: {c:?}"
    );
    assert_eq!(
        seal_adopt(Some(c.digest.clone())).unwrap_err(),
        SEAL_NEEDS_UNLOCK,
        "잠겨 있으면 비밀번호부터"
    );
    assert!(
        seal_accept("pw123456".into(), Some("wrong-digest".into())).is_err(),
        "스냅샷 불일치 거부"
    );
    seal_accept("pw123456".into(), Some(c.digest)).unwrap();
    assert!(autopay_ok(PHRASE));
    assert_eq!(check(Some(PHRASE)).state, "ok");

    // 앱 밖에서 조이기만 했으면(자율 끔) 팝업 없이 잠금 해제가 받아들인다.
    let a0 = account0_of(PHRASE).unwrap();
    set_auto("0");
    assert_eq!(check(Some(PHRASE)).state, "ok");
    assert!(on_unlock(PHRASE, true));
    assert!(sealed_for(&a0)
        .unwrap()
        .limits
        .values()
        .all(|l| l.auto_approve_usdc == "0"));
    // 자율이 꺼져 있어도 앱 밖에서 넣은 주소는 바뀐 값 — 잠금 해제가 받아들이지 않는다.
    put_trusted_outside(&[EVIL]);
    assert_eq!(check(Some(PHRASE)).state, "changed");
    assert!(on_unlock(PHRASE, true));
    assert!(!sealed_for(&a0)
        .unwrap()
        .trusted
        .values()
        .any(|l| l.iter().any(|x| x == EVIL)));
    // 앱 밖에서 자율을 켜는 것 자체가 넓히는 변경이다.
    seal_revert().unwrap();
    set_auto("1");
    assert!(!autopay_ok(PHRASE));
    assert_eq!(check(Some(PHRASE)).state, "changed");
}

/// 같은 이름이 둘인 등록부는 첫 항목으로 본다(결제 판정 `key_of` 와 같게).
#[test]
fn duplicate_agent_uses_first_entry() {
    let _d = crate::store::test_dir::use_temp("seal-dup");
    let reg = a::Registry {
        agents: vec![
            a::RegEntry {
                id: "claude-code".into(),
                pubkey: "FIRST".into(),
                registered_at: 1,
            },
            a::RegEntry {
                id: "claude-code".into(),
                pubkey: "SECOND".into(),
                registered_at: 2,
            },
        ],
    };
    crate::store::write_json(a::registry_path(&budu_dir().unwrap()), &reg).unwrap();
    assert_eq!(
        current().unwrap().agents.get("claude-code").map(String::as_str),
        reg.key_of("claude-code")
    );
}

/// 자율 결제 한 건 안에서만 한도를 서명 값과 엄격한 쪽으로 — 밖(사람 승인)은 파일 그대로.
#[tokio::test]
async fn autopay_caps_only_inside_autopay() {
    let _d = crate::store::test_dir::use_temp("seal-caps");
    assert_eq!(autopay_caps("50", "500"), ("50".to_string(), "500".to_string()));
    let id = crate::chain::active_chain().chain_id.to_string();
    let s = Sealed {
        limits: [(id, lim("5", "20", "1"))].into(),
        ..Default::default()
    };
    let got = with_autopay_seal(s, async { autopay_caps("50", "0") }).await;
    assert_eq!(got, ("5".to_string(), "20".to_string()));
}

#[test]
fn popup_items_read_like_sentences() {
    let it = item(&Diff::Limit(
        "101".into(),
        "daily_usdc",
        "50".into(),
        "500".into(),
    ));
    assert!(it.label.ends_with(ts!("하루 한도", "daily limit")));
    assert_eq!((it.before.as_str(), it.after.as_str()), ("50 USDC", "500 USDC"));
    let it = item(&Diff::Limit(
        "101".into(),
        "auto_approve_usdc",
        "0".into(),
        "3".into(),
    ));
    assert_eq!(
        (it.before.as_str(), it.after.as_str()),
        (ts!("꺼짐", "off"), "3 USDC")
    );
    let it = item(&Diff::Trusted(
        "101".into(),
        "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk".into(),
        true,
    ));
    assert!(it.label.contains("HAgk…Kpqk"), "{}", it.label);
}
