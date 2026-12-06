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
    crate::wallet::read_encrypted().ok().map(|w| w.address.trim().to_string())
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
    let msg = a::offchain_message(body.as_bytes()).ok_or(ts!("설정이 너무 깁니다", "The settings are too long"))?;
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

// ── 자율 결제 문 ─────────────────────────────────────────────────────────────────────────────

/// 자율 결제를 해도 되는가 — 니모닉에서 파생한 계정 0 의 서명이 맞고, 파일이 그보다 느슨하지 않을 때만
/// 파일 값과 서명된 값 중 더 엄격한 쪽을 돌려준다.
/// 부르는 쪽은 이 값으로 다시 판정하고(`sealed_auto`·`sealed_trusts`), 결제 끝까지 들고 간다(`with_autopay_seal`) —
/// 검사 뒤에 파일을 바꿔치기해도 그 결제엔 안 먹힌다. None 이면 승인 창(사람). 팝업은 부르는 쪽(`refused`).
pub(crate) fn autopay_sealed(phrase: &str) -> Option<Sealed> {
    let (Ok(a0), Ok(cur)) = (account0_of(phrase), current()) else {
        return None;
    };
    sealed_for(&a0)
        .filter(|s| !seal::loosens(&cur, s))
        .map(|s| seal::stricter(&cur, &s))
}

#[cfg(test)]
pub(crate) fn autopay_ok(phrase: &str) -> bool {
    autopay_sealed(phrase).is_some()
}

/// 서명된 값의 이 네트워크 자율 금액과 파일 값 중 엄격한 쪽. 서명에 없는 네트워크면 꺼짐.
pub(crate) fn sealed_auto(s: &Sealed, chain_id: u64, file: &str) -> String {
    match s.limits.get(&chain_id.to_string()) {
        Some(l) => seal::auto_stricter(file, &l.auto_approve_usdc),
        None => "0".into(),
    }
}

/// 서명된 화이트리스트에 이 주소가 있나.
pub(crate) fn sealed_trusts(s: &Sealed, chain_id: u64, addr: &str) -> bool {
    let addr = crate::trusted::normalize_addr(addr);
    s.trusted.get(&chain_id.to_string()).is_some_and(|l| l.contains(&addr))
}

tokio::task_local! {
    /// 자율 결제 한 건이 검사 때 읽은 서명 값.
    static AUTOPAY: Sealed;
}

/// 자율 결제 한 건을 그 서명 값과 함께 돈다. 안쪽은 힙에 올린다(`chain::with_pinned_chain` 의 스택 이유와 같다).
pub(crate) fn with_autopay_seal<F: std::future::Future>(s: Sealed, fut: F) -> impl std::future::Future<Output = F::Output> {
    AUTOPAY.scope(s, Box::pin(fut))
}

/// 결제당·하루 한도 — 자율 결제 도중이면 서명된 값과 엄격한 쪽, 아니면(사람이 승인) 파일 그대로.
pub(crate) fn autopay_caps(single: &str, daily: &str) -> (String, String) {
    let id = crate::chain::active_chain().chain_id.to_string();
    AUTOPAY
        .try_with(|s| match s.limits.get(&id) {
            Some(l) => (seal::cap_stricter(single, &l.single_usdc), seal::cap_stricter(daily, &l.daily_usdc)),
            None => (single.to_string(), daily.to_string()),
        })
        .unwrap_or_else(|_| (single.to_string(), daily.to_string()))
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
    if marked {
        if let Some(key) = state_key(&a0) {
            state().protected.insert(key);
        }
    }
    let sealed = sealed_for(&a0);
    let missing = sealed.is_none() && (marked || is_missing(&a0));
    if danger(&cur, sealed.as_ref(), missing) {
        if missing {
            set_missing(&a0, true);
        }
        notify();
        return true;
    }
    // 앱 밖의 변경이 없다 — 처음(옛 지갑)이거나 조이기만 했다. 지금 값으로 맞춘다.
    if sealed.as_ref() == Some(&cur) {
        return true;
    }
    write(phrase, &cur).is_ok() || marked
}

