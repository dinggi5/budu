// 결제 승인 IPC 타입, 파일 경로·읽기·쓰기, 체인/계정 검증, 임대·만료 판정.

use super::*;

/// AI 에이전트가 보낸 결제 요청 1건. 비밀은 없다(비번은 GUI에서만 입력).
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct PaymentRequest {
    /// 고유 id (MCP가 생성한 유닉스 나노초 문자열). 결과 매칭용.
    pub(crate) id: String,
    /// 토큰 기호 — 지금은 "USDC" 하나(다른 값이면 승인하지 않는다).
    pub(crate) token: String,
    /// 받는 주소.
    pub(crate) to: String,
    /// 금액 (십진수 문자열).
    pub(crate) amount: String,
    /// 무엇에 대한 결제인지 — 사용자가 승인 팝업에서 보고 판단한다.
    pub(crate) memo: String,
    /// 요청 생성 유닉스 초 (타임아웃 카운트다운용).
    pub(crate) created: u64,
    /// 요청 종류 — 지금은 "x402"(오프체인 서명) 하나다. 없거나 모르는 값이면 승인하지 않는다.
    #[serde(default)]
    pub(crate) kind: String,
    /// x402일 때 결제 대상 리소스 URL — 402 를 낸 최종 URL(리다이렉트 뒤, 쿼리 제외). 승인 창에 보이고
    /// 상시 안전장치(`ipc/risk.rs`)가 판매자 출처·결제 대상을 가르는 데 쓴다. transfer면 빈 문자열.
    #[serde(default)]
    pub(crate) resource: String,
    /// 요청이 만들어진 시점의 체인 ID (MCP가 활성 체인으로 각인). 승인 시 현재 활성 체인과 다르면
    /// 거부한다 — "테스트넷이라 생각하고 만든 대기 요청"이 메인넷으로 바뀐 뒤 실행되는 것 차단.
    /// 0 = 미각인(옛 요청 파일 호환) → 체인 검사 건너뜀.
    #[serde(default)]
    pub(crate) chain_id: u64,
    /// 요청이 만들어진 시점의 **활성 계정** — MCP 가 wallet.enc 의 활성 계정을 각인한다.
    /// 승인 시 지금 계정과 다르면 거부하고, 승인 작업 전체를 이 계정으로 고정한다(체인과 같은 처방).
    /// `from` 이 빈 값 = 미각인(옛 요청 파일·옛 MCP) → **계정 0 의 요청**으로 본다(활성이 0 일 때만 승인).
    #[serde(default)]
    pub(crate) account: u32,
    #[serde(default)]
    pub(crate) from: String,
    /// **임대를 갱신하는 요청인가**. 새 MCP 는 기다리는 동안 요청 파일의 수정 시각을
    /// 주기적으로 갱신한다 — 멈추면(프로세스가 SIGKILL 로 죽어 `CancelOnDrop` 도 못 돈 경우) GUI 는
    /// `REQUEST_LEASE_SECS` 뒤부터 그 요청을 보여주지도 승인하지도 않는다. 옛 MCP 의 요청엔 이 필드가
    /// 없다(false) → 예전 규칙(5분+유예) 그대로다.
    #[serde(default)]
    pub(crate) lease: bool,
    /// x402 솔라나 결제 조건 — MCP 가 402 에서 고른 요구. 없으면 서명하지 않는다(닫힌 쪽).
    /// 승인 창이 이 값의 `fee_payer`·`memo` 를 같이 보여 준다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) svm: Option<crate::policy::SvmTerms>,
    /// 작업 이름표 — MCP 가 `clip_job` 으로 정리해 싣는다. 우리도 쓰기 전에 다시 정리한다(요청 파일은 아무나 쓴다).
    /// 이름표일 뿐 권한이 아니다 — 작업 예산은 사람이 승인 창에서만 연다(`job/mod.rs`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) job: String,
    /// 외부 응답 본문(또는 교차 출처 리다이렉트)에서 추출된 다른 출처 URL·주소 연쇄 결제의 원인 출처.
    /// 빈 값이 아니면 자율 결제·프로젝트 예산을 막고 승인 창에 출처 경고를 표시한다(에이전트 서명 포함).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) tainted_from: String,
    /// 1.4.2+ MCP 가 출처 추적 검사를 거쳤음을 나타내는 서명된 플래그(구버전 요청과 구분).
    #[serde(default)]
    pub(crate) taint_checked: bool,
    /// 1.5.3+ 비즈니스 기밀 메타데이터(선박명·B/L·인보이스 등). 온체인엔 평문을 쓰지 않고 해시·암호화한다.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) biz_meta: String,
    /// 에이전트 키 서명(`agent_shared::AgentSig`). 없으면 키 없는 연결 — 늘 사람에게 묻는다(`agents/mod.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) agent: Option<crate::agent_shared::AgentSig>,
}

