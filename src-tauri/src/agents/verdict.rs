// 요청 판정 — 결제 요청을 보낸 AI 가 누구인지, 서명이 맞는지, 위임장 안인지.

use super::*;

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
/// 예산은 연 키와 같은 키의 요청만 덮는다(`job/mod.rs`).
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
    /// 요청 서명을 검증한 에이전트 공개키(위임장이 없어도 서명 직전 키 교체 여부를 대조한다).
    pub(crate) agent_key: String,
    /// 그 에이전트의 지금 위임장(서명·사슬 확인됨).
    pub(crate) mandate: Option<Current>,
}

impl Who {
    pub(crate) fn mandate_id(&self) -> &str {
        self.mandate.as_ref().map(|c| c.body.id.as_str()).unwrap_or("")
    }
    pub(crate) fn mandate_id_opt(&self) -> Option<String> {
        let id = self.mandate_id();
        (!id.is_empty()).then(|| id.to_string())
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
            Ok(Who { agent: id, agent_key: pubkey, mandate })
        }
        _ => Ok(Who::default()),
    }
}

/// 자율 결제 전용 «누가» — 이미 등록 확인된 `(expected_id, expected_pubkey)` 가 서명 직전에도 그대로일 때만 통과한다.
/// 중간에 등록부가 사라지거나 키가 바뀌었으면 `Who::default()`(위임장 없음)로 낮추지 않고 사람 승인으로 돌린다.
pub(crate) fn who_registered(
    req: &PaymentRequest,
    expected_id: &str,
    expected_pubkey: &str,
) -> Result<Who, String> {
    match verdict(req) {
        Verdict::BadSig => Err(bad_sig_message()),
        Verdict::Registered { id, pubkey } if id == expected_id && pubkey == expected_pubkey => {
            let chain = if req.chain_id != 0 { req.chain_id } else { crate::chain::active_chain().chain_id };
            let mandate = current_mandate(&id, &pubkey, chain, req.from.trim()).map_err(|e| outside_message(&e))?;
            Ok(Who { agent: id, agent_key: pubkey, mandate })
        }
        _ => Err(crate::session::NEEDS_PASSWORD.into()),
    }
}
