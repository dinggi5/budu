// 결제 요청 IPC — MCP가 결제를 "요청"하고 GUI 승인을 기다린다.
//
// 비번은 절대 여기로 들어오지 않는다. MCP는 ~/.budu에 요청 파일만 쓰고, 실제 서명·전송은
// GUI 앱(src-tauri)이 한다. 흐름:
//   write_x402_request() → GUI가 팝업으로 사람 승인 → GUI가 결과 파일 작성 → await_result()가 읽어 반환.
//
// single-flight: 한 번에 대기 요청 1건. 앱이 안 켜져 있으면(하트비트 신선도) 즉시 안내.

use crate::wallet::budu_dir;
use crate::{tf, ts};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod files;
mod heartbeat;
mod request;
pub use files::*;
pub use heartbeat::*;
pub use request::*;

/// GUI가 살아있다고 볼 하트비트 최대 나이(초). 이보다 오래되면 앱이 꺼진 것으로 본다.
const ALIVE_SECS: u64 = 10;
/// 사용자 승인 대기 최대 시간(초). GUI 팝업 카운트다운과 일치(5분).
pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(300);

/// 🔴 **승인 대기가 끝났는데 GUI 가 아직 전송 중일 때 더 기다리는 상한**.
///
/// GUI 의 전송은 이제 단계마다 상한이 있다(채우기 30 + 제출 30 + 되묻기 10 + 재제출 30 ≈ 100초,
/// 여기에 비번 복호화·자율 경로의 잔액 조회 몇 초). 그 합을 덮는 값이다. 이걸 넘기면 「모른다」로 답한다 —
/// 「응답 없음」이 아니다(사람은 이미 승인했고 돈이 나가는 중일 수 있다).
pub const LATE_SEND_WAIT: Duration = Duration::from_secs(150);

/// 에이전트가 보내는 결제 요청. 비밀은 없다(비번은 GUI에서만).
#[derive(Serialize, Deserialize, Clone)]
pub struct PaymentRequest {
    pub id: String,
    pub token: String,
    pub to: String,
    pub amount: String,
    pub memo: String,
    pub created: u64,
    /// 요청 종류 — 지금은 "x402" 하나다.
    pub kind: String,
    /// x402일 때 결제 대상 리소스 URL (사용자가 팝업에서 본다). transfer면 빈 문자열.
    #[serde(default)]
    pub resource: String,
    /// 요청 생성 시점의 활성 체인 ID — GUI가 승인 시 현재 체인과 다르면 거부한다.
    #[serde(default)]
    pub chain_id: u64,
    /// 요청 생성 시점의 **활성 계정** — 파생 인덱스 + 주소. GUI 가 승인 시 지금 계정과
    /// 대조해 다르면 거부하고, 같으면 승인 작업 전체를 이 계정으로 고정한다(chain_id 와 같은 처방).
    #[serde(default)]
    pub account: u32,
    #[serde(default)]
    pub from: String,
    /// **임대를 갱신하는 요청인가**. 새 MCP 는 기다리는 동안 요청 파일의 수정 시각을
    /// 주기적으로 갱신한다 — 멈추면(프로세스가 SIGKILL 로 죽어 `CancelOnDrop` 도 못 돈 경우) GUI 는
    /// `REQUEST_LEASE_SECS` 뒤부터 그 요청을 보여주지도 승인하지도 않는다. 옛 MCP 의 요청엔 이 필드가
    /// 없다(false) → 예전 규칙(5분+유예) 그대로다.
    #[serde(default)]
    pub lease: bool,
    /// x402 솔라나 결제 조건 — GUI 가 이 값으로 트랜잭션을 조립하고, 요청의 `to`·`amount` 와 다시 대조한다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub svm: Option<crate::policy::SvmTerms>,
    /// 작업 이름표 — AI 가 준 `job` 을 `policy::clip_job` 으로 정리한 값. 승인 창이 보여 주고, 사람이 그 작업에
    /// 예산을 열면 같은 이름표의 다음 결제가 그 예산 안에서 비번 없이 나간다. 빈 값 = 작업 없음(칸째 안 쓴다).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub job: String,
    /// 외부 응답 본문(또는 교차 출처 리다이렉트)에서 추출된 다른 출처 URL·주소 연쇄 결제의 원인 출처.
    /// 빈 값 = 일반 요청(칸째 안 쓴다). 에이전트 서명에 포함돼 요청 파일 변조로 지울 수 없다.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tainted_from: String,
    /// 1.4.2+ MCP 가 출처 추적 검사를 거쳤음을 나타내는 서명된 플래그(구버전 요청과 구분).
    #[serde(default)]
    pub taint_checked: bool,
    /// 1.5.3+ 비즈니스 기밀 메타데이터(선박명·B/L·인보이스 등). GUI 가 해시·X25519 암호화 후 온체인에 기록.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub biz_meta: String,
    /// 이 AI 의 에이전트 키 서명(위 칸 전부, `agent_shared::request_message`). 키가 없으면 칸째 안 쓴다 —
    /// GUI 는 «키 없는 연결» 로 보고 늘 사람에게 묻는다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<crate::agent_shared::AgentSig>,
}

