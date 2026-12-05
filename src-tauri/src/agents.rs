// 에이전트 등록부 · 위임장 — GUI 쪽(형식·검증은 `budu-shared/agent_shared.rs`).
//
// 불변식:
//   - 🔴 **위임장은 울타리다.** 위임장이 있는 에이전트의 결제가 그 밖(판매자·예산·하루 한도·만료)이면 승인 창 없이 거절하고
//     사람에게 알림으로 알린다. 안이면 지금 규칙(승인 창 · 프로젝트 예산 · 자율 결제)을 **그대로** 따른다 —
//     위임장이 비밀번호 없이 돈이 나가는 길을 새로 열지 않는다.
//   - 위임장은 사람이 비밀번호로만 쓴다(지갑 키 서명). 덧붙이기만 하는 파일 `mandates[-체인].jsonl`, 마지막 판이 지금 것.
//   - 위임장은 **에이전트 키**에 묶인다. 키를 회수(지움)하거나 다시 만들면 옛 위임장은 아무 요청에도 안 맞는다.
//   - 키 없는 요청(옛 사이드카·다시 등록 안 한 AI)은 막지 않되 늘 사람에게 묻는다 — 자율 결제를 안 타고,
//     키 없이 연 프로젝트 예산만 덮는다. 다음 버전에서 거절로 바꾼다.
//   - 서명이 틀린 요청(키는 있는데 서명이 안 맞음)은 누가 요청을 고친 것이다 — 창 없이 거절.

use crate::agent_shared::{self as a, MandateBody, SignedNote};
use crate::i18n::{tf, ts};
use crate::ipc::PaymentRequest;
use crate::store::{budu_dir, now_secs, write_json};
use serde::Serialize;
use std::io::Write as _;
use std::path::PathBuf;
use zeroize::Zeroizing;

/// 등록부를 고치는 건 한 번에 하나(등록 버튼 두 개가 겹쳐도 한쪽 키가 사라지지 않게).
static REG: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// 위임장 쓰기 한 번에 하나 — 사슬의 앞 판 읽기부터 덧붙이기(끊긴 조각 잘라 내기 포함)까지. 겹치면 한쪽이 잘라 낸 자리를
/// 다른 쪽이 또 잘라 막 쓴 줄을 지우거나, 두 판이 같은 `prev` 를 물어 한쪽이 조용히 버려진다.
static MANDATE_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn reg_lock() -> std::sync::MutexGuard<'static, ()> {
    REG.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn registry() -> a::Registry {
    budu_dir().map(|d| a::read_registry(&d)).unwrap_or_default()
}

/// 이 AI의 에이전트 키를 준비한다 — 키 파일과 등록부가 맞으면 그대로, 아니면 새로 만든다. 돌려주는 값 = 공개키.
/// 등록(«연결»·«다시 등록»)이 부른다. 이미 있으면 바꾸지 않는다 — 다시 등록할 때마다 키가 바뀌면 위임장이 풀린다.
pub(crate) fn ensure_key(id: &str) -> Result<String, String> {
    if !a::agent_id_ok(id) {
        return Err(tf!("모르는 AI 이름입니다: {id}", "Unknown AI name: {id}"));
    }
    let dir = budu_dir()?;
    let path = a::key_path(&dir, id).expect("id 확인함");
    // 등록부가 바뀌는 경우(새 키·등록부 바로잡기)는 설정 보호를 거친다 — 잠긴 채면 잠금을 풀고 다시.
    // 판정에 쓰는 키는 키 파일의 것, 없으면 «새 키»(서명된 어떤 키와도 다르다).
    let existing = read_pubkey(&path, id);
    let change = if existing.is_some() && registry().key_of(id) == existing.as_deref() {
        None
    } else {
        let probe = existing.clone().unwrap_or_else(|| "(new)".into());
        Some(crate::seal_store::Change::begin(
            |v| {
                v.agents.insert(id.to_string(), probe);
            },
            None,
        )?)
    };
    let _g = reg_lock();
    let mut reg = read_registry_strict(&dir)?;
    // 키 파일이 멀쩡하면 그 키를 쓴다 — 등록부만 어긋났으면(쓰다 실패 등) 등록부를 바로잡는다. 새 키를 만들면 위임장이 풀린다.
    if let Some(pk) = read_pubkey(&path, id) {
        if reg.key_of(id) != Some(pk.as_str()) {
            reg.agents.retain(|e| e.id != id);
            reg.agents.push(a::RegEntry { id: id.into(), pubkey: pk.clone(), registered_at: now_secs() });
            write_json(a::registry_path(&dir), &reg)?;
            drop(_g);
            if let Some(c) = change {
                c.done();
            }
        }
        return Ok(pk);
    }
    let mut seed = Zeroizing::new([0u8; 32]);
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, seed.as_mut());
    let sk = ed25519_dalek::SigningKey::from_bytes(&seed);
    let pubkey = bs58::encode(sk.verifying_key().to_bytes()).into_string();
    let secret = Zeroizing::new(bs58::encode(seed.as_ref()).into_string());
    write_json(path, &a::KeyFile { id: id.into(), secret: secret.to_string() })?;
    reg.agents.retain(|e| e.id != id);
    reg.agents.push(a::RegEntry { id: id.into(), pubkey: pubkey.clone(), registered_at: now_secs() });
    write_json(a::registry_path(&dir), &reg)?;
    drop(_g);
    if let Some(c) = change {
        c.done();
    }
    Ok(pubkey)
}

