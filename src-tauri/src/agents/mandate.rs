// 위임장 — 읽기 · 판정 · 서명해 덧붙이기.

use super::*;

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

pub(super) fn parse_notes(text: &str) -> Result<Vec<SignedNote>, ()> {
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
pub(super) fn chain_of(notes: Vec<SignedNote>, agent: &str, chain_id: u64, from: &str) -> (Option<(SignedNote, MandateBody)>, Vec<String>, u64) {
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

pub(super) fn units(s: &str) -> u64 {
    s.trim().parse().unwrap_or(0)
}

pub(super) fn fmt_units(v: u64) -> String {
    crate::job::fmt_units(v)
}

pub(super) fn today() -> u64 {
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
pub(super) fn check_at(m: &MandateBody, to: &str, amount: u64, now: u64, usage: (u64, u64)) -> Result<(), String> {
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
pub(super) fn clean_sellers(list: &[String]) -> Result<Vec<String>, String> {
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

#[allow(clippy::too_many_arguments)]
pub(super) fn write_mandate(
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
