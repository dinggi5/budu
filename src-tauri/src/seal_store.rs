// 설정 보호 — 쓰기 · 잠금 해제 · 자율 결제 문 · 앱 안에서 바꾸기 · 팝업(되돌리기 / 바뀐 값 사용). 규칙은 `seal`.
//
// 한 줄로: **자율 결제는 «지갑 키로 서명된 설정» 보다 느슨한 설정으로는 돌지 않는다.**
//
//   - 서명은 지갑 키(계정 0)로만 한다 — 잠금 해제된 세션(메모리의 니모닉)이나 방금 넣은 비밀번호로. 디스크의 평문 주소는 믿지 않는다.
//   - 새 지갑은 만들 때, 옛 지갑(1.3.1 이하)은 1.3.2 의 첫 잠금 해제 때 지금 값 그대로 서명한다(사람이 할 일 없음).
//     그때 지갑 파일에 «보호를 세웠다» 표시(wallet.rs v4)를 남긴다 — 나중에 보호 기록이 없어지면 «처음» 이 아니라 «지워짐» 이다.
//   - 앱 안의 변경은 잠금이 풀려 있으면 그 자리에서 다시 서명한다. 잠겨 있는데 자율 결제가 켜진 채로 느슨해지는 변경이면
//     `SEAL_NEEDS_UNLOCK` — 화면이 비밀번호로 잠금을 풀고 다시 시도한다(조이는 변경·자율이 다 꺼진 상태는 그냥 쓴다).
//   - 앱 밖에서 느슨해졌으면(그리고 자율 결제가 켜져 있으면) 값은 그대로 쓰되 자율 결제만 승인 창으로 가고, 큰 창에
//     «앱 외부에서 앱 설정을 강제로 바꿨습니다» 팝업이 뜬다. [되돌리기] = 서명된 값으로 / [바뀐 값 사용] = 비밀번호로 다시 서명.
//   - 자율 결제가 어느 네트워크에서도 꺼져 있으면 지킬 문이 없다 — 잠금 해제 때 지금 값으로 다시 서명한다(팝업 없음).
//     그 사이 앱 밖에서 넣은 주소는 그때 받아들여진다(설정 화면의 화이트리스트에 보인다) — 알고 둔 빈틈.

use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use zeroize::Zeroizing;

use crate::agent_shared::{self as a, SignedNote};
use crate::i18n::{tf, ts};
use crate::seal::{self, AgentChange, Diff, SealLimits, Sealed};
use crate::store::{budu_dir, now_secs, write_json};

/// 잠긴 채 자율 결제를 넓히려 했다 — 화면이 비밀번호로 세션을 풀고 같은 일을 다시 한다.
pub(crate) const SEAL_NEEDS_UNLOCK: &str = "SEAL_NEEDS_UNLOCK";

/// 보호 기록 쓰기는 한 번에 하나.
static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 잠금 해제 때 «표시는 있는데 기록이 없다(지워짐)» 를 봤다. 다시 서명하면 내린다. 잠긴 동안의 팝업 판정이 쓴다
/// (표시는 비밀번호로만 읽을 수 있어서 잠긴 동안엔 이것밖에 없다).
static MISSING: AtomicBool = AtomicBool::new(false);

fn account0_of(phrase: &str) -> Result<String, String> {
    crate::wallet::signer_for_account(phrase, 0).map(|k| k.address())
}

/// 잠긴 동안(니모닉 없음) 쓰는 계정 0 — wallet.enc 평문. **보이기·잠긴 채 쓰기 판정에만** 쓴다. 자율 결제 문은 늘 니모닉에서 파생한다.
fn file_account0() -> Option<String> {
    crate::wallet::read_encrypted().ok().map(|w| w.address.trim().to_string())
}

fn sealed_for(account0: &str) -> Option<Sealed> {
    seal::read(&budu_dir().ok()?, account0).map(|b| b.sealed)
}

pub(crate) fn to_seal_limits(m: &BTreeMap<String, crate::settings::NetLimits>) -> BTreeMap<String, SealLimits> {
    m.iter()
        .map(|(id, l)| {
            (
                id.clone(),
                SealLimits {
                    single_usdc: l.single_usdc.clone(),
                    daily_usdc: l.daily_usdc.clone(),
                    auto_approve_usdc: l.auto_approve_usdc.clone(),
                },
            )
        })
        .collect()
}