/// [되돌리기] — 등록부를 서명된 이름 → 키로 되돌린다(`seal_store::seal_revert`). 같은 키의 항목은 등록 시각을 지킨다.
/// 키 파일은 건드리지 않는다 — 키 파일과 등록부가 어긋난 AI 는 그 키로 서명한 요청이 «등록 안 된 키» 가 되어 사람에게 간다.
pub(crate) fn restore_registry(sealed: &std::collections::BTreeMap<String, String>) -> Result<(), String> {
    let _g = reg_lock();
    let dir = budu_dir()?;
    let cur = read_registry_strict(&dir).unwrap_or_default();
    let mut agents: Vec<a::RegEntry> = Vec::new();
    for (id, pk) in sealed {
        let at = cur
            .agents
            .iter()
            .find(|e| &e.id == id && &e.pubkey == pk)
            .map_or_else(now_secs, |e| e.registered_at);
        agents.push(a::RegEntry { id: id.clone(), pubkey: pk.clone(), registered_at: at });
    }
    let next = a::Registry { agents };
    if next == cur {
        return Ok(());
    }
    write_json(a::registry_path(&dir), &next)
}

/// 등록부 — 없으면 빈 것, **있는데 못 읽으면 오류**. 깨진 등록부를 빈 것으로 읽고 한 AI만 적어 쓰면 다른 AI의 등록이 지워진다.
fn read_registry_strict(dir: &std::path::Path) -> Result<a::Registry, String> {
    match std::fs::read_to_string(a::registry_path(dir)) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| {
            tf!("에이전트 등록부(agents.json)가 깨져 있습니다 — 고치거나 지운 뒤 다시 등록하십시오: {e}", "The agent registry (agents.json) is damaged — fix or delete it, then register again: {e}")
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(a::Registry::default()),
        Err(e) => Err(tf!("에이전트 등록부를 읽지 못했습니다: {e}", "Couldn't read the agent registry: {e}")),
    }
}

fn read_pubkey(path: &PathBuf, id: &str) -> Option<String> {
    let text = Zeroizing::new(std::fs::read_to_string(path).ok()?);
    let kf: a::KeyFile = serde_json::from_str(&text).ok()?;
    let seed = Zeroizing::new(bs58::decode(kf.secret.trim()).into_vec().ok()?);
    let seed: [u8; 32] = seed.as_slice().try_into().ok()?;
    (kf.id == id).then(|| {
        bs58::encode(ed25519_dalek::SigningKey::from_bytes(&seed).verifying_key().to_bytes()).into_string()
    })
}

/// 손으로 등록하는 경우(CLI 를 못 찾음) — 명령을 복사할 때 키를 먼저 만들어 둔다. 공개키 끝 4자를 돌려준다.
#[tauri::command]
pub(crate) fn prepare_agent_key(id: String) -> Result<String, String> {
    ensure_key(&id).map(|pk| a::key_tail(&pk))
}

/// «키 회수» — 키 파일과 등록을 지운다. 떠 있는 사이드카도 다음 요청부터 키 없는 연결이 되고, 이 키의 위임장은 풀린다.
/// 설정 보호가 서 있고 잠겨 있으면 비밀번호부터(회수도 서명에 남아야 앱 밖에서 되살린 등록을 가려낸다). 다시 쓰려면 AI 연결 화면에서 «다시 등록».
#[tauri::command]
pub(crate) fn revoke_agent_key(id: String) -> Result<(), String> {
    if !a::agent_id_ok(&id) {
        return Err(tf!("모르는 AI 이름입니다: {id}", "Unknown AI name: {id}"));
    }
    let change = crate::seal_store::Change::begin(
        |v| {
            v.agents.remove(&id);
        },
        None,
    )?;
    let _g = reg_lock();
    let dir = budu_dir()?;
    let mut reg = read_registry_strict(&dir)?;
    reg.agents.retain(|e| e.id != id);
    write_json(a::registry_path(&dir), &reg)?;
    drop(_g);
    change.done();
    if let Some(p) = a::key_path(&dir, &id) {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(tf!("키 파일을 지우지 못했습니다: {e}", "Couldn't delete the key file: {e}")),
        }
    }
    Ok(())
}

// ── 요청 판정 ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Verdict {
    /// 서명 없음 — 옛 사이드카, 다시 등록 안 한 AI.
    Keyless,
    /// 서명이 맞고 그 키가 등록부의 그 이름 키다.
    Registered { id: String, pubkey: String },
    /// 서명은 맞지만 등록부에 없는 키(회수했거나 남이 만든 키).
    Unregistered { id: String, pubkey: String },
    /// 서명이 안 맞는다 — 누가 요청을 고쳤다.
    BadSig,
}

pub(crate) fn verdict(req: &PaymentRequest) -> Verdict {
    verdict_with(req, &registry())
}

