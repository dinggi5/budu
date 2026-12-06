// 설정 보호 팝업 — 바뀐 항목 문장 조립, 팝업 상태 판정, 다이제스트 대조.

use super::*;

/// 큰 창을 띄우고 화면에 «다시 확인» 을 알린다.
pub(super) fn notify() {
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
    let tail: String = x
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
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
    if b {
        ts!("켜짐", "on")
    } else {
        ts!("꺼짐", "off")
    }
    .to_string()
}

pub(super) fn item(d: &Diff) -> SealItem {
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
            SealItem {
                label: format!("{} {what}", net_name(id)),
                before: shown(before),
                after: shown(after),
            }
        }
        Diff::Toggle(name, before, after) => SealItem {
            label: match *name {
                "auto_trusted_only" => ts!("화이트리스트 자율 결제", "Whitelist autopay"),
                _ => ts!(
                    "승인한 주소를 화이트리스트에 추가",
                    "Add approved addresses to the whitelist"
                ),
            }
            .to_string(),
            before: on_off(*before),
            after: on_off(*after),
        },
        Diff::Trusted(id, addr, added) => SealItem {
            label: if *added {
                tf!(
                    "{} 화이트리스트에 추가: {}",
                    "Added to the {} whitelist: {}",
                    net_name(id),
                    short_addr(addr)
                )
            } else {
                tf!(
                    "{} 화이트리스트에서 삭제: {}",
                    "Removed from the {} whitelist: {}",
                    net_name(id),
                    short_addr(addr)
                )
            },
            before: String::new(),
            after: String::new(),
        },
        Diff::Agent(id, ch, before, after) => SealItem {
            label: match ch {
                AgentChange::Added => {
                    tf!("AI 연결 추가: {}", "AI connection added: {}", agent_name(id))
                }
                AgentChange::Changed => {
                    tf!("AI 키 바뀜: {}", "AI key changed: {}", agent_name(id))
                }
                AgentChange::Removed => tf!(
                    "AI 연결 삭제: {}",
                    "AI connection removed: {}",
                    agent_name(id)
                ),
            },
            before: if before.is_empty() {
                String::new()
            } else {
                short_addr(before)
            },
            after: if after.is_empty() {
                String::new()
            } else {
                short_addr(after)
            },
        },
    }
}

/// 팝업 판정. `phrase` 가 있으면(세션) 니모닉의 계정 0, 없으면 지갑 파일의 평문 주소로 — 보이기용.
pub(super) fn check(phrase: Option<&str>) -> SealCheck {
    let ok = SealCheck {
        state: "ok",
        items: Vec::new(),
        digest: String::new(),
    };
    let a0 = match phrase {
        Some(p) => account0_of(p).ok(),
        None => crate::session::peek_phrase()
            .and_then(|p| account0_of(&p).ok())
            .or_else(file_account0),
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
        let state = if sealed_for(&a0).is_some() {
            "changed"
        } else {
            "missing"
        };
        return SealCheck {
            state,
            items: vec![unreadable],
            digest: String::new(),
        };
    };
    check_with(&a0, &cur)
}

pub(super) fn check_with(a0: &str, cur: &Sealed) -> SealCheck {
    let ok = SealCheck {
        state: "ok",
        items: Vec::new(),
        digest: String::new(),
    };
    let sealed = sealed_for(a0);
    let missing = sealed.is_none() && is_missing(a0);
    if !danger(cur, sealed.as_ref(), missing) {
        return ok;
    }
    let digest = seal::digest(cur);
    match sealed {
        Some(s) => SealCheck {
            state: "changed",
            items: seal::diffs(&s, cur).iter().map(item).collect(),
            digest,
        },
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
            .map(|d| SealItem {
                before: String::new(),
                ..item(d)
            })
            .collect(),
            digest,
        },
    }
}

pub(super) fn verify_expected_digest(
    cur: &Sealed,
    expected_digest: Option<&str>,
) -> Result<(), String> {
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
