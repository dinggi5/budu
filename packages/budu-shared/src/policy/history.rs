// history 파일 항목 — GUI 가 쓰고 MCP 가 읽는 내역 형식과 그 읽기. `policy` 의 하위 모듈.

use super::*;

// ── history 파일 항목 ───────────────────────────────────────────────────────────────────────────

/// 송금 시도 1건의 기록(감사 로그) — GUI 가 history 파일에 쓰고 MCP 가 그대로 읽는다.
/// 성공/차단/실패를 모두 남긴다. 필드를 더할 땐 `#[serde(default)]` 를 붙여 옛 기록이 계속 읽히게 한다.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct HistoryEntry {
    /// 유닉스 초.
    pub ts: u64,
    /// "ETH" | "USDC".
    pub token: String,
    /// 받는 주소 (시도 당시 입력값).
    pub to: String,
    /// 금액 (십진수 문자열).
    pub amount: String,
    /// "sent" | "blocked" | "failed" | "signed"(x402 서명·정산 대기) | "settled"(x402 정산됨) | "settle_failed"
    /// | "unknown"
    /// | "received"
    /// | "expired"
    /// | "reverted".
    pub status: String,
    /// sent·unknown=tx 해시, blocked/failed=사유, signed=인가 nonce(정산 매칭용).
    pub detail: String,
    /// x402 정산 tx 해시(페이실리테이터가 온체인 제출). 정산 전엔 빈 문자열.
    #[serde(default)]
    pub settle_tx: String,
    /// 기록마다 고유한 번호. 보관 파일의 겹침 검사가 「모든 필드가 같은 두 기록」(같은 초·금액·사유)을
    /// 하나로 보고 진짜 기록을 건너뛰던 틈을 닫는다. 옛 기록은 빈 값.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// 보낸 계정의 주소 = 이 기록의 주인. 파일 이름은 체인·계정 **번호**로만
    /// 갈려서, 지갑 파일을 지우고 다른 시드를 가져오면 새 계정 0 이 옛 지갑의 기록을 제 것처럼 읽었다.
    /// 파일 형식(배열)은 그대로 두고 **기록마다** 싣는다 — 옛 MCP 는 모르는 필드를 무시하고 계속 읽는다.
    /// 읽는 쪽은 주인이 다른 기록을 뺀다(`read_sent_history`). 옛 기록은 빈 값 = 주인을 모름 → 보여 준다.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    /// 체인에서 확정했는가 — GUI 가 영수증(sent·unknown)이나 `authorizationState`(signed)로 확인했다.
    /// 확인한 기록은 다시 묻지 않는다. 옛 기록·아직 못 본 기록은 false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checked: bool,
    /// 이 결제가 한도를 예약한 날(UTC 일 번호). 체인 확인이 「안 나갔다」로 확정해 환불할 때
    /// **이 날에만** 돌려준다 — 기록 시각으로 추정하면 자정 전에 예약한 송금이 늦게 기록됐을 때
    /// 다음 날 사용액을 깎아 한도를 더 쓰게 된다. 0 = 모름(옛 기록·예약 없는 기록) → 기록 시각 추정으로 물러선다.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub reserved_day: u64,
    /// x402 결제 대상 URL — 내역에서 «무엇을 샀나» 를 보이고, GUI 의 상시 안전장치(같은 대상 반복 · 판매자 출처별 받는 주소)가
    /// 근거로 읽는다. AI 쪽(MCP)이 적은 값이라 **권한을 주는 판정에는 안 쓴다**. 다만 이 값이 같을 때만 멈추는 검사가 있어,
    /// 값을 바꾸면 그 검사는 지나간다(`docs/SECURITY.md` «남아 있는 한계» 5).
    /// 길이는 `clip_resource` 로 자른다. 옛 기록·송금 기록은 빈 값.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub resource: String,
    /// 작업 이름표 — AI 가 `x402_fetch(job=…)` 로 붙인 값(`clip_job` 으로 정리). 같은 값끼리 내역에서 묶이고
    /// 영수증 CSV 가 작업 단위로 나간다. **이름표일 뿐 권한이 아니다** — 예산은 사람이 승인 창에서만 연다(`job/mod.rs`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub job: String,
    /// 서명한 트랜잭션의 마지막 유효 블록 높이. 이 높이가 확정(finalized)된 뒤에도 체인에
    /// 우리 서명이 없으면 그 서명은 **영원히 못 들어간다** → 「expired」 로 닫고 한도를 한 번 돌려준다. 0 = 모름(옛 기록) → 확인 안 함.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub valid_until: u64,
    /// 블록해시를 받은 slot — 정산 확정이 서명 목록을 어디까지 볼지 정하는 기준(이 컴퓨터 시계는 틀릴 수 있다).
    /// 0 = 모름 → 목록을 끝까지 본 경우에만 만료를 말한다.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub sign_slot: u64,
    /// 돈은 나갔거나 나갔을 수 있는데 **응답 내용을 끝까지 못 받았다** — MCP 가 정산 기록에 실어 보낸다.
    /// 화면은 「내용 못 받음 · 판매자에게 tx 로 문의」 를 붙인다(같은 결제를 다시 내면 또 나간다).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undelivered: bool,
    /// MCP 가 정산된 응답의 **내용을 끝까지 받았다**고 알렸다. 작업 예산의 «같은 결제 10분» 예외는
    /// 이 긍정 신호가 있을 때만 연다 — «내용 못 받음 표시가 없다» 로 판정하면, 체인 확인이 먼저 정산을 적은 뒤 늦게 온 표시가
    /// 버려지거나 MCP 가 본문을 읽다 죽어 아무것도 못 적은 결제도 «받음» 으로 읽혔다. 옛 기록·모름은 false(= 사람에게).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub delivered: bool,
    /// 체인 확인이 「안 나감」(expired·reverted)으로 닫았고 **한도·예산을 아직 돌려주지 않았다**. 결말과 같은 쓰기에 실어,
    /// 적은 뒤 돌려주기 전에 앱이 죽어도 다음 확인 때 마저 돌려준다(돌려주기는 기록 키로 한 번만이라 다시 해도 안전하다).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refund_due: bool,
    /// 요청한 에이전트(등록된 키로 서명이 맞은 경우의 이름 — `agent_shared::AGENTS`). 빈 값 = 키 없는 연결·모름.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub agent: String,
    /// 이 결제를 덮은 위임장 id. 위임장 사용액은 이 칸으로 센다.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mandate: String,
    /// 조달 영수증(에이전트 키 서명) — 사이드카가 내용을 다 받은 뒤 정산 기록에 실어 보낸 것.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<crate::agent_shared::SignedNote>,
    /// X25519 암호화 비즈니스 메타데이터(암호문 base64url — 평문 아님).
    /// 온체인 인라인 상한을 넘거나 판매자 메모가 우선한 경우 검증 링크 번들(`b`)에 싣기 위해 보관한다.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub biz_cipher: String,
}