pub(crate) fn verdict_with(req: &PaymentRequest, reg: &a::Registry) -> Verdict {
    let Some(sig) = &req.agent else { return Verdict::Keyless };
    // 키로 서명한 요청은 계정을 늘 각인한다(1.1 사이드카 `payment.rs`). 계정 없는 서명 요청은 만든 것이라 틀린 서명으로 친다 —
    // 그대로 두면 `who` 가 빈 계정으로 위임장을 찾다 «위임장 없음» 이 되어, 계정 0 의 AI 예산을 건너뛰고 자율 결제·프로젝트 예산을 탔다.
    if req.from.trim().is_empty() || !a::verify_request(&req.agent_fields(), sig) {
        return Verdict::BadSig;
    }
    if a::agent_id_ok(&sig.id) && reg.key_of(&sig.id) == Some(sig.pubkey.as_str()) {
        Verdict::Registered { id: sig.id.clone(), pubkey: sig.pubkey.clone() }
    } else {
        Verdict::Unregistered { id: sig.id.clone(), pubkey: sig.pubkey.clone() }
    }
}

fn bad_sig_message() -> String {
    ts!(
        "결제 요청의 에이전트 서명이 맞지 않습니다 — 누가 요청을 고쳤을 수 있어 처리하지 않았습니다. 아무것도 결제하지 않았습니다.",
        "The payment request's agent signature doesn't match — it may have been altered, so it wasn't processed. Nothing was paid."
    )
    .into()
}

/// 프로젝트 예산을 고르는 열쇠 — 등록된 키면 Some(공개키), 키 없는 요청이면 None, 그 밖(등록 안 된 키·틀린 서명)은 Err.
/// 예산은 연 키와 같은 키의 요청만 덮는다(`job.rs`).
pub(crate) fn grant_key(req: &PaymentRequest) -> Result<Option<String>, ()> {
    match verdict(req) {
        Verdict::Keyless => Ok(None),
        Verdict::Registered { pubkey, .. } => Ok(Some(pubkey)),
        _ => Err(()),
    }
}

/// 결제 한 건의 «누가» — 서명 경로 끝까지 들고 간다.
#[derive(Clone, Default)]
pub(crate) struct Who {
    /// 등록된 에이전트 이름. 빈 값 = 키 없는 연결·등록 안 된 키.
    pub(crate) agent: String,
    /// 그 에이전트의 지금 위임장(서명·사슬 확인됨).
    pub(crate) mandate: Option<Current>,
}

impl Who {
    pub(crate) fn mandate_id(&self) -> &str {
        self.mandate.as_ref().map(|c| c.body.id.as_str()).unwrap_or("")
    }
    pub(crate) fn note(&self) -> Option<SignedNote> {
        self.mandate.as_ref().map(|c| c.note.clone())
    }
    /// 위임장이 있으면 이 결제가 그 안인가. 없으면 Ok.
    pub(crate) fn check(&self, to: &str, amount_units: u64) -> Result<(), String> {
        self.check_reason(to, amount_units).map_err(|d| d.message())
    }
    /// 위임장 검사 — 사람·AI 용 문구와 `history.json` 저장용 구조화 코드를 함께 돌려준다.
    pub(crate) fn check_reason(&self, to: &str, amount_units: u64) -> Result<(), MandateDeny> {
        self.mandate.as_ref().map_or(Ok(()), |c| check_reason(c, to, amount_units))
    }
}

/// 위임장 밖 사유 — 현지화 문구(`message`)와 언어 중립 저장 코드(`code`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MandateDeny {
    Stale,
    Expired,
    Seller,
    Budget(String),
    Daily(String),
    UsageUnreadable,
    ArchiveDamaged(String),
}

impl MandateDeny {
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Stale => ts!(
                "AI 예산이 이 AI의 예전 키에 묶여 있습니다(다시 등록한 뒤 AI 예산을 다시 서명하지 않았습니다)",
                "the mandate is bound to this AI's previous key (it was re-registered without re-signing the mandate)"
            )
            .into(),
            Self::Expired => ts!("AI 예산 기간이 끝났습니다", "the mandate has expired").into(),
            Self::Seller => ts!("AI 예산이 허용하지 않은 판매자입니다", "this seller isn't allowed by the mandate").into(),
            Self::Budget(left) => tf!(
                "AI 예산을 넘습니다(남은 {} USDC)",
                "it's over the mandate budget ({} USDC left)",
                left
            ),
            Self::Daily(left) => tf!(
                "AI 예산의 오늘 한도를 넘습니다(남은 {} USDC)",
                "it's over the mandate's daily limit ({} USDC left today)",
                left
            ),
            Self::UsageUnreadable => ts!(
                "내역을 못 읽어 AI 예산 사용액을 셀 수 없습니다(AI 예산을 끝내고 새로 주면 다시 셉니다)",
                "the history couldn't be read, so the mandate's spending can't be counted (end it and give a new one to start over)"
            )
            .into(),
            Self::ArchiveDamaged(path) => tf!(
                "보관 파일({path})에 깨진 줄이 있습니다 — 그 줄을 고치거나 지우면 AI 예산 사용액을 다시 셉니다",
                "the history archive ({path}) has a damaged line — fix or delete that line to count the mandate's spending again"
            ),
        }
    }

    pub(crate) fn code(&self) -> String {
        match self {
            Self::Stale => "reason:mandate.stale".into(),
            Self::Expired => "reason:mandate.expired".into(),
            Self::Seller => "reason:mandate.seller".into(),
            Self::Budget(left) => format!("reason:mandate.budget|{left}"),
            Self::Daily(left) => format!("reason:mandate.daily|{left}"),
            Self::UsageUnreadable => "reason:mandate.usage_unreadable".into(),
            Self::ArchiveDamaged(path) => format!("reason:mandate.archive_damaged|{path}"),
        }
    }
}