impl PaymentRequest {
    /// 출처 추적 검사를 거쳤고 연쇄 결제 위험이 없는 요청인가 — 1.4.2+ MCP 의 서명된
    /// `taint_checked == true` 및 빈 `tainted_from` 일 때만 true.
    pub(crate) fn taint_clear(&self) -> bool {
        self.taint_checked && self.tainted_from.is_empty()
    }

    /// 에이전트 서명이 덮는 칸 — budu-mcp `PaymentRequest::agent_fields` 와 같은 순서·같은 값.
    pub(crate) fn agent_fields(&self) -> crate::agent_shared::ReqFields<'_> {
        crate::agent_shared::ReqFields {
            id: &self.id,
            created: self.created,
            kind: &self.kind,
            token: &self.token,
            to: &self.to,
            amount: &self.amount,
            memo: &self.memo,
            resource: &self.resource,
            chain_id: self.chain_id,
            account: self.account,
            from: &self.from,
            job: &self.job,
            svm: self.svm.as_ref(),
            tainted_from: &self.tainted_from,
            taint_checked: self.taint_checked,
            biz_meta: &self.biz_meta,
        }
    }
}

/// 대기 요청이 만들어진 체인과 현재 활성 체인이 같은지 검사한다. 다르면 거부 —
/// 승인/자율 경로 공용. chain_id 0 = 옛 미각인 요청이므로 검사를 건너뛴다(후방호환).
pub(crate) fn ensure_request_chain(req: &PaymentRequest) -> Result<(), String> {
    if req.chain_id != 0 && req.chain_id != crate::chain::active_chain().chain_id {
        return Err(ts!(
            "결제 요청이 만들어진 네트워크와 현재 네트워크가 다릅니다 — 네트워크를 확인하고 다시 요청하십시오.",
            "This request was made on a different network than the one you're on now — check the network and ask again."
        )
        .into());
    }
    Ok(())
}

/// 대기 요청이 각인한 계정과 지금 활성 계정이 같은지 검사한다. 다르면 거부 —
/// 승인/자율 경로 공용. MCP 는 요청을 쓸 때 wallet.enc 의 활성 계정(인덱스+주소)을 적고, GUI 는
/// 승인 순간 같은 파일을 다시 읽어 대조한다. 그 사이 사용자가 계정을 바꿨으면 「화면 계정 ≠ 돈
/// 나가는 계정」이므로 보내지 않는다. `from` 빈 값 = 옛 요청 → 계정 0 의 요청으로(아래).
pub(crate) fn ensure_request_account(req: &PaymentRequest) -> Result<(), String> {
    if req.from.is_empty() {
        // 각인이 없는 요청은 **계정 0 의 요청**이다. 이 앱보다 먼저 떠 있던
        // 옛 사이드카는 계정을 모르고 `address` 필드(= 계정 0)의 주소·잔액을 AI에게 말해 왔다 —
        // 그 정보로 만든 결제를 지금 활성인 다른 계정에서 내보내면 AI가 본 계정과 돈이 나가는
        // 계정이 갈린다. 지갑을 못 읽으면(옛 평문 지갑) 예전 동작 그대로 — 어차피 승인은 못 한다.
        if let Ok(w) = crate::wallet::read_encrypted() {
            if w.active_account().index != 0 {
                return Err(ts!(
                    "이 결제 요청엔 계정 정보가 없습니다(옛 AI 연결). 계정 1로 바꾸거나, AI 연결을 다시 한 뒤 요청하십시오.",
                    "This request carries no account (an older AI connection made it). Switch to Account 1, or reconnect the AI and ask again."
                )
                .into());
            }
        }
        return Ok(());
    }
    let active = crate::wallet::active_account()?;
    // base58 은 대소문자를 가린다 — 정확히 같아야 같은 계정.
    if active.index != req.account || active.address.trim() != req.from.trim() {
        return Err(ts!(
            "결제 요청이 만들어진 계정과 지금 계정이 다릅니다 — 계정을 확인하고 다시 요청하십시오.",
            "This request was made for a different account than the one that's active now — check the account and ask again."
        )
        .into());
    }
    Ok(())
}