impl PaymentRequest {
    /// 서명하는 칸 — GUI 의 `ipc::PaymentRequest::agent_fields` 와 같은 순서·같은 값이어야 한다.
    pub fn agent_fields(&self) -> crate::agent_shared::ReqFields<'_> {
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

/// GUI가 쓰는 처리 결과.
#[derive(Deserialize)]
pub struct PaymentResult {
    pub id: String,
    pub status: String,
    pub tx_hash: String,
    pub detail: String,
    /// x402 승인일 때 GUI 가 부분 서명해 돌려준 트랜잭션. 그 밖엔 None.
    #[serde(default)]
    pub x402: Option<crate::policy::SvmSigned>,
    /// 구버전(≤1.4.0) GUI 호환용 읽기 전용 필드 — 판매자 헤더로는 보내지 않고 영수증 id 추출에만 폴백으로 쓴다.
    #[serde(default)]
    pub mandate: Option<crate::agent_shared::SignedNote>,
    /// 이 결제를 덮은 위임장 id — 새 GUI(1.4.1+)가 원문 대신 id 만 내려준다.
    #[serde(default)]
    pub mandate_id: Option<String>,
}

impl PaymentResult {
    /// 로컬 조달 영수증에 기록할 위임장 id (`mandate_id` 우선, 구버전 GUI 응답은 `mandate`에서 추출).
    pub fn resolved_mandate_id(&self) -> String {
        if let Some(id) = self.mandate_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return id.to_string();
        }
        self.mandate
            .as_ref()
            .and_then(crate::agent_shared::parse_mandate)
            .map(|m| m.id)
            .unwrap_or_default()
    }

    /// GUI 의 결제 시도 기록에서 결과를 되살린다 — 요청을 거둔 뒤라 결과 파일이 안 온 경우.
    fn from_record(r: crate::policy::AttemptRecord) -> Self {
        PaymentResult {
            id: r.id,
            status: r.status,
            tx_hash: r.tx_hash,
            detail: r.detail,
            x402: r.x402.and_then(|v| serde_json::from_value(v).ok()),
            mandate: r.mandate.and_then(|v| serde_json::from_value(v).ok()),
            mandate_id: r.mandate_id,
        }
    }

    /// 승인 대기도, 늦은 전송 대기도 끝났는데 GUI 가 아직 처리 중일 때의 결과 — **불명**.
    fn still_sending(id: &str, rec: Option<crate::policy::AttemptRecord>) -> Self {
        PaymentResult {
            id: id.to_string(),
            status: "unknown".into(),
            tx_hash: rec.map(|r| r.tx_hash).unwrap_or_default(),
            detail: ts!(
                "사용자가 승인해서 지갑이 결제를 처리하는 중이었는데, 끝나는 걸 기다리지 못했어요. 나갔을 수 있으니 다시 요청하기 전에 사용자에게 알리고 지갑 내역을 확인하세요.",
                "The user approved and the wallet was still processing the payment when this call stopped waiting. It may have gone through — tell the user and check the wallet history before asking again."
            )
            .into(),
            x402: None,
            mandate: None,
            mandate_id: None,
        }
    }
}

