// 설정 보호 — 규칙만(입출력 없음). 쓰기·잠금 해제·자율 결제 문은 `seal_store`.
//
// 비밀번호 없이 돈이 나가는 문을 넓히는 설정(체인별 한도 · 자율 결제 · 화이트리스트 · AI 키 등록부)을 지갑 키(계정 0)로
// 서명해 `~/.budu/seal.json` 에 둔다. 파일 값은 언제나 그대로 쓴다 — 보호가 막는 것은 **자율 결제 하나**다:
// 파일이 서명된 값보다 어딘가 느슨하면(한도·자율 금액을 올림, 화이트리스트 끔, 주소·AI 키를 넣음) 사람이 확인할 때까지
// 자율 결제는 승인 창으로 간다. 조인 것(한도 낮춤·주소 빼기·키 회수)은 막을 까닭이 없다.
//
// 서명은 솔라나 오프체인 메시지(`agent_shared::offchain_message`)라 트랜잭션으로 오인될 수 없고, 본문 `kind` 가 위임장과 다르다.
// 계정 0 의 주소는 **니모닉에서 파생한 것**으로 대조한다(wallet.enc 의 평문 `address` 는 아무나 바꿀 수 있다) — `seal_store`.

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::agent_shared::{self as a, SignedNote};

pub(crate) const SEAL_KIND: &str = "budu.settings-seal";
const SEAL_FILE: &str = "seal.json";
const SEAL_MAX_BYTES: u64 = 256 * 1024;
const USDC_DEC: u8 = 6;

/// 네트워크 하나의 한도 묶음(십진 문자열 — settings.json 과 같은 모양). 0 = 한도 없음 / 자율 꺼짐.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct SealLimits {
    pub(crate) single_usdc: String,
    pub(crate) daily_usdc: String,
    pub(crate) auto_approve_usdc: String,
}

/// 보호하는 값 전부. 키는 chain_id 문자열("101"·"103"), `agents` 는 이름 → 공개키.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct Sealed {
    pub(crate) limits: BTreeMap<String, SealLimits>,
    pub(crate) auto_trusted_only: bool,
    pub(crate) auto_learn_trusted: bool,
    pub(crate) trusted: BTreeMap<String, Vec<String>>,
    pub(crate) agents: BTreeMap<String, String>,
}

/// 서명하는 본문. 칸 순서가 곧 JSON 순서다.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct SealBody {
    pub(crate) v: u32,
    pub(crate) kind: String,
    /// 계정 0 의 주소 = 서명자.
    pub(crate) signer: String,
    pub(crate) issued_at: u64,
    #[serde(flatten)]
    pub(crate) sealed: Sealed,
}

pub(crate) fn seal_path(dir: &Path) -> PathBuf {
    dir.join(SEAL_FILE)
}

/// 본문 → 서명할 글자. 서명은 `agent_shared::offchain_message(이 글자)` 에 한다.
pub(crate) fn body_text(signer: &str, issued_at: u64, sealed: &Sealed) -> String {
    let body = SealBody { v: 1, kind: SEAL_KIND.into(), signer: signer.into(), issued_at, sealed: sealed.clone() };
    serde_json::to_string(&body).unwrap_or_default()
}

/// 서명이 맞고, 서명자 = 계정 0 이고, 본문이 설정 보호일 때만 그 값. 그 밖(없음·깨짐·다른 키)은 None.
pub(crate) fn verify(note: &SignedNote, account0: &str) -> Option<SealBody> {
    let account0 = account0.trim();
    if account0.is_empty() || note.signer.trim() != account0 || !a::verify_note(note) {
        return None;
    }
    let body: SealBody = serde_json::from_str(&note.message).ok()?;
    (body.v == 1 && body.kind == SEAL_KIND && body.signer.trim() == account0).then_some(body)
}

/// `~/.budu/seal.json` 을 읽어 검증한다.
pub(crate) fn read(dir: &Path, account0: &str) -> Option<SealBody> {
    let text = crate::store::read_to_string_limited(&seal_path(dir), SEAL_MAX_BYTES).ok()?;
    let note: SignedNote = serde_json::from_str(&text).ok()?;
    verify(&note, account0)
}