/// 지금 파일의 보호 대상 값. 화이트리스트 파일이 깨졌으면 Err(무엇과 비교할지 모른다 — 부르는 쪽이 닫힌 쪽으로).
pub(crate) fn current() -> Result<Sealed, String> {
    let s = crate::settings::read_settings();
    let mut trusted = BTreeMap::new();
    for id in crate::policy::SUPPORTED_CHAIN_IDS {
        trusted.insert(id.to_string(), crate::trusted::read_trusted_for(id)?);
    }
    let agents = crate::agents::registry().agents.into_iter().map(|e| (e.id, e.pubkey)).collect();
    Ok(Sealed {
        limits: to_seal_limits(&s.limits),
        auto_trusted_only: s.auto_trusted_only,
        auto_learn_trusted: s.auto_learn_trusted,
        trusted,
        agents,
    })
}

fn write(phrase: &str, v: &Sealed) -> Result<(), String> {
    let signer = crate::wallet::signer_for_account(phrase, 0)?;
    let body = seal::body_text(&signer.address(), now_secs(), v);
    let msg = a::offchain_message(body.as_bytes()).ok_or(ts!("설정이 너무 깁니다", "The settings are too long"))?;
    let note = SignedNote {
        message: body,
        signer: signer.address(),
        sig: bs58::encode(signer.sign(&msg)).into_string(),
    };
    let _g = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    write_json(seal::seal_path(&budu_dir()?), &note)?;
    MISSING.store(false, Ordering::SeqCst);
    Ok(())
}

/// 지금 값을 그대로 서명한다 — 지갑 만들기·가져오기, 잠금 해제의 첫 보호, [바뀐 값 사용].
pub(crate) fn seal_now(phrase: &str) -> Result<(), String> {
    write(phrase, &current()?)
}

/// 지켜야 할 일이 생겼나 — 자율 결제가 켜져 있고, 기록이 지워졌거나 파일이 기록보다 느슨하다.
fn danger(cur: &Sealed, sealed: Option<&Sealed>, missing: bool) -> bool {
    if !seal::autopay_on(cur) {
        return false;
    }
    match sealed {
        Some(s) => seal::loosens(cur, s),
        None => missing,
    }
}

// ── 자율 결제 문 ─────────────────────────────────────────────────────────────────────────────

/// 자율 결제를 해도 되는가 — 니모닉에서 파생한 계정 0 의 서명이 맞고, 파일이 그보다 느슨하지 않을 때만.
/// 아니면 승인 창(사람)으로 간다. 팝업을 띄우는 건 부르는 쪽(`refused`).
pub(crate) fn autopay_ok(phrase: &str) -> bool {
    let (Ok(a0), Ok(cur)) = (account0_of(phrase), current()) else {
        return false;
    };
    match sealed_for(&a0) {
        Some(s) => !seal::loosens(&cur, &s),
        None => false,
    }
}

/// 자율 결제를 막았다 — 바뀐 값이 있으면 팝업을 띄운다(기록이 깨졌을 뿐인 다른 이유면 조용히 승인 창으로만).
pub(crate) fn refused() {
    if check(None).state != "ok" {
        notify();
    }
}

// ── 잠금 해제 ─────────────────────────────────────────────────────────────────────────────

/// 비밀번호로 잠금을 푼 직후. `marked` = 지갑 파일에 보호 표시가 있었다. 돌려주는 값 = 지갑 파일이 표시를 지녀야 하는가
/// (`wallet::maybe_upgrade_kdf` 의 `protect`) — 보호 기록이 있거나 방금 썼을 때만 true.
pub(crate) fn on_unlock(phrase: &str, marked: bool) -> bool {
    let (Ok(a0), Ok(cur)) = (account0_of(phrase), current()) else {
        return marked;
    };
    let sealed = sealed_for(&a0);
    let missing = sealed.is_none() && marked;
    if danger(&cur, sealed.as_ref(), missing) {
        MISSING.store(missing, Ordering::SeqCst);
        notify();
        return true;
    }
    // 지킬 일이 없다 — 처음(옛 지갑)·조이기만 한 변경·자율이 다 꺼진 상태. 지금 값으로 맞춘다.
    if sealed.as_ref() == Some(&cur) {
        return true;
    }
    write(phrase, &cur).is_ok() || marked
}

// ── 앱 안에서 바꾸기 ─────────────────────────────────────────────────────────────────────────

/// 보호 대상 칸을 바꾸는 앱 안의 일 하나. `begin` 이 미리 보고, 쓴 뒤 `done` 이 (풀려 있었으면) 다시 서명한다.
pub(crate) struct Change {
    reseal: Option<Zeroizing<String>>,
}

