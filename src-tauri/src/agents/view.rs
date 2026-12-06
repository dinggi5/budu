// AI 연결 화면에 보내는 값 — AI 마다 한 줄과 위임장 요약.

use super::*;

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

pub(super) fn view(id: &str, reg: &a::Registry, chain_id: u64, from: &str) -> AgentView {
    let key = reg.key_of(id).map(String::from);
    let alive: Option<Alive> = budu_dir()
        .ok()
        .and_then(|d| a::alive_path(&d, id))
        .and_then(|p| crate::store::read_to_string_limited(&p, 4 * 1024).ok())
        .and_then(|t| serde_json::from_str(&t).ok());
    let now = now_secs();
    let fresh = alive
        .as_ref()
        .is_some_and(|x| x.ts <= now.saturating_add(30) && now.saturating_sub(x.ts) <= 15);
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
