use super::*;

const A: &str = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk";
const B: &str = "oeYf6KAJkLYhBuR8CiGc6L4D4Xtfepr85fuDgA9kq96";
const C: &str = "11111111111111111111111111111111";
const PHRASE: &str = "test test test test test test test test test test test junk";

fn entry(addr: &str, name: &str, company: &str) -> Entry {
    Entry {
        addr: addr.into(),
        name: name.into(),
        company: company.into(),
    }
}

fn trusted_now() -> Vec<String> {
    read_trusted_for(crate::chain::active_chain().chain_id).unwrap()
}

fn find(addr: &str) -> Option<Contact> {
    get_contacts().entries.into_iter().find(|c| c.addr == addr)
}

// 화면 목록 = 주소록 항목 + 화이트리스트에만 있는 주소. 자동 승인 여부는 화이트리스트만 보고 정한다.
#[test]
fn merged_takes_auto_from_whitelist_only() {
    let book = vec![
        entry(A, "운임 정산", "부산해운"),
        entry(&format!("  {A} "), "같은 주소 둘째 줄", "다른 회사"),
        entry("", "빈 주소", ""),
    ];
    let list = merged(&book, &[B.to_string()]);
    assert_eq!(list.len(), 2, "같은 주소·빈 주소는 한 번만: {list:?}");
    assert_eq!(list[0].addr, A);
    assert_eq!(list[0].name, "운임 정산");
    assert!(!list[0].auto, "주소록에만 있는 주소는 자동 승인이 아니다");
    // 화이트리스트에만 있는 주소(옛 목록) — 이름표 없이, 자동 승인 켜진 채 보인다.
    assert_eq!(list[1], Contact { addr: B.into(), name: String::new(), company: String::new(), auto: true });
    // 대소문자만 다른 문자열은 다른 주소다(base58) — 자동 승인으로 보이면 안 된다.
    let list = merged(&[entry(&A.to_lowercase(), "", "")], &[A.to_string()]);
    assert!(!list[0].auto);
    assert_eq!(list.len(), 2);
}

// 이름표는 눈에 안 보이는 문자·글 방향 서식을 걷고 길이를 자른다 — 손으로 고친 파일을 읽을 때도 똑같이.
#[test]
fn labels_are_cleaned() {
    assert_eq!(clean("  부산\u{200B}해운\u{202E} \n"), "부산해운");
    assert_eq!(clean(&"가".repeat(80)).chars().count(), LABEL_MAX_CHARS);
    let list = merged(&[entry(A, "정\u{202E}산", "\u{FEFF}")], &[]);
    assert_eq!((list[0].name.as_str(), list[0].company.as_str()), ("정산", ""));
}

#[test]
fn upsert_edits_in_place_and_caps() {
    let mut book = Vec::new();
    assert!(upsert(&mut book, A, " 정산 ", "부산해운").unwrap());
    assert!(!upsert(&mut book, A, "정산", "부산해운").unwrap(), "같은 값 = 바뀐 것 없음");
    assert!(upsert(&mut book, A, "정산", "").unwrap());
    assert_eq!(book, vec![entry(A, "정산", "")]);
    let mut big: Vec<Entry> = (0..MAX_ENTRIES).map(|i| entry(&format!("addr{i}"), "", "")).collect();
    assert!(upsert(&mut big, A, "", "").is_err(), "가득 차면 새 항목을 받지 않는다");
    assert!(upsert(&mut big, "addr0", "고침", "").unwrap(), "있는 항목 고치기는 된다");
}

