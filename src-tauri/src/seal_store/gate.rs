// 자율 결제 문 · 잠금 해제 시 보호 검증 · 앱 안에서 설정 바꾸기(`Change`).

use super::*;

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
    s.trusted
        .get(&chain_id.to_string())
        .is_some_and(|l| l.contains(&addr))
}

tokio::task_local! {
    /// 자율 결제 한 건이 검사 때 읽은 서명 값.
    static AUTOPAY: Sealed;
}

/// 자율 결제 한 건을 그 서명 값과 함께 돈다. 안쪽은 힙에 올린다(`chain::with_pinned_chain` 의 스택 이유와 같다).
pub(crate) fn with_autopay_seal<F: std::future::Future>(
    s: Sealed,
    fut: F,
) -> impl std::future::Future<Output = F::Output> {
    AUTOPAY.scope(s, Box::pin(fut))
}

/// 결제당·하루 한도 — 자율 결제 도중이면 서명된 값과 엄격한 쪽, 아니면(사람이 승인) 파일 그대로.
pub(crate) fn autopay_caps(single: &str, daily: &str) -> (String, String) {
    let id = crate::chain::active_chain().chain_id.to_string();
    AUTOPAY
        .try_with(|s| match s.limits.get(&id) {
            Some(l) => (
                seal::cap_stricter(single, &l.single_usdc),
                seal::cap_stricter(daily, &l.daily_usdc),
            ),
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
    pub(super) reseal: Option<Zeroizing<String>>,
    cand: Sealed,
}

impl Change {
    /// `edit` = 지금 값에 이 변경을 얹는 함수(판정·기대 상태용 — 실제 쓰기는 부르는 쪽).
    /// `phrase`(방금 넣은 비밀번호에서 푼 것 — 승인 창의 자동 학습)나 풀린 세션의 니모닉으로 다시 서명한다.
    /// 둘 다 없는데 보호 대상 칸이 바뀌면 `SEAL_NEEDS_UNLOCK`.
    pub(crate) fn begin(
        edit: impl FnOnce(&mut Sealed),
        phrase: Option<Zeroizing<String>>,
    ) -> Result<Change, String> {
        let cur = current()?;
        let mut cand = cur.clone();
        edit(&mut cand);
        if let Some(p) = phrase.or_else(crate::session::peek_phrase) {
            // 이미 바뀐 값 팝업이 떠 있어야 하는 상태면 다시 서명하지 않는다 — 앱 밖의 변경을 앱 안의 한 번이 덮어 받아들이면 안 된다.
            let a0 = account0_of(&p).ok();
            let sealed = a0.as_deref().and_then(sealed_for);
            let missing = sealed.is_none() && a0.as_deref().is_some_and(is_missing);
            let reseal = !danger(&cur, sealed.as_ref(), missing);
            return Ok(Change {
                reseal: reseal.then_some(p),
                cand,
            });
        }
        // 잠겨 있다 — 보호 대상 칸이 바뀌면(방향 무관) 잠금부터. 서명 없이 쓴 값은 앱 밖의 변경과 구별되지 않는다.
        if cand == cur {
            return Ok(Change { reseal: None, cand });
        }
        match file_account0() {
            Some(a0) if sealed_for(&a0).is_some() || is_missing(&a0) => {
                Err(SEAL_NEEDS_UNLOCK.into())
            }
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