/// 지금 위임장 한 줄기 — 처음 판(또는 끝낸 판 다음 판)부터 지금 판까지. 고친 판은 줄기를 잇고, 끝낸 판은 끊는다.
#[derive(Clone)]
pub(crate) struct Current {
    pub(crate) note: SignedNote,
    pub(crate) body: MandateBody,
    /// 이 줄기의 판 id 전부 — 사용액은 줄기 전체로 센다(판매자 하나 더하려고 고쳐도 쓴 돈이 0 으로 돌아가지 않게).
    pub(crate) ids: Vec<String>,
    /// 줄기 첫 판의 서명 시각 — 사용액은 이 뒤의 기록에서 센다.
    pub(crate) since: u64,
    /// 지금 등록된 키가 아닌 키에 묶인 판 — 다시 등록한 뒤 위임장을 다시 서명하지 않았다. 막는다(닫힌 쪽):
    /// 그냥 «위임장 없음» 으로 치면 «키 회수 → 다시 등록» 이 비밀번호 없이 위임장을 푸는 길이 된다.
    pub(crate) stale: bool,
}

/// 요청의 «누가». 서명이 틀리면 Err(이유).
pub(crate) fn who(req: &PaymentRequest) -> Result<Who, String> {
    match verdict(req) {
        Verdict::BadSig => Err(bad_sig_message()),
        Verdict::Registered { id, pubkey } => {
            let chain = if req.chain_id != 0 { req.chain_id } else { crate::chain::active_chain().chain_id };
            let mandate = current_mandate(&id, &pubkey, chain, req.from.trim()).map_err(|e| outside_message(&e))?;
            Ok(Who { agent: id, mandate })
        }
        _ => Ok(Who::default()),
    }
}

// ── 위임장 ────────────────────────────────────────────────────────────────────────────────

fn mandates_path(chain_id: u64) -> Result<PathBuf, String> {
    let name = crate::policy::chain_file_name(chain_id, "mandates");
    Ok(budu_dir()?.join(format!("{}l", name))) // mandates.jsonl · mandates-101.jsonl
}

/// 위임장 파일의 줄들. 없으면 빈 목록, **있는데 못 읽거나 깨진 줄이 있으면 오류**(닫힌 쪽 — 못 읽은 위임장을 «없음» 으로
/// 치면 울타리가 사라진다). 단 줄바꿈으로 안 끝난 마지막 조각은 덧붙이다 끊긴 것이라 봐준다(`append_note` 가 줄을 새로 연다).
fn read_notes(chain_id: u64) -> Result<Vec<SignedNote>, String> {
    let p = mandates_path(chain_id)?;
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(tf!("AI 예산 파일을 읽지 못했습니다: {e}", "Couldn't read the mandate file: {e}")),
    };
    parse_notes(&text).map_err(|()| damaged_message(chain_id))
}

fn damaged_message(chain_id: u64) -> String {
    let path = mandates_path(chain_id).map(|p| p.display().to_string()).unwrap_or_default();
    tf!(
        "AI 예산 파일에 깨진 줄이 있어 이 AI의 결제를 막고 있습니다. 파일({path})에서 깨진 줄을 고치거나, 파일을 지우면 모든 AI 예산이 없어집니다(그 뒤 다시 주기)",
        "The mandate file has a damaged line, so this AI's payments are blocked. Fix the damaged line in {path}, or delete the file to drop every AI's mandate (then give them again)"
    )
}

fn parse_notes(text: &str) -> Result<Vec<SignedNote>, ()> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    // 줄바꿈 없는 마지막 조각 — 온전한 JSON 이면 살리고(막 쓴 «끝내기» 를 버리면 느슨한 옛 판이 지금 판이 된다), 아니면 끊긴 것이라 버린다.
    let tail = lines.pop().unwrap_or_default();
    let mut out = lines
        .into_iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).map_err(|_| ()))
        .collect::<Result<Vec<SignedNote>, ()>>()?;
    if let Ok(n) = serde_json::from_str(tail) {
        out.push(n);
    }
    Ok(out)
}