// ── 앱 안에서 바꾸기 ─────────────────────────────────────────────────────────────────────────

/// 보호 대상 칸을 바꾸는 앱 안의 일 하나. `begin` 이 기대 상태를 계산해 두고, 쓴 뒤 `done` 이
/// 디스크 상태가 기대 상태와 정확히 일치할 때만 다시 서명한다(그 사이 끼어든 외부 변조를 서명하지 않음).
pub(crate) struct Change {
    reseal: Option<Zeroizing<String>>,
    cand: Sealed,
}

impl Change {
    /// `edit` = 지금 값에 이 변경을 얹는 함수(판정·기대 상태용 — 실제 쓰기는 부르는 쪽).
    /// `phrase`(방금 넣은 비밀번호에서 푼 것 — 승인 창의 자동 학습)나 풀린 세션의 니모닉으로 다시 서명한다.
    /// 둘 다 없는데 보호 대상 칸이 바뀌면 `SEAL_NEEDS_UNLOCK`.
    pub(crate) fn begin(edit: impl FnOnce(&mut Sealed), phrase: Option<Zeroizing<String>>) -> Result<Change, String> {
        let cur = current()?;
        let mut cand = cur.clone();
        edit(&mut cand);
        if let Some(p) = phrase.or_else(crate::session::peek_phrase) {
            // 이미 바뀐 값 팝업이 떠 있어야 하는 상태면 다시 서명하지 않는다 — 앱 밖의 변경을 앱 안의 한 번이 덮어 받아들이면 안 된다.
            let a0 = account0_of(&p).ok();
            let sealed = a0.as_deref().and_then(sealed_for);
            let missing = sealed.is_none() && a0.as_deref().is_some_and(is_missing);
            let reseal = !danger(&cur, sealed.as_ref(), missing);
            return Ok(Change { reseal: reseal.then_some(p), cand });
        }
        // 잠겨 있다 — 보호 대상 칸이 바뀌면(방향 무관) 잠금부터. 서명 없이 쓴 값은 앱 밖의 변경과 구별되지 않는다.
        if cand == cur {
            return Ok(Change { reseal: None, cand });
        }
        match file_account0() {
            Some(a0) if sealed_for(&a0).is_some() || is_missing(&a0) => Err(SEAL_NEEDS_UNLOCK.into()),
            // 아직 기록이 없다 — 옛 지갑의 첫 잠금 해제 전이면 그때 지금 값으로 세운다(지워졌으면 그때 «지워짐»).
            _ => Ok(Change { reseal: None, cand }),
        }
    }

    /// 쓴 뒤 현재 디스크 상태가 `begin` 때 계산한 기대 상태(`cand`)와 같을 때만 다시 서명한다.
    /// 그 사이 다른 설정이 외부에서 끼어들었거나 서명 저장에 실패하면 팝업을 띄운다.
    pub(crate) fn done(self) {
        let Some(p) = self.reseal else {
            refused();
            return;
        };
        if current().ok().as_ref() != Some(&self.cand) {
            refused();
            return;
        }
        if write(&p, &self.cand).is_err() {
            if let Ok(a0) = account0_of(&p) {
                set_missing(&a0, true);
            }
            refused();
        }
    }

    /// `agents::ensure_key` 전용 — `begin` 시점에는 새 키가 아직 없어 자리표시자였으므로,
    /// 실제로 만든 공개키를 반영한 기대 상태와 현재 디스크 상태를 대조해 서명한다.
    pub(crate) fn done_for_agent(mut self, id: &str, pubkey: &str) {
        self.cand.agents.insert(id.to_string(), pubkey.to_string());
        self.done();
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
/// `digest`: 팝업이 보여 준 현재 설정 스냅샷의 SHA-256 hex — 승인 시점의 디스크 상태와 대조해 TOCTOU 를 막는다.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct SealCheck {
    pub(crate) state: &'static str,
    pub(crate) items: Vec<SealItem>,
    pub(crate) digest: String,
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
            let shown = |v: &str| {
                if *name == "auto_approve_usdc" && v.trim() == "0" {
                    ts!("꺼짐", "off").to_string()
                } else {
                    amount(v)
                }
            };
            SealItem { label: format!("{} {what}", net_name(id)), before: shown(before), after: shown(after) }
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
        Diff::Agent(id, ch, before, after) => SealItem {
            label: match ch {
                AgentChange::Added => tf!("AI 연결 추가: {}", "AI connection added: {}", agent_name(id)),
                AgentChange::Changed => tf!("AI 키 바뀜: {}", "AI key changed: {}", agent_name(id)),
                AgentChange::Removed => tf!("AI 연결 삭제: {}", "AI connection removed: {}", agent_name(id)),
            },
            before: if before.is_empty() { String::new() } else { short_addr(before) },
            after: if after.is_empty() { String::new() } else { short_addr(after) },
        },
    }
}

