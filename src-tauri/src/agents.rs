// 에이전트 등록부 · 위임장 — GUI 쪽(형식·검증은 `shared/agent.rs`).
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

fn reg_lock() -> std::sync::MutexGuard<'static, ()> {
    REG.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn registry() -> a::Registry {
    budu_dir().map(|d| a::read_registry(&d)).unwrap_or_default()
}

/// 이 AI 의 에이전트 키를 준비한다 — 키 파일과 등록부가 맞으면 그대로, 아니면 새로 만든다. 돌려주는 값 = 공개키.
/// 등록(«연결»·«다시 등록»)이 부른다. 이미 있으면 바꾸지 않는다 — 다시 등록할 때마다 키가 바뀌면 위임장이 풀린다.
pub(crate) fn ensure_key(id: &str) -> Result<String, String> {
    if !a::agent_id_ok(id) {
        return Err(tf!("모르는 AI 이름이에요: {id}", "Unknown AI name: {id}"));
    }
    let _g = reg_lock();
    let dir = budu_dir()?;
    let path = a::key_path(&dir, id).expect("id 확인함");
    let mut reg = a::read_registry(&dir);
    if let (Some(pk), Some(have)) = (read_pubkey(&path, id), reg.key_of(id)) {
        if pk == have {
            return Ok(pk);
        }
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
    Ok(pubkey)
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
/// 권한을 줄이는 일이라 비밀번호를 묻지 않는다. 다시 쓰려면 AI 연결 화면에서 «다시 등록».
#[tauri::command]
pub(crate) fn revoke_agent_key(id: String) -> Result<(), String> {
    if !a::agent_id_ok(&id) {
        return Err(tf!("모르는 AI 이름이에요: {id}", "Unknown AI name: {id}"));
    }
    let _g = reg_lock();
    let dir = budu_dir()?;
    let mut reg = a::read_registry(&dir);
    reg.agents.retain(|e| e.id != id);
    write_json(a::registry_path(&dir), &reg)?;
    if let Some(p) = a::key_path(&dir, &id) {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(tf!("키 파일을 지우지 못했어요: {e}", "Couldn't delete the key file: {e}")),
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
    if !a::verify_request(&req.agent_fields(), sig) {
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
        "결제 요청의 에이전트 서명이 맞지 않아요 — 누가 요청을 고쳤을 수 있어 처리하지 않았습니다. 아무것도 결제하지 않았습니다.",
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
    /// 그 에이전트의 지금 위임장(서명 확인됨).
    pub(crate) mandate: Option<(SignedNote, MandateBody)>,
}

impl Who {
    pub(crate) fn mandate_id(&self) -> &str {
        self.mandate.as_ref().map(|(_, m)| m.id.as_str()).unwrap_or("")
    }
    pub(crate) fn note(&self) -> Option<SignedNote> {
        self.mandate.as_ref().map(|(n, _)| n.clone())
    }
}

/// 요청의 «누가». 서명이 틀리면 Err(이유).
pub(crate) fn who(req: &PaymentRequest) -> Result<Who, String> {
    match verdict(req) {
        Verdict::BadSig => Err(bad_sig_message()),
        Verdict::Registered { id, pubkey } => {
            let chain = if req.chain_id != 0 { req.chain_id } else { crate::chain::active_chain().chain_id };
            let mandate = current_mandate(&id, &pubkey, chain, req.from.trim());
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

fn read_notes(chain_id: u64) -> Vec<SignedNote> {
    let Ok(p) = mandates_path(chain_id) else { return Vec::new() };
    std::fs::read_to_string(p)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// 이 에이전트(키)·체인·계정의 지금 위임장 — 서명이 맞는 마지막 판. 끝낸 판이거나 다른 키의 판이면 None.
pub(crate) fn current_mandate(agent: &str, pubkey: &str, chain_id: u64, from: &str) -> Option<(SignedNote, MandateBody)> {
    latest(agent, chain_id, from).filter(|(_, m)| !m.revoked && m.agent_key == pubkey)
}

/// 마지막 판(끝낸 판 포함) — 다음 판의 `prev` 를 잇는 데도 쓴다.
fn latest(agent: &str, chain_id: u64, from: &str) -> Option<(SignedNote, MandateBody)> {
    // 뒤에서부터 — 마지막 유효한 줄이 지금 판이다.
    read_notes(chain_id)
        .into_iter()
        .rev()
        .filter_map(|n| a::parse_mandate(&n).map(|m| (n, m)))
        .find(|(_, m)| m.agent == agent && m.chain_id == chain_id && m.from == from)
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

/// 결제가 위임장 안인가. 밖이면 Err(사람·AI 가 읽을 이유).
/// `extra` = 아직 내역에 안 적힌, 이 결제 앞에 떼어 둔 몫(지금은 0 — 결제는 한 번에 한 건).
pub(crate) fn check(m: &MandateBody, to: &str, amount_units: u64) -> Result<(), String> {
    check_at(m, to, amount_units, now_secs(), crate::history::mandate_usage(&m.id, today()))
}

fn check_at(m: &MandateBody, to: &str, amount: u64, now: u64, (used, used_today): (u64, u64)) -> Result<(), String> {
    if m.expires_at > 0 && now > m.expires_at {
        return Err(ts!("위임장 기간이 끝났어요", "the mandate has expired").into());
    }
    if !m.sellers.is_empty() && !m.sellers.iter().any(|s| s == to.trim()) {
        return Err(ts!("위임장이 허용하지 않은 판매자예요", "this seller isn't allowed by the mandate").into());
    }
    let budget = units(&m.budget);
    if budget > 0 && used.saturating_add(amount) > budget {
        return Err(tf!(
            "위임장 예산을 넘어요(남은 {} USDC)",
            "it's over the mandate budget ({} USDC left)",
            fmt_units(budget.saturating_sub(used))
        ));
    }
    let daily = units(&m.daily);
    if daily > 0 && used_today.saturating_add(amount) > daily {
        return Err(tf!(
            "위임장의 오늘 한도를 넘어요(남은 {} USDC)",
            "it's over the mandate's daily limit ({} USDC left today)",
            fmt_units(daily.saturating_sub(used_today))
        ));
    }
    Ok(())
}

/// 위임장 밖이라 막은 결제를 사람에게 알린다 — 창은 안 띄우지만 모르고 지나가지 않게.
pub(crate) fn notify_blocked(agent: &str, why: &str, amount: &str) {
    let settings = crate::settings::read_settings();
    let body = if settings.notify_hide_amount {
        tf!("위임장 밖 — {why}", "Outside the mandate — {why}")
    } else {
        tf!("위임장 밖 — {why} · {amount} USDC", "Outside the mandate — {why} · {amount} USDC")
    };
    crate::notify::show_notification(&tf!("{agent} 결제를 막았습니다", "Blocked a payment from {agent}"), &body);
}

/// 위임장 밖 거절을 AI 에게 돌려줄 문장.
pub(crate) fn outside_message(why: &str) -> String {
    tf!(
        "사용자가 이 AI 에게 준 위임장 밖의 결제라 승인 창 없이 거절했어요: {why}. 아무것도 결제하지 않았습니다 — 다시 시도하지 말고 사용자에게 알리세요(위임장은 부두 앱의 AI 연결 화면에서 바꿉니다).",
        "This payment is outside the mandate the user gave this AI, so it was refused without a prompt: {why}. Nothing was paid — don't retry; tell the user (the mandate is changed in Budu's Connect an AI screen)."
    )
}

fn append_note(chain_id: u64, note: &SignedNote) -> Result<(), String> {
    let path = mandates_path(chain_id)?;
    let line = serde_json::to_string(note).map_err(|e| e.to_string())? + "\n";
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts
        .open(&path)
        .map_err(|e| tf!("위임장을 저장하지 못했어요: {e}", "Couldn't save the mandate: {e}"))?;
    f.write_all(line.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| tf!("위임장을 저장하지 못했어요: {e}", "Couldn't save the mandate: {e}"))
}

fn sign_note(signer: &crate::keys::SolKeypair, body: &str) -> Result<SignedNote, String> {
    let msg = a::offchain_message(body.as_bytes()).ok_or(ts!("위임장이 너무 길어요", "The mandate is too long"))?;
    let sig = signer.sign(&msg);
    Ok(SignedNote {
        message: body.to_string(),
        signer: bs58::encode(signer.public_key()).into_string(),
        sig: bs58::encode(sig).into_string(),
    })
}

/// 판매자 주소 한 줄씩 — base58 32바이트만, 겹치면 하나로.
fn clean_sellers(list: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for s in list.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if a::b58_32(s).is_none() {
            return Err(tf!("판매자 주소가 올바르지 않아요: {s}", "That seller address isn't valid: {s}"));
        }
        if !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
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
        return Err(ts!("먼저 이 AI 를 등록하세요.", "Register this AI first.").into());
    };
    let to_units = |s: &str| -> Result<String, String> {
        let s = s.trim();
        if s.is_empty() {
            return Ok("0".into());
        }
        crate::job::usdc_units(s)
            .map(|u| u.to_string())
            .ok_or_else(|| tf!("금액이 올바르지 않아요: {s}", "That amount isn't valid: {s}"))
    };
    let budget = to_units(&budget)?;
    let daily = to_units(&daily)?;
    let sellers = clean_sellers(&sellers)?;
    if expires_days > 3650 {
        return Err(ts!("기간이 너무 길어요", "That period is too long").into());
    }
    write_mandate(&password, &agent, &agent_key, budget, daily, sellers, expires_days, false)
}

/// 위임장을 끝낸다(끝낸 판을 서명해 덧붙인다). 이 뒤로 이 AI 는 위임장 없이 지갑 한도만 받는다.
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
        return Err(tf!("모르는 AI 이름이에요: {agent}", "Unknown AI name: {agent}"));
    }
    let chain_id = crate::chain::active_chain().chain_id;
    let account = crate::wallet::active_account()?;
    let (signer, _phrase) = crate::wallet::unlock_signer_keep(password)?;
    let from = bs58::encode(signer.public_key()).into_string();
    if from != account.address.trim() {
        return Err(ts!("계정이 바뀌었어요. 다시 시도하세요.", "The account changed. Try again.").into());
    }
    let prev = latest(agent, chain_id, &from).map(|(_, m)| m.id).unwrap_or_default();
    let now = now_secs();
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
        expires_at: if expires_days == 0 { 0 } else { now + expires_days * 86_400 },
        issued_at: now,
        prev,
        revoked,
    };
    let json = serde_json::to_string(&body).map_err(|e| e.to_string())?;
    let note = sign_note(&signer, &json)?;
    if a::parse_mandate(&note).is_none() {
        return Err(ts!("위임장 서명을 확인하지 못했어요.", "Couldn't verify the mandate signature.").into());
    }
    append_note(chain_id, &note)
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
}

#[derive(Serialize)]
pub(crate) struct AgentView {
    id: String,
    /// 등록부에 키가 있다.
    registered: bool,
    key_tail: String,
    /// 이 AI 의 사이드카가 지금 떠 있다(하트비트 15초 안).
    alive: bool,
    /// 떠 있는 사이드카가 키를 읽었다(= 서명한 요청을 보낸다). 떠 있는데 false 면 다시 등록·재시작이 필요하다.
    alive_keyed: bool,
    mandate: Option<MandateView>,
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
    let mandate = key.as_deref().and_then(|k| current_mandate(id, k, chain_id, from)).map(|(note, m)| {
        let (used, used_today) = crate::history::mandate_usage(&m.id, today());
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
        }
    });
    AgentView {
        id: id.into(),
        registered: key.is_some(),
        key_tail: key.as_deref().map(a::key_tail).unwrap_or_default(),
        alive: fresh,
        alive_keyed: fresh && alive.is_some_and(|x| x.keyed),
        mandate,
        recent: crate::history::recent_for_agent(id, 5),
    }
}

/// AI 연결 화면의 목록 — 부두가 등록을 대행하는 AI 마다 한 줄.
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
    /// 위임장 안이면 그 id(창에 «위임장 안» 표시).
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
            RequestAgentView { state: "registered", id, key_tail: a::key_tail(&pubkey), mandate: w.mandate_id().into() }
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

    #[test]
    fn verdict_separates_keyless_registered_unregistered_and_tampered() {
        use ed25519_dalek::{Signer as _, SigningKey};
        let k = SigningKey::from_bytes(&[9; 32]);
        let pk = bs58::encode(k.verifying_key().to_bytes()).into_string();
        let mut req = crate::ipc::tests::req_created(1);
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
        req.amount = "9.99".into();
        assert_eq!(verdict_with(&req, &reg), Verdict::BadSig);
    }
}