#[derive(Deserialize)]
struct Heartbeat {
    ts: u64,
    /// **승인 창을 실제로 띄울 수 있나**. GUI 의 러스트 스레드는 프로세스가 살아 있는
    /// 한 하트비트를 찍으므로, WebView 만 죽으면 「살아 있다」고 말하면서 창은 안 뜬다.
    /// 그쪽이 창을 여러 번 깨워 보고도 안 되면 이 값을 false 로 내린다 → 즉시 정직하게 거절한다.
    /// 없으면 true (이 필드가 없던 옛 앱과의 호환 — 예전과 똑같이 동작).
    #[serde(default = "ui_ok_default")]
    ui_ok: bool,
    /// **앱이 처리할 수 있는 결제 방식**. 새 방식을 옛 앱에 보내지 않으려고 본다 —
    /// 옛 앱은 모르는 kind 를 **평범한 송금으로 처리**했다(돈은 나가고 결제는 성립하지 않는다).
    /// 필드가 없으면 그 시절 앱이므로 송금·x402 서명 둘만 할 수 있는 것으로 본다.
    #[serde(default = "kinds_default")]
    kinds: Vec<String>,
}

fn ui_ok_default() -> bool {
    true
}

fn kinds_default() -> Vec<String> {
    crate::policy::kinds_legacy()
}

/// 이미 대기 중인 요청이 있는지 (single-flight 가드).
pub fn has_pending() -> bool {
    request_path().map(|p| p.exists()).unwrap_or(false)
}

/// 새 요청 id — 유닉스 나노초. 로컬 single-flight 환경엔 충분히 고유하다.
pub fn new_id() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
        .to_string()
}

/// 요청 파일에 각인된 결제 식별 정보 — 후속 캐시·영수증·정산 기록이 정확히 같은 계정을 가리키게 돌려준다.
#[derive(Debug)]
pub struct WrittenRequest {
    pub id: String,
    pub account: crate::wallet::Account,
    pub agent_pubkey: Option<String>,
}

/// x402 솔라나 결제 요청을 파일에 쓴다 (kind=`x402-svm`, USDC 고정).
/// amount 는 십진 USDC 문자열(승인 창 표시), resource 는 결제 대상 URL, terms 는 GUI 가 조립할 결제 조건.
/// single-flight 슬롯을 잡은 뒤 판매자 1분 빈도 한도를 한 번 더 확인해 동시 호출 경합을 닫는다.
#[allow(clippy::too_many_arguments)]
pub fn write_x402_request(
    to: &str,
    amount: &str,
    memo: &str,
    resource: &str,
    picked_chain: u64,
    terms: crate::policy::SvmTerms,
    job: &str,
    tainted_from: &str,
    biz_meta: &str,
) -> Result<WrittenRequest, String> {
    write_request(
        "USDC",
        to,
        amount,
        memo,
        crate::policy::KIND_X402,
        resource,
        Some(picked_chain),
        Some(terms),
        job,
        tainted_from,
        biz_meta,
    )
}

/// 결과를 timeout까지 폴링한다. 오면 Some(소비 후 파일 정리), 끝내 아무것도 안 나갔으면 None.
pub async fn await_result(id: &str, timeout: Duration) -> (Option<PaymentResult>, bool) {
    await_result_expected(id, None, 0, timeout).await
}