/// 팝업 판정. `phrase` 가 있으면(세션) 니모닉의 계정 0, 없으면 지갑 파일의 평문 주소로 — 보이기용.
fn check(phrase: Option<&str>) -> SealCheck {
    let ok = SealCheck { state: "ok", items: Vec::new(), digest: String::new() };
    let a0 = match phrase {
        Some(p) => account0_of(p).ok(),
        None => crate::session::peek_phrase().and_then(|p| account0_of(&p).ok()).or_else(file_account0),
    };
    let Some(a0) = a0 else { return ok };
    let Ok(cur) = current() else {
        let unreadable = SealItem {
            label: ts!(
                "설정 또는 화이트리스트 파일을 읽지 못했습니다. 되돌리기를 누르거나 손상된 파일을 복구하십시오.",
                "Couldn't read a settings or whitelist file. Press Restore or fix the damaged file."
            )
            .to_string(),
            before: String::new(),
            after: String::new(),
        };
        let state = if sealed_for(&a0).is_some() { "changed" } else { "missing" };
        return SealCheck { state, items: vec![unreadable], digest: String::new() };
    };
    check_with(&a0, &cur)
}

fn check_with(a0: &str, cur: &Sealed) -> SealCheck {
    let ok = SealCheck { state: "ok", items: Vec::new(), digest: String::new() };
    let sealed = sealed_for(a0);
    let missing = sealed.is_none() && is_missing(a0);
    if !danger(cur, sealed.as_ref(), missing) {
        return ok;
    }
    let digest = seal::digest(cur);
    match sealed {
        Some(s) => SealCheck { state: "changed", items: seal::diffs(&s, cur).iter().map(item).collect(), digest },
        // 무엇이 바뀌었는지 모른다 — 지금 값을 보여 준다(그대로 받아들일지 사람이 보고 정하게).
        None => SealCheck {
            state: "missing",
            // 두 토글은 언제나 보인다(기준을 반대로 잡는다) — «화이트리스트 자율 결제 꺼짐» 이 가장 위험한 상태라 빠지면 안 된다.
            items: seal::diffs(
                &Sealed {
                    auto_trusted_only: !cur.auto_trusted_only,
                    auto_learn_trusted: !cur.auto_learn_trusted,
                    ..Default::default()
                },
                cur,
            )
                .iter()
                .map(|d| SealItem { before: String::new(), ..item(d) })
                .collect(),
            digest,
        },
    }
}

