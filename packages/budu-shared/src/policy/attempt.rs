// 요청 파일·결제 시도 기록·요청 임대 — `~/.budu/approvals/` 를 두 크레이트가 같은 규칙으로 읽는다. `policy` 의 하위 모듈.

use super::*;

// ── 요청 파일 거두기 ──────────────────────────────────────────────────────────────────

/// 요청 파일이 `id` 의 것일 때만 지운다 — 돌려주는 값 = 지웠는가.
///
/// 🔴 「읽어서 id 확인 → 지우기」 두 걸음이면, 그 사이 **다른 AI 의 새 요청 B** 가 같은 이름으로 생겼을 때 B 를
/// 지운다(B 의 승인 창이 사라지고 결제가 조용히 막힌다). 그래서 **먼저 떼어 온다**(rename — 원자적). 떼어 온 사본은 누구도 못 바꾸니 거기서 id 를 본다. 남의 것이면
/// 제자리로 돌려놓는다 — `hard_link` 는 그 자리에 새 파일이 이미 생겼으면 실패하므로 남의 새 요청을 덮지 않는다.
/// (그렇게 돌려놓지 못한 요청은 기다리던 쪽이 시간 초과로 「아무것도 안 나감」을 받는다 — 세 요청이 겹쳐야 생긴다.)
/// 요청·결과 슬롯 조작을 프로세스 사이에서 한 줄로 세우는 잠금(flock)을 잡는다.
pub fn lock_payment_ipc(dir: &Path) -> Option<std::fs::File> {
    let lock_path = dir.join(".payment_ipc.lock");
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).truncate(false).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let f = opts.open(lock_path).ok()?;
    f.lock().ok()?;
    Some(f)
}

pub fn remove_request_if_mine(path: &Path, id: &str) -> bool {
    let _ipc_lock = path.parent().and_then(lock_payment_ipc);
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let taken = path.with_file_name(format!(".{name}.taking.{}.{n}", std::process::id()));
    if std::fs::rename(path, &taken).is_err() {
        return false; // 없다(이미 누가 치웠다) — 할 일 없음.
    }
    let mine = std::fs::read_to_string(&taken)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("id").and_then(|i| i.as_str()).map(|i| i == id))
        .unwrap_or(false);
    if !mine {
        // 남의 요청이면 원래 자리로 복원한다 — 복원이 실패하면 파일이 증발하지 않도록 남긴다.
        if std::fs::hard_link(&taken, path).is_ok() {
            let _ = std::fs::remove_file(&taken);
        }
        return false;
    }
    let _ = std::fs::remove_file(&taken);
    true
}

// ── 결제 시도 기록 `~/.budu/approvals/` ─────────────────────────────────────────────
//
// 🔴 **「결과 불명」을 프로세스 밖에 남기는 자리.** 「승인 진행 중」이 GUI 메모리에만 있으면, MCP 가 승인 대기 5분을
// 채웠을 때 — GUI 가 **전송 중**이어도 — 요청을 거두고 「응답 없음」으로 답한다. 돈은 나가고 AI 는 재시도한다 = 이중 결제.
//
// 요청 id 하나에 파일 둘. **파일마다 쓰는 쪽은 하나뿐이다**(두 프로세스가 같은 파일을 고치지 않는다):
//   - `<id>.json`       — GUI 가 쓴다. 승인 처리의 상태(sending → done | failed | unknown)와 결과.
//   - `<id>.proof.json` — 옛 직접 제출 경로의 증거 자리. 부두 MCP 는 쓰지 않는다(GUI 는 디렉터리째 청소만).
//
// 순서 규약(경합을 닫는 것은 이 순서다 — 두 프로세스 사이엔 잠금이 없다):
//   GUI  : 기록을 `sending` 으로 **먼저 쓰고** → 그다음 요청 파일이 아직 있는지 본다 → 있으면 진행.
//   MCP  : 시간 초과면 요청 파일을 **먼저 지우고** → 그다음 기록을 읽는다.
// 그러면 GUI 가 요청을 보고 진행했다면 그 기록은 MCP 가 지우기 전에 쓰였으므로 MCP 가 반드시 본다.
// GUI 가 요청을 못 봤다면 진행하지 않고 기록을 되돌린다(MCP 가 그 사이 `sending` 을 봤다면 곧 사라진다).

/// 결제 시도 기록 디렉터리 이름.
pub const APPROVALS_DIR: &str = "approvals";

/// 기록을 남겨 두는 기간(초). 뒤늦은 증거 제출 창(상대 서버 600초)과 사람이 내역을 보고 따져 볼 시간을
/// 넉넉히 덮는다. 파일은 수백 바이트라 7일치여도 작다.
pub const APPROVAL_KEEP_SECS: u64 = 7 * 24 * 3600;

