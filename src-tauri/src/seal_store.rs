// 설정 보호 — 쓰기 · 잠금 해제 · 자율 결제 문 · 앱 안에서 바꾸기 · 팝업(되돌리기 / 바뀐 값 사용). 규칙은 `seal`.
//
// 한 줄로: **자율 결제는 «지갑 키로 서명된 설정» 보다 느슨한 설정으로는 돌지 않는다.**
//
//   - 서명은 지갑 키(계정 0)로만 한다 — 잠금 해제된 세션(메모리의 니모닉)이나 방금 넣은 비밀번호로. 디스크의 평문 주소는 믿지 않는다.
//   - 새 지갑은 만들 때, 옛 지갑(1.3.1 이하)은 1.3.2 의 첫 잠금 해제 때 지금 값 그대로 서명한다(사람이 할 일 없음).
//     그때 지갑 파일에 «보호를 세웠다» 표시(wallet.rs v4)를 남긴다 — 나중에 보호 기록이 없어지면 «처음» 이 아니라 «지워짐» 이다.
//   - 앱 안의 변경은 **언제나** 그 자리에서 다시 서명한다 — 서명이 곧 «앱이 믿는 지금 값» 이어야 앱 밖의 변경을 가려낸다.
//     잠겨 있으면 방향(조임·풂)·자율 여부와 무관하게 `SEAL_NEEDS_UNLOCK` — 화면이 비밀번호로 잠금을 풀고 다시 시도한다.
//     (조이는 변경을 서명 없이 두면, 앱 밖에서 그걸 조용히 되돌려도 서명과 같아 보인다)
//   - 앱 밖에서 느슨해졌으면 값은 그대로 쓰되 자율 결제만 승인 창으로 가고, 큰 창에
//     «앱 외부에서 앱 설정을 강제로 바꿨습니다» 팝업이 뜬다. [되돌리기] = 서명된 값으로 / [바뀐 값 사용] = 비밀번호로 다시 서명.
//     자율이 꺼져 있어도 똑같다 — 꺼 둔 채 주소를 넣고 나중에 사람이 자율을 켜게 만드는 길을 막는다.
//   - 옛 기록을 다시 끼우는 것(되감기)은 이 프로세스가 본 가장 새 기록보다 오래된 기록을 «지워짐» 으로 본다.
//     앱을 다시 켜면 이 기억은 사라진다 — 알고 둔 빈틈(docs/ARCHITECTURE.md).
//   - 자율 결제 한 건은 검사 때 읽은 서명 값을 끝까지 들고 간다 — 검사 뒤에 파일을 풀어도 그 결제엔 안 먹힌다.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Mutex;
use zeroize::Zeroizing;

use crate::agent_shared::{self as a, SignedNote};
use crate::i18n::{tf, ts};
use crate::seal::{self, AgentChange, Diff, SealLimits, Sealed};
use crate::store::{budu_dir, now_secs, write_atomic_durable, DurableError};

mod gate;
mod popup;

#[cfg(test)]
pub(crate) use gate::autopay_ok;
pub(crate) use gate::{
    autopay_caps, autopay_sealed, on_unlock, refused, sealed_auto, sealed_trusts,
    with_autopay_seal, Change,
};
pub(crate) use popup::SealCheck;
#[cfg(test)]
use popup::item;
use popup::{check, check_with, notify, verify_expected_digest};

/// 잠긴 채 보호 대상 칸을 바꾸려 했다(방향 무관) — 화면이 비밀번호로 세션을 풀고 같은 일을 다시 한다.
pub(crate) const SEAL_NEEDS_UNLOCK: &str = "SEAL_NEEDS_UNLOCK";

/// 보호 기록 쓰기는 한 번에 하나.
static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 프로세스 내 보호 상태 — `(seal.json 경로, 계정 0)` 마다 마지막으로 본 기록·보호 이력·지워짐 플래그를 한 잠금 안에 둔다.
/// 서명자까지 열쇠에 넣는다 — 평문 주소를 바꿔 남의 키로 지은 큰 시각의 기록이 진짜 기록을 «되감기» 로 만들지 못하게.
/// 잠금 순서는 WRITE → STATE 하나뿐.
struct SealState {
    latest: BTreeMap<(PathBuf, String), (u64, Sealed)>,
    protected: BTreeSet<(PathBuf, String)>,
    missing: BTreeSet<(PathBuf, String)>,
}

static STATE: Mutex<SealState> = Mutex::new(SealState {
    latest: BTreeMap::new(),
    protected: BTreeSet::new(),
    missing: BTreeSet::new(),
});