/// 기대한 `kind`·`chain_id` 까지 대조하며 승인 결과를 기다린다.
pub async fn await_result_expected(
    id: &str,
    expected_kind: Option<&str>,
    expected_chain: u64,
    timeout: Duration,
) -> (Option<PaymentResult>, bool) {
    let dir = budu_dir().unwrap_or_default();
    let gone = std::sync::atomic::AtomicBool::new(false);
    let r = await_result_in_checked(
        &dir,
        id,
        expected_kind,
        expected_chain,
        timeout,
        LATE_SEND_WAIT,
        &|| !app_alive(),
        APP_GONE_GRACE,
        &gone,
    )
    .await;
    (r, gone.load(std::sync::atomic::Ordering::Relaxed))
}

/// 대기 중에 이 프로세스가 사라지면 내 요청을 거둔다.
///
/// AI 클라이언트(Claude 등)가 승인 대기 중에 죽으면 stdin 이 닫혀 MCP 서버도 따라 죽는다
///. 그때 요청 파일을 그냥 두면 **기다리는 사람이 아무도 없는 승인 창**이
/// 최대 6분(GUI `is_stale` 의 5분 + 유예 60초) 화면에 남는다. 사용자가 그걸 승인하면 돈은 나가는데
/// 결과를 받을 상대가 없고, 다시 켠 AI 는 「아까 결제가 실패했다」고 알고 있어 한 번 더 요청한다
/// → 이중 결제. 요청을 거두면 승인 창이 곧바로 닫히고(GUI 의 `live_request()`
/// 가 파일에서 파생된다) 아무 일도 안 난다.
///
/// 시간 초과 때 `await_result` 가 하는 것과 **같은 함수**를 부른다 — `cancel_request_at` 은 파일 안의 id 가
/// 내 것일 때만 지우므로 남의 요청은 건드리지 않는다.
///
/// **거두기가 못 하는 일과, 그래도 안전한 이유**:
/// GUI 가 이미 `begin_approval` 을 지나 서명·전송 중이면 이 삭제는 그 결제를 멈추지 못한다 —
/// 돈은 나가고 GUI 의 `resolve_request` 는 요청이 사라진 걸 보고 결과를 조용히 버린다(죽은
/// 클라이언트는 어느 쪽이든 결과를 못 받는다). 문제는 그 사이 슬롯이 비어 **새 요청 B 가
/// 생길 수 있다**는 것이었다(전송은 RPC 가 느리면 30초까지).
/// GUI 의 `begin_approval` 이 **진행 중인 승인이 있으면 두 번째 승인을 거절**하므로(ipc/mod.rs),
/// B 는 A 가 끝날 때까지 자율로도 수동으로도 시작되지 않는다.
///
/// ⚠️ 닫히는 것은 **겹치는 창**뿐이다. A 가 끝난 **뒤** 다시 켜진 AI 가 같은 결제를 또
/// 요청하면(순차 재시도) 그건 한도·신뢰 주소·승인 창이 막는 몫이고, 이 가드와 무관하다.
///
/// SIGKILL 로 이 프로세스가 죽으면 Drop 은 안 돈다 — 그건 원래도 그랬고 막을 방법이 없다.
/// 그렇게 남은 고아 요청은 `has_pending()` 이 **존재만** 보므로 그 뒤 모든 결제를 막는데,
/// 이제 **GUI 의 감시 스레드가 승인 창 시간(5분+유예)을 넘긴 요청 파일을 지운다**
/// (`src-tauri/src/ipc/watchdog.rs`). `is_stale` 은 보여줄지 말지를 거르기만 한다.
struct CancelOnDrop<'a> {
    id: &'a str,
    /// 거둘 요청 파일. 경로를 들고 있어야 테스트가 임시 폴더로 이 가드를 그대로 시험할 수
    /// 있다(`cancel_request_at` 과 같은 이음매). 실제 경로는 `await_result` 가 넘긴다.
    path: &'a Path,
    /// 정상 종료(결과 수신·시간 초과)면 내려서 Drop 이 아무것도 안 하게 한다.
    armed: bool,
}

impl Drop for CancelOnDrop<'_> {
    fn drop(&mut self) {
        if self.armed {
            cancel_request_at(self.path, self.id);
        }
    }
}

#[cfg(test)]
mod tests;