// 한 바퀴 — 넣기 · 자동 승인 켜고 끄기 · 이름표 고치기 · 지우기. 자동 승인은 늘 화이트리스트 파일로 간다.
#[test]
fn round_trip_keeps_whitelist_as_source() {
    let _d = crate::store::test_dir::use_temp("contacts-flow");
    assert!(get_contacts().entries.is_empty());

    // 옛 화이트리스트 주소 — 아무것도 하지 않아도 주소록에 보인다.
    add_trusted_addr(B.into(), None).unwrap();
    assert_eq!(find(B).map(|c| (c.name, c.auto)), Some((String::new(), true)));

    // 주소만 넣으면 자동 승인은 꺼진 채다.
    save_contact(format!(" {A} "), "운임 정산".into(), "부산해운".into(), None, None).unwrap();
    assert_eq!(find(A).map(|c| (c.company, c.auto)), Some(("부산해운".into(), false)));
    assert_eq!(trusted_now(), vec![B.to_string()]);

    set_contact_auto(A.into(), true, None).unwrap();
    assert_eq!(trusted_now(), vec![B.to_string(), A.to_string()]);
    assert!(find(A).unwrap().auto);

    // 이름표만 고치기 — 자동 승인은 그대로.
    save_contact(A.into(), "하역료".into(), "부산해운".into(), None, None).unwrap();
    assert_eq!(find(A).map(|c| (c.name, c.auto)), Some(("하역료".into(), true)));

    // 화이트리스트에만 있던 주소의 자동 승인을 꺼도 목록에 남는다(다시 켤 수 있게).
    set_contact_auto(B.into(), false, None).unwrap();
    assert_eq!(trusted_now(), vec![A.to_string()]);
    assert_eq!(find(B).map(|c| c.auto), Some(false));

    // 넣으면서 자동 승인을 함께 켜고, 고치면서 끈다.
    save_contact(B.into(), "".into(), "인천물류".into(), Some(true), None).unwrap();
    assert!(find(B).unwrap().auto);
    save_contact(B.into(), "".into(), "인천물류".into(), Some(false), None).unwrap();
    assert!(!find(B).unwrap().auto);

    // 회사 이름 바꾸기 — 그 회사의 주소만 옮기고 자동 승인은 건드리지 않는다.
    rename_contact_company("부산해운".into(), " 부산해운(주) ".into(), None).unwrap();
    assert_eq!(find(A).map(|c| (c.company, c.auto)), Some(("부산해운(주)".into(), true)));
    assert_eq!(find(B).map(|c| c.company), Some("인천물류".into()));
    assert_eq!(trusted_now(), vec![A.to_string()]);
    // 이미 있는 이름으로 바꾸면 두 묶음이 합쳐지고, 빈 이름이면 회사 지정이 풀린다. 없는 회사는 아무 일도 없다.
    rename_contact_company("인천물류".into(), "부산해운(주)".into(), None).unwrap();
    assert_eq!(find(B).map(|c| c.company), Some("부산해운(주)".into()));
    rename_contact_company("없는 회사".into(), "x".into(), None).unwrap();
    rename_contact_company("부산해운(주)".into(), "".into(), None).unwrap();
    assert_eq!(find(A).map(|c| (c.company, c.auto)), Some((String::new(), true)));
    assert_eq!(find(B).map(|c| c.company), Some(String::new()));

    // 목록에 없던 주소의 자동 승인을 «끄는» 호출은 항목을 만들지 않는다.
    set_contact_auto(C.into(), false, None).unwrap();
    set_contact_auto("주소 아님".into(), false, None).unwrap();
    assert!(find(C).is_none());
    assert_eq!(get_contacts().entries.len(), 2);

    // 지우면 자동 승인도 함께 빠진다.
    remove_contact(A.into(), None).unwrap();
    assert!(find(A).is_none());
    assert!(trusted_now().is_empty());

    assert!(save_contact("주소 아님".into(), "".into(), "".into(), Some(true), None).is_err());
    let other = crate::policy::SUPPORTED_CHAIN_IDS
        .into_iter()
        .find(|c| *c != crate::chain::active_chain().chain_id)
        .unwrap();
    assert!(
        save_contact(A.into(), "".into(), "".into(), None, Some(other)).is_err(),
        "화면이 보던 네트워크가 지금 네트워크와 다르면 고치지 않는다"
    );
    assert!(find(A).is_none());
    assert!(set_contact_auto(B.into(), true, Some(other)).is_err());
    assert!(remove_contact(B.into(), Some(other)).is_err());
    assert!(rename_contact_company("a".into(), "b".into(), Some(other)).is_err());
    assert_eq!(find(B).map(|c| c.auto), Some(false));
}

// 승인 때 자동 추가는 주소록에 없는 주소만 배운다 — 주소록에 있는 주소의 자동 승인은 사람이 스위치로 정한다.
#[test]
fn auto_learn_skips_listed_addresses() {
    let _d = crate::store::test_dir::use_temp("contacts-learn");
    let learn = |addr: &str| crate::trusted::record_trusted(addr, PHRASE.to_string().into());

    learn(A);
    assert_eq!(trusted_now(), vec![A.to_string()], "주소록에 없는 주소는 배운다");

    // 꺼 둔 주소 — 결제 한 번으로 다시 켜지지 않는다.
    set_contact_auto(A.into(), false, None).unwrap();
    learn(A);
    assert!(trusted_now().is_empty());
    // 이름표만 붙여 둔 주소도 마찬가지.
    save_contact(B.into(), "정산".into(), "".into(), None, None).unwrap();
    learn(B);
    assert!(trusted_now().is_empty());

    // 주소록을 못 읽으면 배우지 않는다(꺼 둔 주소인지 알 수 없다).
    std::fs::write(book_path_for(crate::chain::active_chain().chain_id).unwrap(), "{not json").unwrap();
    learn(C);
    assert!(trusted_now().is_empty());
}