/// 승인 작업을 고정할 계정 인덱스 — 각인된 요청은 그 계정, 각인 없는 옛 요청은 계정 0
/// (ensure_request_account 가 그때 활성도 0 임을 이미 확인했다).
pub(crate) fn request_account_index(req: &PaymentRequest) -> u32 {
    if req.from.is_empty() {
        0
    } else {
        req.account
    }
}

/// 결제 요청 처리 결과. GUI가 쓰고 MCP가 읽는다.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct PaymentResult {
    pub(crate) id: String,
    /// "approved" | "rejected" | "failed".
    pub(crate) status: String,
    /// approved + transfer 일 때 tx 해시, 아니면 "".
    pub(crate) tx_hash: String,
    /// rejected/failed 사유.
    pub(crate) detail: String,
    /// x402 승인일 때 부분 서명한 트랜잭션(MCP 가 PAYMENT-SIGNATURE 헤더로 조립). 그 밖엔 None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) x402: Option<SvmSigned>,
    /// 이 결제를 덮은 위임장 id — MCP 가 로컬 조달 영수증에 id 만 적는 데 쓴다(위임장 원문은 IPC 로도 내보내지 않는다).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) mandate_id: Option<String>,
}

/// GUI 생존 표시(하트비트). MCP는 이게 신선해야만 요청을 띄운다(앱 꺼져 있으면 5분 안 기다림).
#[derive(Serialize, Deserialize)]
pub(super) struct Heartbeat {
    pub(super) ts: u64,
    /// **승인 창을 실제로 띄울 수 있는 상태인가**. 러스트 스레드는 프로세스가 살아
    /// 있는 한 계속 하트비트를 찍으므로, WebView 만 죽으면 「앱은 살아 있다」고 말하면서
    /// 승인 창은 영영 안 뜬다 → MCP 가 요청을 받아 두고 5분을 조용히 기다린다.
    /// 창을 여러 번 깨워도 폴링이 안 돌아오면 이 값을 false 로 내려 MCP 가 **즉시 정직하게**
    /// 거절하게 한다. 기본 true = 이 필드가 없던 옛 파일과의 호환.
    #[serde(default = "ui_ok_default")]
    pub(super) ui_ok: bool,
    /// 🔴 **이 앱이 처리할 수 있는 결제 방식들**. MCP 가 요청을 쓰기 전에 본다.
    ///
    /// 왜 필요한가: MCP 사이드카는 앱 번들 안에 함께 실려 보통 앱과 같은 버전이지만, 소스 빌드로
    /// 등록했거나 앱만 옛것인 조합이 있을 수 있다. 그때 **새 MCP + 옛 앱**이면 옛 앱은
    /// 새 방식의 요청을 엉뚱하게 처리할 수 있다. 그래서 앱은 모르는 kind 를 거절하고, MCP 는
    /// **여기에 없는 방식이면 요청 자체를 안 쓴다**. 필드가 없으면 아무것도 못 하는 것으로 본다(닫힌 쪽).
    #[serde(default = "kinds_default")]
    pub(super) kinds: Vec<String>,
}

fn ui_ok_default() -> bool {
    true
}

/// 이 필드가 없는 하트비트 — 아무 방식도 못 한다고 본다(정본 `policy::kinds_legacy`, 빈 목록).
fn kinds_default() -> Vec<String> {
    crate::policy::kinds_legacy()
}