/// 승인 처리를 시작했다(GUI). 아직 체인으로 나갔는지 모른다 — **이 상태로 멈춰 있으면 「불명」이다**
/// (앱이 전송 중에 죽은 경우).
pub const ATTEMPT_SENDING: &str = "sending";
/// 끝났다 — 서명은 만들어졌다(제출은 MCP·판매자 몫). 결과(`status == "approved"`)가 함께 있다.
pub const ATTEMPT_DONE: &str = "done";
/// 확실히 아무것도 안 나갔다(비번 오류·한도·잠금·체인이 거절). 요청은 살아 있어 다시 승인할 수 있다.
pub const ATTEMPT_FAILED: &str = "failed";
/// 서명한 트랜잭션을 냈는데 **받혔는지 모른다**. GUI 가 직접 제출하던 옛 갈래라 부두의 x402-svm 경로는
/// 이 값을 만들지 않는다 — 읽는 쪽은 옛 기록을 위해 «나갔을 수 있음» 으로 닫힌 채 남긴다.
pub const ATTEMPT_UNKNOWN: &str = "unknown";
/// 자율 승인이 조건(세션 잠김·한도·신뢰 주소 등)에 걸려 **사람에게 넘겼다** — 아무것도 시작하지 않았다.
/// 「실패」가 아니다: 다시 승인해도 되고, 시간 초과면 「아무것도 안 나감」. 이 값을 모르는 옛 MCP 도 `after_timeout` 의 `_` 갈래로 같은 답을 낸다.
pub const ATTEMPT_HANDED: &str = "handed";

/// 요청 id 가 파일 이름으로 써도 되는 모양인가. id 는 MCP 가 만든 나노초 숫자지만 요청 파일은 로컬의
/// 다른 프로세스가 쓴 입력이다 — `../` 같은 값으로 디렉터리 밖을 쓰게 두지 않는다.
pub fn attempt_id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

/// GUI 가 쓰는 기록 경로. id 가 이상하면 None(기록을 안 남긴다 — 그 요청은 GUI 도 처리하지 않는다).
pub fn attempt_path(dir: &Path, id: &str) -> Option<PathBuf> {
    attempt_id_ok(id).then(|| dir.join(APPROVALS_DIR).join(format!("{id}.json")))
}

/// GUI 의 승인 처리 기록 1건 — `PaymentResult`(결과 파일)와 같은 필드를 싣는다. 결과 파일은 **한 칸뿐**이라
/// 요청이 사라지면 GUI 가 결과를 안 쓴다(남의 결과를 덮지 않으려고). 이 기록은 id 마다 따로라
/// 그 제약이 없다 — MCP 는 시간 초과 뒤에도 여기서 결말을 읽는다.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AttemptRecord {
    /// 형식 판. 필드를 더할 땐 `#[serde(default)]` 로 — 판을 올리는 건 뜻이 바뀔 때만.
    pub v: u32,
    pub id: String,
    /// `ATTEMPT_*` 중 하나.
    pub state: String,
    /// 요청의 kind — 지금은 `x402-svm` 하나(서명만 하고 제출은 판매자 쪽).
    pub kind: String,
    pub chain_id: u64,
    pub started: u64,
    pub updated: u64,
    /// 끝난 뒤의 결과 — `PaymentResult` 와 같은 뜻(approved | unknown | failed).
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub tx_hash: String,
    #[serde(default)]
    pub detail: String,
    /// x402 서명 결과(서명 갈래에서만). 크레이트마다 타입이 달라 값 그대로 싣는다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x402: Option<serde_json::Value>,
    /// 구버전(≤1.4.0) 기록 호환용 읽기 전용 필드 — 새 GUI 는 원문 대신 `mandate_id` 만 쓴다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mandate: Option<serde_json::Value>,
    /// 결제를 덮은 위임장 id — MCP 가 로컬 조달 영수증에 id 만 적을 수 있게(원문은 IPC 로 내보내지 않는다).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mandate_id: Option<String>,
}