impl Change {
    /// `edit` = 지금 값에 이 변경을 얹는 함수(판정용 — 실제 쓰기는 부르는 쪽).
    /// 세션이 풀려 있으면 그 니모닉으로, 아니면 `phrase`(방금 넣은 비밀번호에서 푼 것 — 승인 창의 자동 학습)로 다시 서명한다.
    pub(crate) fn begin(edit: impl FnOnce(&mut Sealed), phrase: Option<Zeroizing<String>>) -> Result<Change, String> {
        let Ok(cur) = current() else {
            // 지금 값을 모르면(화이트리스트 파일 깨짐) 판정하지 않는다 — 그 일의 자체 검사가 막는다. 다시 서명도 안 한다.
            return Ok(Change { reseal: None });
        };
        let mut cand = cur.clone();
        edit(&mut cand);
        if let Some(p) = phrase.or_else(crate::session::peek_phrase) {
            // 이미 바뀐 값 팝업이 떠 있어야 하는 상태면 다시 서명하지 않는다 — 앱 밖의 변경을 앱 안의 한 번이 덮어 받아들이면 안 된다.
            let sealed = account0_of(&p).ok().and_then(|a0| sealed_for(&a0));
            let reseal = !danger(&cur, sealed.as_ref(), sealed.is_none() && MISSING.load(Ordering::SeqCst));
            return Ok(Change { reseal: reseal.then_some(p) });
        }
        // 잠겨 있다 — 자율 결제가 켜진 채 서명보다 느슨해지는 변경만 멈춘다.
        if cand == cur || !seal::autopay_on(&cand) {
            return Ok(Change { reseal: None });
        }
        let sealed = file_account0().and_then(|a0| sealed_for(&a0));
        match sealed {
            Some(s) if !seal::loosens(&cand, &s) => Ok(Change { reseal: None }),
            _ => Err(SEAL_NEEDS_UNLOCK.into()),
        }
    }

    pub(crate) fn done(self) {
        if let Some(p) = self.reseal {
            let _ = seal_now(&p);
        }
    }
}

// ── 팝업 ──────────────────────────────────────────────────────────────────────────────────