/// 팝업에 보여 준 스냅샷과 승인 시점의 디스크 상태를 대조하기 위한 고정 다이제스트(SHA-256 hex).
pub(crate) fn digest(s: &Sealed) -> String {
    let bytes = serde_json::to_vec(s).unwrap_or_default();
    let hash = Sha256::digest(&bytes);
    let mut out = String::with_capacity(hash.len() * 2);
    for b in hash {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

// ── 더 엄격한 쪽 ─────────────────────────────────────────────────────────────────────────────

/// 한도 한 칸 — 0 = 한도 없음. 둘 중 작은 쪽(0 은 무한대로 본다).
/// 어느 쪽이든 파싱에 실패하면 빈 문자열(파싱 불가)로 닫아 결제·변조 검사 모두 닫힌 쪽으로 판정한다.
pub(crate) fn cap_stricter(file: &str, sealed: &str) -> String {
    let (Ok(f), Ok(s)) = (
        crate::policy::parse_amount(file, USDC_DEC),
        crate::policy::parse_amount(sealed, USDC_DEC),
    ) else {
        return String::new();
    };
    match (f, s) {
        (0, 0) => file.to_string(),
        (0, _) => sealed.to_string(),
        (_, 0) => file.to_string(),
        (f, s) if s < f => sealed.to_string(),
        _ => file.to_string(),
    }
}

/// 자율 결제 금액 — 0 = 꺼짐이 가장 엄격하다. 파일 칸을 못 읽으면 꺼짐.
pub(crate) fn auto_stricter(file: &str, sealed: &str) -> String {
    match (crate::policy::parse_amount(file, USDC_DEC), crate::policy::parse_amount(sealed, USDC_DEC)) {
        (Ok(f), Ok(s)) if s < f => sealed.to_string(),
        (Ok(_), Ok(_)) => file.to_string(),
        _ => "0".into(),
    }
}

/// 파일 값과 서명된 값 중 칸마다 더 엄격한 쪽.
pub(crate) fn stricter(file: &Sealed, sealed: &Sealed) -> Sealed {
    let limits = file
        .limits
        .iter()
        .map(|(id, f)| {
            let l = match sealed.limits.get(id) {
                Some(s) => SealLimits {
                    single_usdc: cap_stricter(&f.single_usdc, &s.single_usdc),
                    daily_usdc: cap_stricter(&f.daily_usdc, &s.daily_usdc),
                    auto_approve_usdc: auto_stricter(&f.auto_approve_usdc, &s.auto_approve_usdc),
                },
                // 서명에 없는 네트워크 — 한도는 그대로, 자율은 끈다(0.00 같은 동등 표기는 유지).
                None => SealLimits {
                    auto_approve_usdc: auto_stricter(&f.auto_approve_usdc, "0"),
                    ..f.clone()
                },
            };
            (id.clone(), l)
        })
        .collect();
    let trusted = file
        .trusted
        .iter()
        .map(|(id, list)| {
            let ok = sealed.trusted.get(id).cloned().unwrap_or_default();
            (id.clone(), list.iter().filter(|x| ok.contains(x)).cloned().collect())
        })
        .collect();
    let agents = file
        .agents
        .iter()
        .filter(|(id, pk)| sealed.agents.get(*id) == Some(*pk))
        .map(|(id, pk)| (id.clone(), pk.clone()))
        .collect();
    Sealed {
        limits,
        auto_trusted_only: file.auto_trusted_only || sealed.auto_trusted_only,
        auto_learn_trusted: file.auto_learn_trusted && sealed.auto_learn_trusted,
        trusted,
        agents,
    }
}

/// `file` 이 서명된 값보다 어딘가 느슨한가(또는 파싱 불가 한도가 섞였는가) — 그러면 자율 결제를 멈춘다.
pub(crate) fn loosens(file: &Sealed, sealed: &Sealed) -> bool {
    let invalid = |m: &BTreeMap<String, SealLimits>| {
        m.values().any(|l| {
            crate::policy::parse_amount(&l.single_usdc, USDC_DEC).is_err()
                || crate::policy::parse_amount(&l.daily_usdc, USDC_DEC).is_err()
                || crate::policy::parse_amount(&l.auto_approve_usdc, USDC_DEC).is_err()
        })
    };
    if invalid(&file.limits) || invalid(&sealed.limits) {
        return true;
    }
    stricter(file, sealed) != *file
}

/// 서명된 값과 파일 값이 다른 칸 하나 — 팝업이 보여 준다. 사람이 읽는 이름은 `seal_store` 가 붙인다.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Diff {
    /// 한도 칸 — 네트워크 id · 칸 이름(single_usdc·daily_usdc·auto_approve_usdc) · 전 · 후.
    Limit(String, &'static str, String, String),
    /// 켜고 끄는 칸 — 칸 이름(auto_trusted_only·auto_learn_trusted) · 전 · 후.
    Toggle(&'static str, bool, bool),
    /// 화이트리스트 주소 — 네트워크 id · 주소 · 추가(true)/삭제(false).
    Trusted(String, String, bool),
    /// AI 키 — 이름 · 추가/바뀜/삭제 · 전 공개키 · 후 공개키.
    Agent(String, AgentChange, String, String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AgentChange {
    Added,
    Changed,
    Removed,
}

/// 서명된 값 → 파일 값으로 무엇이 바뀌었나.
pub(crate) fn diffs(sealed: &Sealed, file: &Sealed) -> Vec<Diff> {
    let mut out = Vec::new();
    let empty = SealLimits::default();
    let ids: std::collections::BTreeSet<&String> = sealed.limits.keys().chain(file.limits.keys()).collect();
    for id in ids {
        let s = sealed.limits.get(id).unwrap_or(&empty);
        let f = file.limits.get(id).unwrap_or(&empty);
        for (name, sv, fv) in [
            ("single_usdc", &s.single_usdc, &f.single_usdc),
            ("daily_usdc", &s.daily_usdc, &f.daily_usdc),
            ("auto_approve_usdc", &s.auto_approve_usdc, &f.auto_approve_usdc),
        ] {
            if sv.trim() != fv.trim() {
                out.push(Diff::Limit(id.clone(), name, sv.clone(), fv.clone()));
            }
        }
    }
    if sealed.auto_trusted_only != file.auto_trusted_only {
        out.push(Diff::Toggle("auto_trusted_only", sealed.auto_trusted_only, file.auto_trusted_only));
    }
    if sealed.auto_learn_trusted != file.auto_learn_trusted {
        out.push(Diff::Toggle("auto_learn_trusted", sealed.auto_learn_trusted, file.auto_learn_trusted));
    }
    let none = Vec::new();
    let ids: std::collections::BTreeSet<&String> = sealed.trusted.keys().chain(file.trusted.keys()).collect();
    for id in ids {
        let s = sealed.trusted.get(id).unwrap_or(&none);
        let f = file.trusted.get(id).unwrap_or(&none);
        for x in f.iter().filter(|x| !s.contains(x)) {
            out.push(Diff::Trusted(id.clone(), x.clone(), true));
        }
        for x in s.iter().filter(|x| !f.contains(x)) {
            out.push(Diff::Trusted(id.clone(), x.clone(), false));
        }
    }
    let names: std::collections::BTreeSet<&String> = sealed.agents.keys().chain(file.agents.keys()).collect();
    for n in names {
        match (sealed.agents.get(n), file.agents.get(n)) {
            (None, Some(b)) => out.push(Diff::Agent(n.clone(), AgentChange::Added, String::new(), b.clone())),
            (Some(a), None) => out.push(Diff::Agent(n.clone(), AgentChange::Removed, a.clone(), String::new())),
            (Some(a), Some(b)) if a != b => out.push(Diff::Agent(n.clone(), AgentChange::Changed, a.clone(), b.clone())),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lim(s: &str, d: &str, a: &str) -> SealLimits {
        SealLimits { single_usdc: s.into(), daily_usdc: d.into(), auto_approve_usdc: a.into() }
    }

    fn base() -> Sealed {
        Sealed {
            limits: [("101".to_string(), lim("5", "20", "1"))].into(),
            auto_trusted_only: true,
            auto_learn_trusted: false,
            trusted: [("101".to_string(), vec!["A".to_string(), "B".to_string()])].into(),
            agents: [("claude-code".to_string(), "K1".to_string())].into(),
        }
    }

    /// 조인 것만 바뀌었으면 느슨하지 않다. 푼 것이 하나라도 있으면 느슨하다. 0 은 한도 «없음» 이라 가장 느슨하고,
    /// 자율 0 은 가장 엄격하다.
    #[test]
    fn loosening_is_per_field() {
        let sealed = base();
        assert!(!loosens(&base(), &sealed));

        let mut tight = base();
        tight.limits.insert("101".into(), lim("1", "10", "0"));
        tight.trusted.insert("101".into(), vec!["B".into()]);
        tight.agents.clear();
        assert!(!loosens(&tight, &sealed), "조인 것만");

        for f in [
            |s: &mut Sealed| { s.limits.insert("101".into(), lim("6", "20", "1")); },
            |s: &mut Sealed| { s.limits.insert("101".into(), lim("5", "0", "1")); }, // 0 = 한도 없음
            |s: &mut Sealed| { s.limits.insert("101".into(), lim("5", "20", "2")); },
            |s: &mut Sealed| s.auto_trusted_only = false,
            |s: &mut Sealed| s.auto_learn_trusted = true,
            |s: &mut Sealed| s.trusted.get_mut("101").unwrap().push("EVIL".into()),
            |s: &mut Sealed| { s.agents.insert("claude-code".into(), "FORGED".into()); },
            |s: &mut Sealed| { s.agents.insert("codex".into(), "K2".into()); },
            |s: &mut Sealed| { s.limits.insert("999".into(), lim("1", "1", "1")); }, // 서명에 없는 네트워크의 자율
        ] {
            let mut file = base();
            f(&mut file);
            assert!(loosens(&file, &sealed), "{file:?}");
        }
        // 서명에 없는 네트워크라도 자율이 꺼져 있으면 느슨하지 않다.
        let mut file = base();
        file.limits.insert("999".into(), lim("1", "1", "0"));
        assert!(!loosens(&file, &sealed));
        // 파일 칸을 못 읽으면 한도·자율 모두 닫힌 쪽(느슨함으로 판정)이어야 한다.
        let mut file = base();
        file.limits.insert("101".into(), lim("5", "20", "x"));
        assert!(loosens(&file, &sealed));
        let mut file = base();
        file.limits.insert("101".into(), lim("x", "20", "1"));
        assert!(loosens(&file, &sealed));
        assert_eq!(cap_stricter("x", "20"), "");
        // 0 과 0.00 은 같은 무제한 값이라 거짓 변조 경고를 내지 않는다.
        let mut z_sealed = base();
        z_sealed.limits.insert("101".into(), lim("0", "20", "1"));
        let mut z_file = base();
        z_file.limits.insert("101".into(), lim("0.00", "20", "1"));
        assert!(!loosens(&z_file, &z_sealed));
    }

    #[test]
    fn diffs_name_each_change() {
        let mut file = base();
        file.limits.insert("101".into(), lim("5", "500", "1"));
        file.auto_trusted_only = false;
        file.trusted.insert("101".into(), vec!["B".into(), "EVIL".into()]);
        file.agents.insert("claude-code".into(), "FORGED".into());
        file.agents.insert("codex".into(), "K2".into());
        let d = diffs(&base(), &file);
        assert!(d.contains(&Diff::Limit("101".into(), "daily_usdc", "20".into(), "500".into())));
        assert!(d.contains(&Diff::Toggle("auto_trusted_only", true, false)));
        assert!(d.contains(&Diff::Trusted("101".into(), "EVIL".into(), true)));
        assert!(d.contains(&Diff::Trusted("101".into(), "A".into(), false)));
        assert!(d.contains(&Diff::Agent("claude-code".into(), AgentChange::Changed, "K1".into(), "FORGED".into())));
        assert!(d.contains(&Diff::Agent("codex".into(), AgentChange::Added, String::new(), "K2".into())));
        assert_eq!(d.len(), 6);
        assert!(diffs(&base(), &base()).is_empty());
    }

    /// 서명자 = 계정 0, 본문 = 설정 보호, 글자 한 자라도 바뀌면 None.
    #[test]
    fn verify_checks_signer_kind_and_bytes() {
        let sk = ed25519_dalek::SigningKey::from_bytes(&[7u8; 32]);
        let addr = bs58::encode(sk.verifying_key().to_bytes()).into_string();
        let sign = |msg: &str| {
            use ed25519_dalek::Signer as _;
            SignedNote {
                message: msg.into(),
                signer: addr.clone(),
                sig: bs58::encode(sk.sign(&a::offchain_message(msg.as_bytes()).unwrap()).to_bytes()).into_string(),
            }
        };
        let note = sign(&body_text(&addr, 9, &base()));
        assert_eq!(verify(&note, &addr).unwrap().sealed, base());
        assert!(verify(&note, "OTHER").is_none());
        let mut forged = note.clone();
        forged.message = forged.message.replace("\"20\"", "\"999\"");
        assert!(verify(&forged, &addr).is_none());
        // 같은 키로 서명했어도 설정 보호가 아닌 문서(위임장 등)는 안 된다.
        let other = sign(&body_text(&addr, 9, &base()).replace(SEAL_KIND, "budu.mandate"));
        assert!(verify(&other, &addr).is_none());
    }
}