// 화이트리스트 파일이 깨졌으면 — 알리고, 자동 승인을 바꾸는 일은 하지 않으며, 주소록도 그대로 둔다.
#[test]
fn broken_whitelist_blocks_changes() {
    let _d = crate::store::test_dir::use_temp("contacts-broken-wl");
    let chain = crate::chain::active_chain().chain_id;
    save_contact(A.into(), "정산".into(), "".into(), None, None).unwrap();
    let wl = budu_dir().unwrap().join(crate::policy::chain_file_name(chain, "trusted"));
    std::fs::write(&wl, "{not json").unwrap();

    let list = get_contacts();
    assert!(list.error.is_some());
    assert_eq!(list.entries.iter().map(|c| c.auto).collect::<Vec<_>>(), vec![false]);

    assert!(save_contact(B.into(), "".into(), "".into(), Some(true), None).is_err());
    assert!(find(B).is_none(), "자동 승인을 못 켰으면 주소록에도 넣지 않는다");
    assert!(set_contact_auto(A.into(), true, None).is_err());
    assert!(remove_contact(A.into(), None).is_err());
    assert!(find(A).is_some(), "자동 승인을 못 뺐으면 항목도 남긴다");
    assert_eq!(std::fs::read_to_string(&wl).unwrap(), "{not json");
}

// 잠긴 채(세션 없음) — 자동 승인을 바꾸는 일은 방향과 무관하게 잠금부터 묻고 아무것도 쓰지 않는다.
// 이름표만 바꾸는 일(별칭·회사·자동 승인이 꺼진 주소 지우기)은 비밀번호가 필요 없다.
#[test]
fn locked_wallet_asks_before_touching_auto() {
    use crate::seal_store::SEAL_NEEDS_UNLOCK;
    let _d = crate::store::test_dir::use_temp("contacts-locked");
    crate::wallet::import_wallet("pw123456".into(), PHRASE.into()).unwrap();
    let chain = crate::chain::active_chain().chain_id;
    let book = || std::fs::read_to_string(book_path_for(chain).unwrap()).unwrap_or_default();

    // 이름표만 — 잠겨 있어도 된다.
    save_contact(A.into(), "정산".into(), "부산해운".into(), None, None).unwrap();
    rename_contact_company("부산해운".into(), "부산해운(주)".into(), None).unwrap();
    let before = book();

    assert_eq!(save_contact(B.into(), "".into(), "".into(), Some(true), None).unwrap_err(), SEAL_NEEDS_UNLOCK);
    assert_eq!(set_contact_auto(A.into(), true, None).unwrap_err(), SEAL_NEEDS_UNLOCK);
    assert!(trusted_now().is_empty());
    assert_eq!(book(), before, "잠금에 막힌 호출은 주소록도 건드리지 않는다");

    // 켜져 있는 주소(비밀번호 승인 때 자동으로 들어온 주소)를 끄기·지우기도 잠금부터 — 조이는 방향이라도 서명 없이 쓰지 않는다.
    crate::trusted::record_trusted(B, PHRASE.to_string().into());
    assert_eq!(trusted_now(), vec![B.to_string()]);
    assert_eq!(set_contact_auto(B.into(), false, None).unwrap_err(), SEAL_NEEDS_UNLOCK);
    assert_eq!(remove_contact(B.into(), None).unwrap_err(), SEAL_NEEDS_UNLOCK);
    assert_eq!(trusted_now(), vec![B.to_string()]);
    assert_eq!(book(), before);

    // 꺼져 있는 주소를 끄기·지우기 = 화이트리스트가 안 바뀌므로 그냥 된다.
    set_contact_auto(A.into(), false, None).unwrap();
    remove_contact(A.into(), None).unwrap();
    assert!(find(A).is_none());
}

// 주소록 파일을 앱 밖에서 고쳐도 자율 결제가 통과하는 주소는 늘지 않는다. 깨진 파일은 덮지 않고,
// 그래도 자동 승인을 끄는 길은 열려 있다.
#[test]
fn book_file_never_grants_autopay() {
    let _d = crate::store::test_dir::use_temp("contacts-outside");
    let chain = crate::chain::active_chain().chain_id;
    let path = book_path_for(chain).unwrap();

    // 앱 밖에서 «자동 승인» 처럼 보이는 칸을 넣어도 무시된다.
    std::fs::write(&path, format!(r#"[{{"addr":"{A}","name":"정산","auto":true}}]"#)).unwrap();
    assert_eq!(find(A).map(|c| c.auto), Some(false));
    assert!(trusted_now().is_empty());
    assert!(!crate::trusted::is_trusted(A));

    add_trusted_addr(B.into(), None).unwrap();
    std::fs::write(&path, "{not json").unwrap();
    let list = get_contacts();
    assert!(list.error.is_some());
    assert_eq!(list.entries.len(), 1, "읽힌 쪽(화이트리스트)은 보여 준다");

    // 깨진 주소록에는 넣지 않고, 그때 자동 승인도 켜지 않는다.
    assert!(save_contact(A.into(), "".into(), "".into(), Some(true), None).is_err());
    assert_eq!(trusted_now(), vec![B.to_string()]);
    // 끄기·지우기는 화이트리스트부터 뺀다 — 주소록이 깨져 있어도 자동 승인은 빠진다.
    set_contact_auto(B.into(), false, None).unwrap();
    assert!(trusted_now().is_empty());
    add_trusted_addr(B.into(), None).unwrap();
    assert!(remove_contact(B.into(), None).is_err(), "주소록 항목은 못 지웠다고 알린다");
    assert!(trusted_now().is_empty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{not json", "깨진 파일은 덮지 않는다");
}