/// 작업 이름표 최대 길이(글자) — 승인 창·메뉴바 한 줄에 들어갈 만큼.
pub const MAX_JOB_CHARS: usize = 80;

/// 작업 이름표 정리. 제어·방향·서식·사설 영역 문자를 버리고(사람이 본 이름 ≠ 비교하는 바이트가 되지 않게)
/// 공백을 하나로 접고 `MAX_JOB_CHARS` 에서 자른다. 빈 값 = 작업 없음.
pub fn clip_job(s: &str) -> String {
    let clean: String = s
        .chars()
        .filter(|c| {
            !(c.is_control()
                || matches!(
                    c,
                    '\u{00AD}'
                        | '\u{061C}'
                        | '\u{180E}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2060}'..='\u{206F}'
                        | '\u{FEFF}'
                        | '\u{FFF9}'..='\u{FFFB}'
                        | '\u{E0000}'..='\u{E007F}'
                        | '\u{E000}'..='\u{F8FF}'
                ))
        })
        .collect();
    let folded = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    folded.chars().take(MAX_JOB_CHARS).collect()
}

/// 외부 응답 출처(`tainted_from`) 최대 길이(글자).
pub const MAX_TAINT_CHARS: usize = 256;

/// 외부 응답 출처(`tainted_from`) 정리 — 제어·방향·서식 문자를 버리고 공백을 정리해 상한에서 자른다.
pub fn clip_tainted_from(s: &str) -> String {
    let clean: String = s
        .chars()
        .filter(|c| {
            !(c.is_control()
                || matches!(
                    c,
                    '\u{00AD}'
                        | '\u{061C}'
                        | '\u{180E}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2060}'..='\u{206F}'
                        | '\u{FEFF}'
                        | '\u{FFF9}'..='\u{FFFB}'
                        | '\u{E0000}'..='\u{E007F}'
                        | '\u{E000}'..='\u{F8FF}'
                ))
        })
        .collect();
    clean.trim().chars().take(MAX_TAINT_CHARS).collect()
}

/// 내역에 담는 결제 대상 URL 의 최대 길이(바이트) — 넘치면 문자 경계에서 자르고 `…` 를 붙인다.
pub const MAX_HISTORY_RESOURCE: usize = 300;