fn state() -> std::sync::MutexGuard<'static, SealState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn state_key(account0: &str) -> Option<(PathBuf, String)> {
    let dir = budu_dir().ok()?;
    Some((seal::seal_path(&dir), account0.trim().to_string()))
}

fn is_missing(account0: &str) -> bool {
    let Some(key) = state_key(account0) else {
        return false;
    };
    state().missing.contains(&key)
}

fn set_missing(account0: &str, missing: bool) {
    let Some(key) = state_key(account0) else {
        return;
    };
    let mut st = state();
    if missing {
        st.missing.insert(key);
    } else {
        st.missing.remove(&key);
    }
}

fn account0_of(phrase: &str) -> Result<String, String> {
    crate::wallet::signer_for_account(phrase, 0).map(|k| k.address())
}

/// 잠긴 동안(니모닉 없음) 쓰는 계정 0 — wallet.enc 평문. **보이기·잠긴 채 쓰기 판정에만** 쓴다. 자율 결제 문은 늘 니모닉에서 파생한다.
fn file_account0() -> Option<String> {
    crate::wallet::read_encrypted()
        .ok()
        .map(|w| w.address.trim().to_string())
}

/// v4 AAD 로 복호화된 지갑임을 기록한다 — 수동 결제(세션 미해제) 경로에서도 보호 이력을
/// 인식해 누락된 `seal.json` 을 자동 학습이 조용히 다시 봉인하지 못하게 막는다.
pub(crate) fn note_protected(phrase: &str) {
    if let Ok(a0) = account0_of(phrase) {
        if let Some(key) = state_key(&a0) {
            state().protected.insert(key);
        }
    }
}

/// 서명이 맞는 기록의 값. 이미 본 것보다 오래된 기록(되감기)이거나, 보호 기록이 있었는데 삭제·손상·재서명 실패됐으면
/// None 이고 «지워짐» 으로 표시한다.
fn sealed_for(account0: &str) -> Option<Sealed> {
    let dir = budu_dir().ok()?;
    let key = (seal::seal_path(&dir), account0.trim().to_string());
    let mut st = state();
    if st.missing.contains(&key) {
        return None;
    }
    let Some(b) = seal::read(&dir, account0) else {
        if st.latest.contains_key(&key) || st.protected.contains(&key) {
            st.missing.insert(key);
        }
        return None;
    };
    if let Some((at, v)) = st.latest.get(&key) {
        if b.issued_at < *at || (b.issued_at == *at && b.sealed != *v) {
            st.missing.insert(key);
            return None;
        }
    }
    st.latest.insert(key.clone(), (b.issued_at, b.sealed.clone()));
    st.protected.insert(key);
    Some(b.sealed)
}

pub(crate) fn to_seal_limits(
    m: &BTreeMap<String, crate::settings::NetLimits>,
) -> BTreeMap<String, SealLimits> {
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
    // 같은 이름이 둘이면 첫 항목 — 결제 판정(`Registry::key_of`)과 같은 규칙이어야 둘이 다른 키를 보지 않는다.
    let mut agents = BTreeMap::new();
    for e in crate::agents::registry().agents {
        agents.entry(e.id).or_insert(e.pubkey);
    }
    Ok(Sealed {
        limits: to_seal_limits(&s.limits),
        auto_trusted_only: s.auto_trusted_only,
        auto_learn_trusted: s.auto_learn_trusted,
        trusted,
        agents,
    })
}

fn validate_seal_limits(v: &Sealed) -> Result<(), String> {
    for l in v.limits.values() {
        if crate::policy::parse_amount(&l.single_usdc, 6).is_err()
            || crate::policy::parse_amount(&l.daily_usdc, 6).is_err()
            || crate::policy::parse_amount(&l.auto_approve_usdc, 6).is_err()
        {
            return Err(ts!(
                "올바르지 않은 한도 값이 있어 새 기준으로 저장할 수 없습니다. 되돌리기를 누르거나 설정에서 한도 값을 고쳐 주십시오.",
                "One or more limit values aren't valid numbers, so they can't be sealed. Restore the previous settings or fix the limit in Settings."
            )
            .into());
        }
    }
    Ok(())
}