/// 이 에이전트·체인·계정의 사슬 — 서명이 맞고 `prev` 가 바로 앞 판이며 시각이 줄지 않는 줄만 잇는다(옛 줄을 끝에 다시
/// 덧붙여 느슨한 판으로 되돌리는 재사용을 막는다). 돌려주는 값 = (마지막 판, 지금 줄기의 id 들, 줄기 첫 판 시각).
fn chain_of(notes: Vec<SignedNote>, agent: &str, chain_id: u64, from: &str) -> (Option<(SignedNote, MandateBody)>, Vec<String>, u64) {
    let mut last: Option<(SignedNote, MandateBody)> = None;
    let mut ids: Vec<String> = Vec::new();
    let mut since = 0;
    for n in notes {
        let Some(m) = a::parse_mandate(&n) else { continue };
        if m.agent != agent || m.chain_id != chain_id || m.from != from {
            continue;
        }
        let linked = match &last {
            None => m.prev.is_empty(),
            Some((_, p)) => m.prev == p.id && m.issued_at >= p.issued_at,
        };
        if !linked {
            continue;
        }
        if m.revoked || last.as_ref().is_some_and(|(_, p)| p.revoked) {
            ids.clear();
        }
        if !m.revoked {
            if ids.is_empty() {
                since = m.issued_at;
            }
            ids.push(m.id.clone());
        }
        last = Some((n, m));
    }
    (last, ids, since)
}

/// 이 에이전트·체인·계정의 지금 위임장. 끝낸 판이면 None. 등록된 키(`pubkey`)와 다른 키의 판이면 `stale`.
/// 위임장 파일을 못 읽으면 Err(이유).
pub(crate) fn current_mandate(agent: &str, pubkey: &str, chain_id: u64, from: &str) -> Result<Option<Current>, String> {
    let (last, ids, since) = chain_of(read_notes(chain_id)?, agent, chain_id, from);
    Ok(last.filter(|(_, m)| !m.revoked).map(|(note, body)| Current {
        stale: body.agent_key != pubkey,
        note,
        body,
        ids,
        since,
    }))
}

/// id 로 위임장 한 장 — 서명이 맞는 것만(검증 링크가 그대로 싣는다).
pub(crate) fn mandate_note(chain_id: u64, id: &str) -> Option<SignedNote> {
    read_notes(chain_id).ok()?.into_iter().find(|n| a::parse_mandate(n).is_some_and(|m| m.id == id))
}

/// 마지막 판(끝낸 판 포함) — 다음 판의 `prev` 를 잇는 데 쓴다.
fn latest(agent: &str, chain_id: u64, from: &str) -> Result<Option<(SignedNote, MandateBody)>, String> {
    Ok(chain_of(read_notes(chain_id)?, agent, chain_id, from).0)
}

fn units(s: &str) -> u64 {
    s.trim().parse().unwrap_or(0)
}

fn fmt_units(v: u64) -> String {
    crate::job::fmt_units(v)
}

fn today() -> u64 {
    now_secs() / 86_400
}

/// 결제가 위임장 안인가. 밖이면 Err(사람·AI가 읽을 이유 + 저장 코드).
pub(crate) fn check_reason(c: &Current, to: &str, amount_units: u64) -> Result<(), MandateDeny> {
    if c.stale {
        return Err(MandateDeny::Stale);
    }
    let usage = crate::history::mandate_usage(&c.ids, c.since, today()).map_err(|e| match e {
        crate::history::UsageError::Unreadable => MandateDeny::UsageUnreadable,
        crate::history::UsageError::ArchiveDamaged(path) => MandateDeny::ArchiveDamaged(path.display().to_string()),
    })?;
    check_at_reason(&c.body, to, amount_units, now_secs(), usage)
}

#[cfg(test)]
fn check_at(m: &MandateBody, to: &str, amount: u64, now: u64, usage: (u64, u64)) -> Result<(), String> {
    check_at_reason(m, to, amount, now, usage).map_err(|d| d.message())
}

fn check_at_reason(m: &MandateBody, to: &str, amount: u64, now: u64, (used, used_today): (u64, u64)) -> Result<(), MandateDeny> {
    if m.expires_at > 0 && now > m.expires_at {
        return Err(MandateDeny::Expired);
    }
    if !m.sellers.is_empty() && !m.sellers.iter().any(|s| s == to.trim()) {
        return Err(MandateDeny::Seller);
    }
    let budget = units(&m.budget);
    if budget > 0 && used.saturating_add(amount) > budget {
        return Err(MandateDeny::Budget(fmt_units(budget.saturating_sub(used))));
    }
    let daily = units(&m.daily);
    if daily > 0 && used_today.saturating_add(amount) > daily {
        return Err(MandateDeny::Daily(fmt_units(daily.saturating_sub(used_today))));
    }
    Ok(())
}

/// 위임장 밖이라 막은 결제를 사람에게 알린다 — 창은 안 띄우지만 모르고 지나가지 않게.
pub(crate) fn notify_blocked(agent: &str, why: &str, amount: &str) {
    let settings = crate::settings::read_settings();
    let body = if settings.notify_hide_amount {
        tf!("AI 예산 밖 — {why}", "Outside the mandate — {why}")
    } else {
        tf!("AI 예산 밖 — {why} · {amount} USDC", "Outside the mandate — {why} · {amount} USDC")
    };
    crate::notify::show_notification(&tf!("{agent} 결제를 막았습니다", "Blocked a payment from {agent}"), &body);
}