/// 지금 이 앱이 처리하는 결제 방식 전부. `approve_payment`·`auto_approve_payment` 의 match 팔과
/// **같이 움직여야 한다** — 하나를 늘리면 여기도 늘린다(안 늘리면 MCP 가 새 방식을 안 보낸다).
pub(super) fn supported_kinds() -> Vec<String> {
    crate::policy::kinds_supported()
}

pub(super) fn request_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("payment_request.json"))
}

pub(super) fn result_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("payment_result.json"))
}

pub(super) fn heartbeat_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("app_alive.json"))
}

/// 대기 중인 결제 요청을 읽는다 (없으면 None).
pub(crate) fn read_request() -> Option<PaymentRequest> {
    request_path()
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
}

/// MCP 가 승인을 기다리는 시간(초). budu-mcp 의 APPROVAL_TIMEOUT 과 같은 값.
pub(super) const APPROVAL_WINDOW_SECS: u64 = 300;
/// 그 뒤로도 이만큼은 "살아 있는 요청"으로 본다 — GUI 가 MCP 보다 먼저 포기해서
/// 사용자가 승인할 수 있는 요청을 못 보게 되는 일이 없도록 한 여유분.
pub(super) const STALE_GRACE_SECS: u64 = 60;

/// 승인 창이 닫혔어도 소용없을 만큼 오래된(또는 시각이 말이 안 되는) 요청인가.
/// 정상 타임아웃이면 MCP 가 cancel_request 로 파일을 치우지만, MCP 프로세스가 대기 중
/// 죽으면(예: AI 앱 재시작) 파일이 그대로 남는다. 그걸 영원히 "대기 중"으로 보면
/// 승인 창이 영영 맨 위에 박혀 있다.
///
/// created 는 프로세스를 넘나드는 파일이라 벽시계일 수밖에 없다. 시계가 크게 뒤로 밀려
/// created 가 "미래"가 되면 경과가 늘 0이라 영원히 안 늙으므로, 유예를 넘는 미래 시각도
/// 만료로 본다(잠깐의 시계 오차는 유예 안에서 그대로 통과).
pub(super) fn is_stale(req: &PaymentRequest) -> bool {
    let now = now_secs();
    if req.created > now.saturating_add(STALE_GRACE_SECS) {
        return true;
    }
    now.saturating_sub(req.created) > APPROVAL_WINDOW_SECS + STALE_GRACE_SECS
}

/// 이 요청의 남은 승인 시간(초) — 승인 창 카운트다운(format.ts secsLeft)과 같은 식.
/// created 가 미래면(시계 오차) 경과 0 으로 본다(is_stale 의 유예를 넘는 미래는 거기서 걸러진다).
pub(crate) fn secs_left(req: &PaymentRequest, now: u64) -> u64 {
    APPROVAL_WINDOW_SECS.saturating_sub(now.saturating_sub(req.created))
}

/// 지금 사람 승인을 기다리는 살아 있는 요청 (없거나 만료면 None).
/// 승인 창의 항상 위 고정(appwin)과 프론트 승인 모달이 **같은 이 값**에서 나와야
/// "모달은 떠 있는데 게이트는 꺼진" 불일치가 생기지 않는다.
pub(crate) fn live_request() -> Option<PaymentRequest> {
    read_request().filter(|r| !is_stale(r) && !lease_lapsed(r))
}

/// 기다리는 쪽(MCP)이 임대 갱신을 멈췄나 — 멈췄으면(30초) 그 요청은 보여주지도 승인하지도 않는다.
/// 여기선 파일을 지우지 않는다: 잠깐 끊겼다 다시 갱신되면 되살아나야 한다. 2분 넘게 끊기면(`lease_dead`)
/// 감시 스레드가 치운다 — 맥이 잠들었다 깬 직후는 MCP 가 갱신할 틈을 주려고 10초 기다린다(`watchdog::settled`).
pub(super) fn lease_lapsed(req: &PaymentRequest) -> bool {
    crate::policy::lease_lapsed(req.lease, request_age())
}

/// 요청 파일 수정 시각으로부터 지난 초 — 임대 갱신이 마지막으로 닿은 때. 못 읽으면 None.
fn request_age() -> Option<u64> {
    request_path()
        .ok()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| std::time::SystemTime::now().duration_since(t).ok())
        .map(|d| d.as_secs())
}