fn write(phrase: &str, v: &Sealed) -> Result<(), String> {
    validate_seal_limits(v)?;
    let signer = crate::wallet::signer_for_account(phrase, 0)?;
    let _g = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = budu_dir()?;
    let path = seal::seal_path(&dir);
    let key = (path.clone(), signer.address());
    let mut st = state();
    // 발행 시각은 늘 앞으로만 — 같은 초에 두 번 써도 앞의 기록이 «더 새것» 으로 남지 않게.
    let at = now_secs().max(st.latest.get(&key).map_or(0, |(t, _)| t.saturating_add(1)));
    let body = seal::body_text(&signer.address(), at, v);
    let msg = a::offchain_message(body.as_bytes())
        .ok_or(ts!("설정이 너무 깁니다", "The settings are too long"))?;
    let note = SignedNote {
        message: body,
        signer: signer.address(),
        sig: bs58::encode(signer.sign(&msg)).into_string(),
    };
    let json = serde_json::to_string_pretty(&note)
        .map_err(|e| tf!("직렬화 실패: {e}", "Couldn't serialize the data: {e}"))?;
    match write_atomic_durable(&path, json.as_bytes()) {
        Ok(()) => {}
        Err(DurableError::NotDurable(e)) => {
            if std::fs::File::open(&dir).and_then(|d| d.sync_all()).is_err() {
                return Err(e);
            }
        }
        Err(DurableError::NotWritten(e)) => return Err(e),
    }
    st.latest.insert(key.clone(), (at, v.clone()));
    st.protected.insert(key.clone());
    st.missing.remove(&key);
    Ok(())
}

/// 지금 값을 그대로 서명한다 — 지갑 만들기·가져오기, 잠금 해제의 첫 보호, [바뀐 값 사용].
pub(crate) fn seal_now(phrase: &str) -> Result<(), String> {
    write(phrase, &current()?)
}

/// 앱 밖의 변경이 있나 — 기록이 지워졌거나(되감기 포함) 파일이 기록보다 느슨하다. 자율이 꺼져 있어도 똑같이 본다.
fn danger(cur: &Sealed, sealed: Option<&Sealed>, missing: bool) -> bool {
    match sealed {
        Some(s) => seal::loosens(cur, s),
        None => missing,
    }
}

#[tauri::command]
pub(crate) fn seal_check() -> SealCheck {
    check(None)
}

/// [바뀐 값 사용] — 비밀번호로 지금 값을 다시 서명한다(지갑 파일 표시도 세운다).
/// `expected_digest` 가 있으면 팝업에 보인 스냅샷과 승인 시점의 디스크 상태가 일치할 때만 서명한다.
#[tauri::command]
pub(crate) fn seal_accept(
    password: String,
    expected_digest: Option<String>,
) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let pre = current()?;
    verify_expected_digest(&pre, expected_digest.as_deref())?;
    let w = crate::wallet::read_encrypted()?;
    let (phrase, marked) = crate::wallet::decrypt_wallet_marked(&w, &password)?;
    let cur = current()?;
    verify_expected_digest(&cur, expected_digest.as_deref())?;
    write(&phrase, &cur)?;
    crate::wallet::maybe_upgrade_kdf(&w, &phrase, &password, marked, true);
    Ok(())
}

/// 보호 기록이 지워졌을 때의 [닫기] — 알린 지금 값을 새 기준으로 서명한다. 풀린 세션의 니모닉으로만,
/// 잠겨 있으면 `SEAL_NEEDS_UNLOCK`(화면이 비밀번호로 풀고 다시). «지워짐» 이 아닐 때는 아무것도 안 한다 —
/// 바뀐 칸을 아는 경우는 [되돌리기] / [바뀐 값 사용](비밀번호) 으로만.
#[tauri::command]
pub(crate) fn seal_adopt(expected_digest: Option<String>) -> Result<(), String> {
    let phrase = crate::session::peek_phrase().ok_or(SEAL_NEEDS_UNLOCK)?;
    let a0 = account0_of(&phrase)?;
    let cur = current()?;
    if check_with(&a0, &cur).state != "missing" {
        return Ok(());
    }
    verify_expected_digest(&cur, expected_digest.as_deref())?;
    write(&phrase, &cur)
}

/// [되돌리기] — 서명된 값으로 파일을 되돌린다. 되돌리기가 현재 파일보다 어떤 칸이라도 넓히면 잠금 해제부터 요구한다.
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
    if let Ok(cur) = current() {
        if seal::loosens(&s, &cur) && crate::session::peek_phrase().is_none() {
            return Err(SEAL_NEEDS_UNLOCK.into());
        }
    }
    crate::settings::restore_sealed(&s)?;
    for id in crate::policy::SUPPORTED_CHAIN_IDS {
        let list = s.trusted.get(&id.to_string()).cloned().unwrap_or_default();
        crate::trusted::replace_trusted_for(id, &list)?;
    }
    crate::agents::restore_registry(&s.agents)?;
    Ok(())
}

#[cfg(test)]
mod tests;