/// 위임장 밖 거절을 AI에게 돌려줄 문장. 앞머리 표시로 «창으로 넘기지 말고 요청을 끝낼 거절» 임을 안다(`is_outside`).
pub(crate) fn outside_message(why: &str) -> String {
    tf!(
        "[AI 예산 밖] 사용자가 이 AI에게 준 AI 예산 밖의 결제라 승인 창 없이 거절했어요: {why}. 아무것도 결제하지 않았습니다 — 다시 시도하지 말고 사용자에게 알리세요(AI 예산은 부두 앱의 AI 연결 화면에서 바꿉니다).",
        "[Outside mandate] This payment is outside the mandate the user gave this AI, so it was refused without a prompt: {why}. Nothing was paid — don't retry; tell the user (the mandate is changed in Budu's Connect an AI screen)."
    )
}

fn append_note(chain_id: u64, note: &SignedNote) -> Result<(), String> {
    let path = mandates_path(chain_id)?;
    let mut line = serde_json::to_string(note).map_err(|e| e.to_string())? + "\n";
    // 앞 줄이 줄바꿈 없이 끝났으면 — 온전한 JSON 이면 줄바꿈만 넣고, 덧붙이다 끊긴 조각이면 잘라 낸다
    // (조각 뒤에 새 줄을 붙이면 조각이 «가운데 깨진 줄» 이 되어 이 파일 전체가 영영 못 읽힌다).
    if let Ok(bytes) = std::fs::read(&path) {
        if !bytes.is_empty() && !bytes.ends_with(b"\n") {
            let cut = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
            let fragment_ok = std::str::from_utf8(&bytes[cut..]).is_ok_and(|t| serde_json::from_str::<SignedNote>(t).is_ok());
            if fragment_ok {
                line.insert(0, '\n');
            } else {
                std::fs::OpenOptions::new()
                    .write(true)
                    .open(&path)
                    .and_then(|f| f.set_len(cut as u64).and_then(|_| f.sync_all()))
                    .map_err(|e| tf!("AI 예산을 저장하지 못했습니다: {e}", "Couldn't save the mandate: {e}"))?;
            }
        }
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts
        .open(&path)
        .map_err(|e| tf!("AI 예산을 저장하지 못했습니다: {e}", "Couldn't save the mandate: {e}"))?;
    f.write_all(line.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| tf!("AI 예산을 저장하지 못했습니다: {e}", "Couldn't save the mandate: {e}"))
}

fn sign_note(signer: &crate::keys::SolKeypair, body: &str) -> Result<SignedNote, String> {
    let msg = a::offchain_message(body.as_bytes()).ok_or(ts!("AI 예산이 너무 깁니다", "The mandate is too long"))?;
    let sig = signer.sign(&msg);
    Ok(SignedNote {
        message: body.to_string(),
        signer: bs58::encode(signer.public_key()).into_string(),
        sig: bs58::encode(sig).into_string(),
    })
}

const MAX_SELLERS: usize = 16;

/// 판매자 주소 한 줄씩 — base58 32바이트만, 겹치면 하나로.
fn clean_sellers(list: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for s in list.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if a::b58_32(s).is_none() {
            return Err(tf!("판매자 주소가 올바르지 않습니다: {s}", "That seller address isn't valid: {s}"));
        }
        if !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    }
    // 위임장은 결제 재요청 헤더(`X-Budu-Mandate`)로 판매자에게도 간다 — 목록이 길면 헤더가 커져 거절당할 수 있다.
    if out.len() > MAX_SELLERS {
        return Err(tf!("허용 판매자는 {MAX_SELLERS}곳까지입니다", "Up to {MAX_SELLERS} allowed sellers"));
    }
    Ok(out)
}

/// 위임장을 쓰거나 바꾼다(비밀번호 → 지갑 키 서명). 금액은 십진 USDC, 빈 값·0 = 제한 없음. `expires_days` 0 = 만료 없음.
#[tauri::command]
pub(crate) async fn set_mandate(
    agent: String,
    password: String,
    budget: String,
    daily: String,
    sellers: Vec<String>,
    expires_days: u64,
) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let reg = registry();
    let Some(agent_key) = reg.key_of(&agent).map(String::from) else {
        return Err(ts!("먼저 이 AI를 등록하십시오.", "Register this AI first.").into());
    };
    let to_units = |s: &str| -> Result<String, String> {
        let s = s.trim();
        if s.is_empty() {
            return Ok("0".into());
        }
        crate::job::usdc_units(s)
            .map(|u| u.to_string())
            .ok_or_else(|| tf!("금액이 올바르지 않습니다: {s}", "That amount isn't valid: {s}"))
    };
    let budget = to_units(&budget)?;
    let daily = to_units(&daily)?;
    let sellers = clean_sellers(&sellers)?;
    if expires_days > 3650 {
        return Err(ts!("기간이 너무 깁니다", "That period is too long").into());
    }
    write_mandate(&password, &agent, &agent_key, budget, daily, sellers, expires_days, false)
}