/// 임대가 **오래** 끊겼나(임대 시간의 4배 = 2분) — 기다리던 MCP 가 죽었다고 볼 만큼.
/// 잠깐 끊긴 것(노트북 잠자기)은 `lease_lapsed` 로 숨기기만 하고, 이만큼 끊기면 감시 스레드가 파일을 치운다 —
/// 안 치우면 MCP 의 한 건 가드(`has_pending`)가 5분+유예 동안 새 결제를 전부 «이미 대기 중» 으로 거절하는데
/// 사람 화면엔 그 요청이 안 보여 처리할 길이 없다. 임대가 끊긴 요청은 승인도 안 되므로 지워도 나간 돈은 없다.
pub(crate) fn lease_dead(req: &PaymentRequest) -> bool {
    req.lease
        && request_age().is_some_and(|a| a > crate::policy::REQUEST_LEASE_SECS * 4)
}

/// 처리 결과를 기록하고 대기 요청을 치운다 (single-flight 해제).
///
/// 🔴 **결과 파일도 요청 파일도, 「이 결과의 요청」이 아직 대기 중일 때만 건드린다**.
/// 결과 파일은 **한 칸뿐**이라, 늦게 끝난 승인 A 가 그 뒤
/// 승인된 B 의 결과를 덮으면 **B 를 기다리던 쪽은 돈이 나갔는데도 시간 초과**로 보고
/// 재시도한다(이중 결제). 요청 파일 쪽도 같은 이유로 남의 것을 치우면 안 된다.
///
/// 내 요청이 이미 사라졌다면(상대가 시간 초과로 거둬감) **조용히 아무것도 안 쓴다** —
/// 그 결과를 기다리는 쪽은 이미 없고, 결과를 남기면 다음 사람의 답을 가린다.
/// 사람에게는 어차피 호출자(승인 창)가 반환값으로 결과를 보여준다.
pub(crate) fn resolve_request(result: &PaymentResult) -> Result<(), String> {
    let pending = read_request().map(|r| r.id);
    if !owns_pending(pending.as_deref(), &result.id) {
        return Ok(());
    }
    write_json(result_path()?, result)?;
    // 확인과 삭제를 한 걸음으로 — 위에서 본 뒤 MCP 가 거두고 새 요청이 들어왔으면 그건 안 지운다.
    if let Ok(p) = request_path() {
        crate::policy::remove_request_if_mine(&p, &result.id);
    }
    Ok(())
}

/// 이 결과가 「지금 대기 중인 그 요청」의 것인가 (순수 — 테스트용).
/// 대기 요청이 없으면 상대는 이미 떠난 뒤다. **다른 id** 면 남의 요청이므로 절대 건드리지 않는다.
pub(super) fn owns_pending(pending_id: Option<&str>, result_id: &str) -> bool {
    pending_id == Some(result_id)
}

/// 두 요청이 내용까지 같은가 — 직렬화한 값으로 비교한다(필드가 늘어도 빠지지 않게).
pub(crate) fn same_request(a: &PaymentRequest, b: &PaymentRequest) -> bool {
    matches!((serde_json::to_value(a), serde_json::to_value(b)), (Ok(x), Ok(y)) if x == y)
}

pub(super) fn changed_message() -> String {
    ts!(
        "승인하는 사이 결제 요청 내용이 바뀌었습니다. 아무것도 결제하지 않았습니다 — 다시 확인해 주십시오.",
        "The payment request changed while you were approving. Nothing was paid — check it again."
    )
    .into()
}

/// MCP 서버(=AI 클라이언트)의 생존 하트비트. MCP가 살아있는 동안 주기적으로 쓴다.
#[derive(Deserialize)]
pub(super) struct McpAlive {
    pub(super) ts: u64,
    #[serde(default)]
    pub(super) client: String,
}

/// 프론트로 주는 AI 연결 상태 — 메인 화면 "연결됨" 배지용.
#[derive(Serialize)]
pub(crate) struct AgentStatus {
    pub(super) connected: bool,
    /// 연결한 클라이언트 이름(예: "claude-code"). 모르면 빈 문자열.
    pub(super) client: String,
}

pub(super) fn mcp_alive_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("mcp_alive.json"))
}