/// 내역용 URL 자르기. 제어 문자는 버린다(화면·CSV 를 깨지 않게).
pub fn clip_resource(s: &str) -> String {
    let clean: String = s.trim().chars().filter(|c| !c.is_control()).collect();
    if clean.len() <= MAX_HISTORY_RESOURCE {
        return clean;
    }
    let mut end = MAX_HISTORY_RESOURCE;
    while !clean.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &clean[..end])
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

/// 이 기록이 `owner` 의 것으로 보이는가 — 주인이 적혀 있으면 주소 대조, 없으면(옛 기록) 참.
/// 🔴 대조는 **정확히**(공백만 무시) — 솔라나 주소(base58)는 대소문자가 다르면 다른 주소다.
pub fn history_owned_by(e: &HistoryEntry, owner: &str) -> bool {
    e.from.is_empty() || owner.is_empty() || e.from.trim() == owner.trim()
}

/// history 파일이 품는 최신 기록 수 — 넘치면 오래된 것부터 **보관 파일로 옮긴다**.
/// 본 파일을 이 크기로 묶어 두는 이유 = 송금마다 통째로 읽고 쓰는 파일이라(정산 반영도 1초마다 읽는다).
pub const HISTORY_HOT_CAP: usize = 200;

/// history 파일 옆의 보관 파일 — `history-101-a1.json` → `history-101-a1.archive.jsonl`.
/// 한 줄에 한 건, **오래된 것부터** 덧붙인다(덧붙이기라 몇만 건이 쌓여도 송금 한 번에 드는 쓰기는 한 줄).
/// 옛 빌드(0.4.2 이하의 MCP·CLI)는 이 파일을 모른다 — 본 파일 형식이 그대로라 최신 200건은 계속 읽는다.
pub fn history_archive_path(hot: &Path) -> PathBuf {
    hot.with_extension("archive.jsonl")
}

/// 보관 파일에서 `keep` 을 통과한 기록을 **최신부터** `n` 건까지만 — 뒤 줄부터 풀고 채우면 멈춘다.
/// 거름이 있으면(이 AI 의 결제만) 몇만 줄짜리 보관 파일을 부를 때마다 통째로 파싱하지 않게. 못 읽는 줄은 건너뛴다.
///
/// 🔴 **바이트로 읽는다** — 덧붙이다 끊겨 한글이 잘린 줄이 하나라도 있으면 `read_to_string` 이 통째로 실패해 보관된
/// 기록 **전부**가 GUI·MCP·CLI 에서 사라져 보였다. 잘린 줄만 걸러진다.
pub fn read_history_archive_newest(path: &Path, n: usize, keep: impl Fn(&HistoryEntry) -> bool) -> Vec<HistoryEntry> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let raw = String::from_utf8_lossy(&bytes);
    raw.lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<HistoryEntry>(l).ok())
        .filter(|e| keep(e))
        .take(n)
        .collect()
}

/// 보낸 기록 중 최신 `want` 건(최신순) — 본 파일 다음에 보관 파일. 보관 파일은 본 파일이 모자랄 때만 연다.
/// 본 파일을 못 읽으면 빈 목록(예전과 같다 — 보여 줄 게 없을 뿐 지우지 않는다).
/// `owner` = 지금 계정의 주소 — 주인이 다른 기록(다른 시드의 옛 기록)은 뺀다. 빈 값이면 거르지 않는다.
pub fn read_sent_history(hot: &Path, want: usize, owner: &str) -> Vec<HistoryEntry> {
    read_sent_history_where(hot, want, owner, |_| true)
}

/// `read_sent_history` + 거름(`keep`). 거른 뒤의 건수로 보관 파일을 열지 정한다 — 먼저 자르면 남의 기록이 본 파일을
/// 채워 제 기록이 보관 파일에 있는데도 안 보였다(MCP 의 «이 AI 의 결제만»).
pub fn read_sent_history_where(
    hot: &Path,
    want: usize,
    owner: &str,
    keep: impl Fn(&HistoryEntry) -> bool,
) -> Vec<HistoryEntry> {
    let mut list: Vec<HistoryEntry> = std::fs::read_to_string(hot)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<HistoryEntry>>(&s).ok())
        .unwrap_or_default();
    list.retain(|e| history_owned_by(e, owner) && keep(e));
    if list.len() < want {
        let need = want - list.len();
        list.extend(read_history_archive_newest(&history_archive_path(hot), need, |e| {
            history_owned_by(e, owner) && keep(e)
        }));
    }
    list.truncate(want);
    list
}