/// 큰 창을 띄우고 화면에 «다시 확인» 을 알린다.
fn notify() {
    use tauri::Emitter as _;
    if let Some(app) = crate::APP.get() {
        crate::appwin::show(app);
        let _ = app.emit("seal-changed", ());
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct SealItem {
    pub(crate) label: String,
    /// 전 → 후. 주소 추가·AI 키처럼 값이 하나면 빈 칸.
    pub(crate) before: String,
    pub(crate) after: String,
}

/// 팝업 상태 — `state`: "ok" · "changed"(바뀐 칸을 안다) · "missing"(보호 기록이 지워져 무엇이 바뀌었는지 모른다).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct SealCheck {
    pub(crate) state: &'static str,
    pub(crate) items: Vec<SealItem>,
}

fn net_name(id: &str) -> String {
    match id.parse::<u64>().ok() {
        Some(crate::policy::SOLANA_MAINNET_ID) => ts!("메인넷", "Mainnet").to_string(),
        Some(crate::policy::SOLANA_DEVNET_ID) => ts!("데브넷", "Devnet").to_string(),
        _ => id.to_string(),
    }
}

fn short_addr(x: &str) -> String {
    let x = x.trim();
    if x.chars().count() <= 12 {
        return x.to_string();
    }
    let head: String = x.chars().take(4).collect();
    let tail: String = x.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{head}…{tail}")
}

fn agent_name(id: &str) -> &str {
    match id {
        "claude-code" => "Claude Code",
        "codex" => "Codex",
        "antigravity" => "Antigravity",
        other => other,
    }
}

fn amount(v: &str) -> String {
    match v.trim() {
        "" => ts!("모름", "unknown").to_string(),
        "0" => ts!("없음", "none").to_string(),
        n => format!("{n} USDC"),
    }
}

fn on_off(b: bool) -> String {
    if b { ts!("켜짐", "on") } else { ts!("꺼짐", "off") }.to_string()
}

fn item(d: &Diff) -> SealItem {
    match d {
        Diff::Limit(id, name, before, after) => {
            let what = match *name {
                "single_usdc" => ts!("결제당 한도", "per-payment limit"),
                "daily_usdc" => ts!("하루 한도", "daily limit"),
                _ => ts!("자율 결제 금액", "autopay amount"),
            };
            let (before, after) = if *name == "auto_approve_usdc" && before.trim() == "0" {
                (ts!("꺼짐", "off").to_string(), amount(after))
            } else {
                (amount(before), amount(after))
            };
            SealItem { label: format!("{} {what}", net_name(id)), before, after }
        }
        Diff::Toggle(name, before, after) => SealItem {
            label: match *name {
                "auto_trusted_only" => ts!("화이트리스트 자율 결제", "Whitelist autopay"),
                _ => ts!("승인한 주소를 화이트리스트에 추가", "Add approved addresses to the whitelist"),
            }
            .to_string(),
            before: on_off(*before),
            after: on_off(*after),
        },
        Diff::Trusted(id, addr, added) => SealItem {
            label: if *added {
                tf!("{} 화이트리스트에 추가: {}", "Added to the {} whitelist: {}", net_name(id), short_addr(addr))
            } else {
                tf!("{} 화이트리스트에서 삭제: {}", "Removed from the {} whitelist: {}", net_name(id), short_addr(addr))
            },
            before: String::new(),
            after: String::new(),
        },
        Diff::Agent(id, ch) => SealItem {
            label: match ch {
                AgentChange::Added => tf!("AI 연결 추가: {}", "AI connection added: {}", agent_name(id)),
                AgentChange::Changed => tf!("AI 키 바뀜: {}", "AI key changed: {}", agent_name(id)),
                AgentChange::Removed => tf!("AI 연결 삭제: {}", "AI connection removed: {}", agent_name(id)),
            },
            before: String::new(),
            after: String::new(),
        },
    }
}

/// 팝업 판정. `phrase` 가 있으면(세션) 니모닉의 계정 0, 없으면 지갑 파일의 평문 주소로 — 보이기용.
fn check(phrase: Option<&str>) -> SealCheck {
    let ok = SealCheck { state: "ok", items: Vec::new() };
    let Ok(cur) = current() else { return ok };
    let a0 = match phrase {
        Some(p) => account0_of(p).ok(),
        None => crate::session::peek_phrase().and_then(|p| account0_of(&p).ok()).or_else(file_account0),
    };
    let Some(a0) = a0 else { return ok };
    let sealed = sealed_for(&a0);
    let missing = sealed.is_none() && MISSING.load(Ordering::SeqCst);
    if !danger(&cur, sealed.as_ref(), missing) {
        return ok;
    }
    match sealed {
        Some(s) => SealCheck { state: "changed", items: seal::diffs(&s, &cur).iter().map(item).collect() },
        None => SealCheck { state: "missing", items: Vec::new() },
    }
}

#[tauri::command]
pub(crate) fn seal_check() -> SealCheck {
    check(None)
}

/// [바뀐 값 사용] — 비밀번호로 지금 값을 다시 서명한다(지갑 파일 표시도 세운다).
#[tauri::command]
pub(crate) fn seal_accept(password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let w = crate::wallet::read_encrypted()?;
    let (phrase, _) = crate::wallet::decrypt_wallet_marked(&w, &password)?;
    seal_now(&phrase)?;
    crate::wallet::maybe_upgrade_kdf(&w, &phrase, &password, true);
    Ok(())
}

/// [되돌리기] — 서명된 값으로 파일을 되돌린다. 권한을 줄이는 쪽이라 비밀번호를 묻지 않는다. 기록이 지워졌으면 되돌릴 값이 없다.
#[tauri::command]
pub(crate) fn seal_revert() -> Result<(), String> {
    let a0 = crate::session::peek_phrase()
        .and_then(|p| account0_of(&p).ok())
        .or_else(file_account0)
        .ok_or(ts!("지갑을 읽지 못했습니다", "Couldn't read the wallet"))?;
    let s = sealed_for(&a0).ok_or(ts!(
        "되돌릴 값이 없습니다. 설정 화면에서 값을 확인해 주십시오.",
        "There's nothing to restore. Check the values in Settings."
    ))?;
    crate::settings::restore_sealed(&s)?;
    for id in crate::policy::SUPPORTED_CHAIN_IDS {
        let list = s.trusted.get(&id.to_string()).cloned().unwrap_or_default();
        crate::trusted::replace_trusted_for(id, &list)?;
    }
    crate::agents::restore_registry(&s.agents)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lim(s: &str, d: &str, a: &str) -> SealLimits {
        SealLimits { single_usdc: s.into(), daily_usdc: d.into(), auto_approve_usdc: a.into() }
    }

    fn v(auto: &str) -> Sealed {
        Sealed {
            limits: [("101".to_string(), lim("5", "20", auto))].into(),
            auto_trusted_only: true,
            ..Default::default()
        }
    }

    /// 지킬 일 = 자율이 켜져 있고(어느 네트워크든) 기록보다 느슨하거나 기록이 지워짐. 자율이 다 꺼져 있으면 언제나 아니다.
    #[test]
    fn danger_needs_autopay_on() {
        let sealed = v("1");
        let mut loose = v("1");
        loose.auto_trusted_only = false;
        assert!(danger(&loose, Some(&sealed), false));
        assert!(!danger(&v("1"), Some(&sealed), false));
        let mut off = v("0");
        off.auto_trusted_only = false;
        assert!(!danger(&off, Some(&sealed), false), "자율이 꺼져 있으면 지킬 문이 없다");
        assert!(danger(&v("1"), None, true), "표시는 있는데 기록이 지워짐");
        assert!(!danger(&v("1"), None, false), "처음(옛 지갑)");
        assert!(!danger(&v("0"), None, true));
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
        let p = budu_dir().unwrap().join(crate::policy::chain_file_name(crate::chain::active_chain().chain_id, "trusted"));
        write_json(p, &list).unwrap();
    }

    /// 한 바퀴 — 옛 지갑의 첫 잠금 해제가 보호를 세우고, 앱 밖에서 주소를 넣으면 자율 결제가 멈추고 팝업, [되돌리기] 로 풀린다.
    /// 기록을 지우면 «지워짐», [바뀐 값 사용] 으로 다시 서명. 자율이 다 꺼져 있으면 잠금 해제가 그냥 받아들인다.
    /// 잠긴 채(세션 없음) 자율을 넓히는 앱 안의 변경은 `SEAL_NEEDS_UNLOCK`, 조이는 변경은 그냥 된다.
    #[test]
    fn protection_round_trip() {
        let _d = crate::store::test_dir::use_temp("seal-flow");
        crate::wallet::import_wallet("pw".into(), PHRASE.into()).unwrap();
        std::fs::remove_file(seal::seal_path(&budu_dir().unwrap())).unwrap(); // 옛 지갑처럼 — 기록 없음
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
        assert!(crate::trusted::read_trusted_for(crate::chain::active_chain().chain_id).unwrap().is_empty());

        // 잠긴 채 — 넓히는 변경은 잠금부터, 조이는 변경은 그냥.
        let e = crate::trusted::add_trusted_addr(EVIL.into(), None).unwrap_err();
        assert_eq!(e, SEAL_NEEDS_UNLOCK);
        assert!(crate::trusted::remove_trusted_addr(EVIL.into(), None).is_ok());

        // 기록을 지우면 — 표시가 있으니 «지워짐».
        std::fs::remove_file(seal::seal_path(&budu_dir().unwrap())).unwrap();
        assert!(on_unlock(PHRASE, true));
        assert!(!autopay_ok(PHRASE));
        assert_eq!(check(Some(PHRASE)).state, "missing");
        seal_accept("pw".into()).unwrap();
        assert!(autopay_ok(PHRASE));
        assert_eq!(check(Some(PHRASE)).state, "ok");

        // 자율이 다 꺼져 있으면 지킬 문이 없다 — 앱 안의 변경도 잠금 없이, 잠금 해제는 지금 값을 받아들인다.
        set_auto("0");
        assert!(crate::trusted::add_trusted_addr(EVIL.into(), None).is_ok());
        assert_eq!(check(Some(PHRASE)).state, "ok");
        assert!(on_unlock(PHRASE, true));
        let a0 = account0_of(PHRASE).unwrap();
        assert!(sealed_for(&a0).unwrap().trusted.values().any(|l| l.iter().any(|x| x == EVIL)), "잠금 해제가 주소까지 받아들였다");
        // 앱 밖에서 자율을 켜는 것 자체가 넓히는 변경이다.
        set_auto("1");
        assert!(!autopay_ok(PHRASE));
        assert_eq!(check(Some(PHRASE)).state, "changed");
    }

    #[test]
    fn popup_items_read_like_sentences() {
        let it = item(&Diff::Limit("101".into(), "daily_usdc", "50".into(), "500".into()));
        assert!(it.label.ends_with(ts!("하루 한도", "daily limit")));
        assert_eq!((it.before.as_str(), it.after.as_str()), ("50 USDC", "500 USDC"));
        let it = item(&Diff::Limit("101".into(), "auto_approve_usdc", "0".into(), "3".into()));
        assert_eq!((it.before.as_str(), it.after.as_str()), (ts!("꺼짐", "off"), "3 USDC"));
        let it = item(&Diff::Trusted("101".into(), "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk".into(), true));
        assert!(it.label.contains("HAgk…Kpqk"), "{}", it.label);
    }
}