/// 위임장을 끝낸다(끝낸 판을 서명해 덧붙인다). 이 뒤로 이 AI는 위임장 없이 지갑 한도만 받는다.
#[tauri::command]
pub(crate) async fn end_mandate(agent: String, password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let reg = registry();
    let agent_key = reg.key_of(&agent).unwrap_or_default().to_string();
    write_mandate(&password, &agent, &agent_key, "0".into(), "0".into(), Vec::new(), 0, true)
}

#[allow(clippy::too_many_arguments)]
fn write_mandate(
    password: &str,
    agent: &str,
    agent_key: &str,
    budget: String,
    daily: String,
    sellers: Vec<String>,
    expires_days: u64,
    revoked: bool,
) -> Result<(), String> {
    if !a::agent_id_ok(agent) {
        return Err(tf!("모르는 AI 이름입니다: {agent}", "Unknown AI name: {agent}"));
    }
    let chain_id = crate::chain::active_chain().chain_id;
    let account = crate::wallet::active_account()?;
    // 비밀번호 풀기(느림)는 잠금 밖에서 — 아래 잠금은 사슬 읽기부터 덧붙이기까지만.
    let (signer, _phrase) = crate::wallet::unlock_signer_keep(password)?;
    let from = bs58::encode(signer.public_key()).into_string();
    if from != account.address.trim() {
        return Err(ts!("계정이 바뀌었습니다. 다시 시도하십시오.", "The account changed. Try again.").into());
    }
    let _w = MANDATE_WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let last = latest(agent, chain_id, &from)?;
    // 시각은 앞 판보다 이르면 안 된다(사슬 검증) — 시계가 뒤로 갔어도 «끝내기» 가 조용히 버려지지 않게 앞 판 시각에 맞춘다.
    let now = now_secs().max(last.as_ref().map_or(0, |(_, m)| m.issued_at));
    let prev = last.map(|(_, m)| m.id).unwrap_or_default();
    let body = MandateBody {
        v: 1,
        kind: a::MANDATE_KIND.into(),
        id: format!("m-{now}-{}", &a::hex(&rand::random::<[u8; 4]>())),
        chain_id,
        from,
        signer_role: "wallet".into(),
        agent: agent.into(),
        agent_key: agent_key.into(),
        budget,
        daily,
        sellers,
        // 기간은 실제 지금부터 — 시각 보정(앞 판에 맞춤)이 기간까지 늘리지 않게.
        expires_at: if expires_days == 0 { 0 } else { now_secs() + expires_days * 86_400 },
        issued_at: now,
        prev,
        revoked,
    };
    let json = serde_json::to_string(&body).map_err(|e| e.to_string())?;
    let note = sign_note(&signer, &json)?;
    if a::parse_mandate(&note).is_none() {
        return Err(ts!("AI 예산 서명을 확인하지 못했습니다.", "Couldn't verify the mandate signature.").into());
    }
    append_note(chain_id, &note)
}

/// `outside_message` 로 만든 거절인가 — 자율·예산 경로에서 이 거절은 승인 창으로 넘기지 않고 요청을 끝낸다.
pub(crate) fn is_outside(e: &str) -> bool {
    e.starts_with("[AI 예산 밖]") || e.starts_with("[Outside mandate]")
}

// ── 화면 ──────────────────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
pub(crate) struct MandateView {
    id: String,
    budget: String,
    daily: String,
    sellers: Vec<String>,
    expires_at: u64,
    issued_at: u64,
    used: String,
    used_today: String,
    /// 지금 시각 기준으로 끝났다.
    expired: bool,
    /// 서명한 원문(내보내기·검증 페이지용).
    note: SignedNote,
    /// 예전 키에 묶인 판 — 이 AI의 결제를 모두 막는 중. 다시 서명해야 한다.
    stale: bool,
    /// 사용액을 셌다. false 면 내역을 못 읽어 막는 중.
    usage_ok: bool,
    /// 보관 파일의 깨진 줄 때문에 못 셌으면 그 파일 경로(빈 값 = 그 이유 아님). 화면이 «그 줄을 고치거나 지우기» 를 보인다.
    usage_archive: String,
}

#[derive(Serialize)]
pub(crate) struct AgentView {
    id: String,
    /// 등록부에 키가 있다.
    registered: bool,
    key_tail: String,
    /// 이 AI의 사이드카가 지금 떠 있다(하트비트 15초 안).
    alive: bool,
    /// 떠 있는 사이드카가 키를 읽었다(= 서명한 요청을 보낸다). 떠 있는데 false 면 다시 등록·재시작이 필요하다.
    alive_keyed: bool,
    mandate: Option<MandateView>,
    /// 위임장 파일을 못 읽음 — 이 AI의 결제를 막는 중(빈 값 = 문제 없음).
    mandate_error: String,
    recent: Vec<crate::policy::HistoryEntry>,
}

#[derive(serde::Deserialize)]
struct Alive {
    ts: u64,
    #[serde(default)]
    keyed: bool,
}