fn verify_expected_digest(cur: &Sealed, expected_digest: Option<&str>) -> Result<(), String> {
    if let Some(exp) = expected_digest {
        if exp.is_empty() || seal::digest(cur) != exp {
            return Err(ts!(
                "설정이 다시 바뀌었습니다. 바뀐 값을 다시 확인해 주십시오.",
                "Settings changed again. Please review the updated values."
            )
            .into());
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn seal_check() -> SealCheck {
    check(None)
}

/// [바뀐 값 사용] — 비밀번호로 지금 값을 다시 서명한다(지갑 파일 표시도 세운다).
/// `expected_digest` 가 있으면 팝업에 보인 스냅샷과 승인 시점의 디스크 상태가 일치할 때만 서명한다.
#[tauri::command]
pub(crate) fn seal_accept(password: String, expected_digest: Option<String>) -> Result<(), String> {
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
        let p = budu_dir().unwrap().join(crate::policy::chain_file_name(crate::chain::active_chain().chain_id, "trusted"));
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
        assert!(crate::trusted::read_trusted_for(crate::chain::active_chain().chain_id).unwrap().is_empty());

        // 잠긴 채 — 넓히는 변경도 조이는 변경도 잠금부터(서명 없이 둔 조임은 앱 밖에서 조용히 되돌릴 수 있다). 안 바뀌면 그냥.
        let e = crate::trusted::add_trusted_addr(EVIL.into(), None).unwrap_err();
        assert_eq!(e, SEAL_NEEDS_UNLOCK);
        assert!(crate::trusted::remove_trusted_addr(EVIL.into(), None).is_ok(), "없는 주소 빼기 = 바뀐 것 없음");
        let tighten = |v: &mut Sealed| v.limits.values_mut().for_each(|l| l.daily_usdc = "1".into());
        assert_eq!(Change::begin(tighten, None).err().as_deref(), Some(SEAL_NEEDS_UNLOCK));
        assert!(Change::begin(tighten, Some(PHRASE.to_string().into())).unwrap().reseal.is_some(), "비밀번호에서 푼 니모닉이면 다시 서명");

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
        assert!(!c.items.is_empty() && c.items.iter().all(|i| i.before.is_empty()), "지금 값을 보여 준다: {c:?}");
        let wl = ts!("화이트리스트 자율 결제", "Whitelist autopay");
        assert!(c.items.iter().any(|i| i.label == wl), "토글은 꺼져 있어도 보인다: {c:?}");
        assert_eq!(seal_adopt(Some(c.digest.clone())).unwrap_err(), SEAL_NEEDS_UNLOCK, "잠겨 있으면 비밀번호부터");
        assert!(seal_accept("pw123456".into(), Some("wrong-digest".into())).is_err(), "스냅샷 불일치 거부");
        seal_accept("pw123456".into(), Some(c.digest)).unwrap();
        assert!(autopay_ok(PHRASE));
        assert_eq!(check(Some(PHRASE)).state, "ok");

        // 앱 밖에서 조이기만 했으면(자율 끔) 팝업 없이 잠금 해제가 받아들인다.
        let a0 = account0_of(PHRASE).unwrap();
        set_auto("0");
        assert_eq!(check(Some(PHRASE)).state, "ok");
        assert!(on_unlock(PHRASE, true));
        assert!(sealed_for(&a0).unwrap().limits.values().all(|l| l.auto_approve_usdc == "0"));
        // 자율이 꺼져 있어도 앱 밖에서 넣은 주소는 바뀐 값 — 잠금 해제가 받아들이지 않는다.
        put_trusted_outside(&[EVIL]);
        assert_eq!(check(Some(PHRASE)).state, "changed");
        assert!(on_unlock(PHRASE, true));
        assert!(!sealed_for(&a0).unwrap().trusted.values().any(|l| l.iter().any(|x| x == EVIL)));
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
                a::RegEntry { id: "claude-code".into(), pubkey: "FIRST".into(), registered_at: 1 },
                a::RegEntry { id: "claude-code".into(), pubkey: "SECOND".into(), registered_at: 2 },
            ],
        };
        crate::store::write_json(a::registry_path(&budu_dir().unwrap()), &reg).unwrap();
        assert_eq!(current().unwrap().agents.get("claude-code").map(String::as_str), reg.key_of("claude-code"));
    }

    /// 자율 결제 한 건 안에서만 한도를 서명 값과 엄격한 쪽으로 — 밖(사람 승인)은 파일 그대로.
    #[tokio::test]
    async fn autopay_caps_only_inside_autopay() {
        let _d = crate::store::test_dir::use_temp("seal-caps");
        assert_eq!(autopay_caps("50", "500"), ("50".to_string(), "500".to_string()));
        let id = crate::chain::active_chain().chain_id.to_string();
        let s = Sealed { limits: [(id, lim("5", "20", "1"))].into(), ..Default::default() };
        let got = with_autopay_seal(s, async { autopay_caps("50", "0") }).await;
        assert_eq!(got, ("5".to_string(), "20".to_string()));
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