/// 결제 시도 기록을 읽는다 — **없음과 못 읽음을 가른다**. 없으면 Ok(None), 있는데 못 읽거나
/// 깨졌으면 Err. 둘 다 None 으로 접으면 `sending`·`done` 이던 기록이 깨졌을 때 「기록 없음 = 다시 승인해도 됨」·
/// 「아무것도 안 나감」이 되어 같은 요청이 두 번 나갈 수 있었다. id 가 이상하면(경로를 못 만들면) 없음이다.
pub fn read_attempt_at(dir: &Path, id: &str) -> Result<Option<AttemptRecord>, String> {
    let Some(path) = attempt_path(dir, id) else {
        return Ok(None);
    };
    match std::fs::read_to_string(&path) {
        Ok(t) => {
            let rec: AttemptRecord = serde_json::from_str(&t).map_err(|e| e.to_string())?;
            if rec.id != id {
                return Err("attempt id mismatch".into());
            }
            Ok(Some(rec))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// 이 기록이 있는 id 로 **승인을 다시 시작해도 되는가**(GUI `begin_approval`).
///
/// `failed` 와 기록 없음만 된다. `done`·`unknown` 은 돈이 나갔거나 나갔을 수 있다 — 같은 요청을 한 번 더
/// 승인하면 두 번째 결제다. `sending` 이 남아 있는데 진행 중인 승인이 없다면 **앱이 전송 중에 죽은 것**이라
/// 그것도 「불명」이다.
pub fn attempt_allows_retry(prev: Option<&AttemptRecord>) -> bool {
    match prev {
        None => true,
        Some(r) => r.state == ATTEMPT_FAILED || r.state == ATTEMPT_HANDED,
    }
}

/// MCP 가 승인 대기 시간을 넘긴 뒤(요청 파일을 거둔 **뒤**) 기록을 보고 할 일. (MCP 만 쓴다.)
#[derive(Debug, PartialEq)]
pub enum AfterTimeout {
    /// 승인이 시작된 적 없거나 확실히 실패했다 — 아무것도 안 나갔다 — 「시간 초과」로 끝낸다.
    NothingSent,
    /// GUI 가 아직 처리 중이다 — 조금 더 기다린다.
    StillSending,
    /// 끝났다(done | unknown) — 이 기록의 결과를 결과 파일 대신 쓴다.
    Finished,
}

pub fn after_timeout(rec: Option<&AttemptRecord>) -> AfterTimeout {
    match rec.map(|r| r.state.as_str()) {
        None | Some(ATTEMPT_FAILED) | Some(ATTEMPT_HANDED) => AfterTimeout::NothingSent,
        Some(ATTEMPT_DONE) | Some(ATTEMPT_UNKNOWN) => AfterTimeout::Finished,
        // `sending` 뿐 아니라 알 수 없는 상태도 «아무것도 안 나감»으로 단정하지 않는다(지연 대기 후 unknown 처리).
        Some(ATTEMPT_SENDING) | Some(_) => AfterTimeout::StillSending,
    }
}

// ── 요청 임대 ──────────────────────────────────────────────────────────
//
// MCP 가 승인을 기다리다 **SIGKILL 로 죽으면** `CancelOnDrop` 이 못 돌아 요청 파일이 남고, GUI 는 그걸
// 5분+유예 동안 「살아 있는 요청」으로 보여줬다. 사람이 승인하면 돈은 나가는데 결과를 받을 상대가 없고,
// 다시 켠 AI 는 「아까 실패했다」고 알고 또 요청한다. 이제 기다리는 쪽이 요청 파일의 수정 시각을 주기적으로
// 갱신하고(임대), GUI 는 임대가 끊긴 요청을 보여주지도 승인하지도 않는다. 파일은 지우지 않는다 — 노트북이
// 잠들었다 깨어난 직후처럼 **잠깐** 끊긴 임대는 MCP 가 다시 갱신하면 되살아나야 한다.

/// 기다리는 쪽(MCP)이 요청 파일 수정 시각을 갱신하는 주기(초). (MCP 만 쓴다.)
pub const LEASE_TOUCH_SECS: u64 = 3;
/// 이만큼 갱신이 없으면 기다리는 쪽이 없다고 본다(초). 갱신 주기의 열 배 — 한두 번 밀린 것과 가른다.
pub const REQUEST_LEASE_SECS: u64 = 30;

/// 이 요청의 임대가 끊겼나. `leased` = 요청이 임대를 약속했나(옛 MCP 는 false → 늘 false),
/// `age` = 요청 파일 수정 시각으로부터 지난 초(못 읽으면 None → 끊겼다고 단정하지 않는다).
pub fn lease_lapsed(leased: bool, age: Option<u64>) -> bool {
    leased && age.is_some_and(|a| a > REQUEST_LEASE_SECS)
}

/// 이 기록 파일을 지워도 되는가(GUI 감시 스레드의 청소). 수정 시각 기준.
pub fn attempt_prunable(age_secs: u64) -> bool {
    age_secs > APPROVAL_KEEP_SECS
}