fn view(id: &str, reg: &a::Registry, chain_id: u64, from: &str) -> AgentView {
    let key = reg.key_of(id).map(String::from);
    let alive: Option<Alive> = budu_dir()
        .ok()
        .and_then(|d| a::alive_path(&d, id))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok());
    let fresh = alive.as_ref().is_some_and(|x| now_secs().saturating_sub(x.ts) <= 15);
    let (cur, mandate_error) = match key.as_deref().map(|k| current_mandate(id, k, chain_id, from)) {
        Some(Ok(c)) => (c, String::new()),
        Some(Err(e)) => (None, e),
        None => (None, String::new()),
    };
    let mandate = cur.map(|c| {
        let usage = crate::history::mandate_usage(&c.ids, c.since, today());
        let usage_archive = match &usage {
            Err(crate::history::UsageError::ArchiveDamaged(p)) => p.display().to_string(),
            _ => String::new(),
        };
        let (used, used_today) = usage.as_ref().copied().unwrap_or((0, 0));
        let (note, m) = (c.note, c.body);
        MandateView {
            id: m.id.clone(),
            budget: fmt_units(units(&m.budget)),
            daily: fmt_units(units(&m.daily)),
            sellers: m.sellers.clone(),
            expires_at: m.expires_at,
            issued_at: m.issued_at,
            used: fmt_units(used),
            used_today: fmt_units(used_today),
            expired: m.expires_at > 0 && now_secs() > m.expires_at,
            note,
            stale: c.stale,
            usage_ok: usage.is_ok(),
            usage_archive,
        }
    });
    AgentView {
        id: id.into(),
        registered: key.is_some(),
        key_tail: key.as_deref().map(a::key_tail).unwrap_or_default(),
        alive: fresh,
        alive_keyed: fresh && alive.is_some_and(|x| x.keyed),
        mandate,
        mandate_error,
        recent: crate::history::recent_for_agent(id, 5),
    }
}

/// AI 연결 화면의 목록 — 부두가 등록을 대행하는 AI마다 한 줄.
#[tauri::command]
pub(crate) fn get_agents() -> Vec<AgentView> {
    let reg = registry();
    let chain_id = crate::chain::active_chain().chain_id;
    let from = crate::wallet::active_account().map(|a| a.address).unwrap_or_default();
    a::AGENTS.iter().map(|id| view(id, &reg, chain_id, from.trim())).collect()
}

/// 승인 창 한 줄 — 이 요청을 누가 보냈나.
#[derive(Serialize)]
pub(crate) struct RequestAgentView {
    /// "registered" | "unregistered" | "keyless" | "bad"
    state: &'static str,
    id: String,
    key_tail: String,
    /// 위임장이 있고 이 결제가 지금 그 안이면 그 id(창에 «위임장 안» 표시).
    mandate: String,
}

#[tauri::command]
pub(crate) fn get_request_agent(id: String) -> Option<RequestAgentView> {
    let req = crate::ipc::read_request().filter(|r| r.id == id)?;
    Some(match verdict(&req) {
        Verdict::Keyless => RequestAgentView { state: "keyless", id: String::new(), key_tail: String::new(), mandate: String::new() },
        Verdict::BadSig => RequestAgentView { state: "bad", id: String::new(), key_tail: String::new(), mandate: String::new() },
        Verdict::Unregistered { id, pubkey } => {
            RequestAgentView { state: "unregistered", id, key_tail: a::key_tail(&pubkey), mandate: String::new() }
        }
        Verdict::Registered { id, pubkey } => {
            let w = who(&req).unwrap_or_default();
            let units = crate::job::usdc_units(&req.amount).unwrap_or(u64::MAX);
            let inside = w.mandate.is_some() && w.check(&req.to, units).is_ok();
            let mandate = if inside { w.mandate_id().to_string() } else { String::new() };
            RequestAgentView { state: "registered", id, key_tail: a::key_tail(&pubkey), mandate }
        }
    })
}

/// 영수증 검증 — 위임장·영수증 원문(JSON)을 받아 «사람이 서명한 범위 안의 결제» 인가. 검증 페이지(신원 단계)가 같은 판정을 쓴다.
#[derive(Serialize)]
pub(crate) struct ReceiptCheck {
    ok: bool,
    reason: String,
    agent: String,
    url: String,
    sha256: String,
    amount: String,
    budget: String,
}

#[tauri::command]
pub(crate) fn verify_receipt(mandate: String, receipt: String) -> ReceiptCheck {
    let parse = |s: &str| serde_json::from_str::<SignedNote>(s).ok();
    let (Some(m), Some(r)) = (parse(&mandate), parse(&receipt)) else {
        return ReceiptCheck {
            ok: false,
            reason: "format".into(),
            agent: String::new(),
            url: String::new(),
            sha256: String::new(),
            amount: String::new(),
            budget: String::new(),
        };
    };
    match a::receipt_within(&m, &r) {
        Ok((m, r)) => ReceiptCheck {
            ok: true,
            reason: String::new(),
            agent: r.agent,
            url: r.url,
            sha256: r.sha256,
            amount: fmt_units(units(&r.amount)),
            budget: fmt_units(units(&m.budget)),
        },
        Err(why) => ReceiptCheck {
            ok: false,
            reason: why.into(),
            agent: String::new(),
            url: String::new(),
            sha256: String::new(),
            amount: String::new(),
            budget: String::new(),
        },
    }
}

#[cfg(test)]
mod tests {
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
}
