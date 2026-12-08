// ~/.budu 파일을 읽는 **규칙의 정본** — GUI(src-tauri)와 MCP(budu-mcp)가 이 모듈 하나를 같이 쓴다.
// 두 크레이트가 같은 파일을 다르게 읽지 않도록 아래를 여기 모은다:
//   - settings.json → 어느 체인인가 (chain.rs 의 단독 읽기 vs settings/mod.rs 의 Settings 파싱, + MCP 사본)
//   - settings.json → 사용자 지정 RPC (app 은 Settings 전체 파싱, MCP 는 rpc_url 단독 읽기)
//   - history 파일의 항목 형식 HistoryEntry (app 이 쓰고 MCP 가 읽는다 — 어긋나면 AI 가 내역을 못 본다)
//   - AI·화면으로 나가는 문자열의 URL 가리기 redact_urls (키 유출 방지 — 두 벌이면 한쪽만 구멍 난다)
//   - ~/.budu 디렉터리 이름
//   - wallet.enc   → 계정 목록·활성 계정 정규화 (app EncryptedWallet vs MCP EncMeta)
//   - 체인별·계정별 데이터 파일 이름 (chain_file · account_file_name, 양쪽 사본)
//   - 「지갑이 이미 있는가」 (설정·체인·언어 기본값이 전부 이 질문으로 신규/기존을 가른다)
//
// 여기 두는 것의 조건: **IO 판정과 순수 규칙만.** i18n 매크로(`ts!`/`tf!`)·체인 상수 묶음(ChainConfig —
// 공식 RPC 주소 포함)·에러 문구는 각 크레이트가 계속 따로 가진다 — 이 모듈은 앱·MCP 어느 쪽의 모듈도 참조하지
// 않는다(의존은 std + serde + serde_json 만).
//
// 하위 모듈(`policy/`): history(내역 항목 형식·읽기) · attempt(요청 파일·결제 시도 기록·임대) · format(금액·URL 가리기·사유 코드) · x402(결제 방식·절약 기록) · tests.
// 바깥에서는 전부 `policy::이름` 으로 부른다(`pub use`).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod history;
pub use history::*;

mod attempt;
pub use attempt::*;

mod format;
pub use format::*;

mod x402;
pub use x402::*;

// ── 체인 ID 정본 ────────────────────────────────────────────────────────────────────────────
// 두 크레이트의 ChainConfig 상수가 이 값을 쓴다. 폴백 판정(아래 chain_id_for)이 데브넷/메인넷을 가리킨다.

/// 솔라나 데브넷 — 기본 클러스터. 데이터 파일이 접미사 없이 저장되는 「원본」 클러스터.
///
/// 솔라나엔 EVM 같은 체인 ID 가 없다. settings.json·데이터 파일 이름·IPC 의 `chain_id` 칸은 원본 구조를 그대로 쓰고,
/// 값은 솔라나 토큰 목록(solana-labs/token-list)이 쓰던 관례 번호를 빌린다: 101 = mainnet-beta, 103 = devnet.
/// 진짜 클러스터 판정은 이 번호가 아니라 RPC 의 `getGenesisHash` 다(budu-shared/solana.rs).
pub const SOLANA_DEVNET_ID: u64 = 103;
/// 솔라나 메인넷(mainnet-beta, 실제 자금).
pub const SOLANA_MAINNET_ID: u64 = 101;
/// 두 크레이트가 아는 클러스터 전부 — settings.json 의 chain_id 가 이 밖이면 크레이트가 데브넷으로 접는다.
/// 추가하면 여기와 양쪽 ChainConfig 탐색에 같이 넣는다(각 크레이트 테스트가 짝을 검사한다).
pub const SUPPORTED_CHAIN_IDS: [u64; 2] = [SOLANA_DEVNET_ID, SOLANA_MAINNET_ID];
/// 못 읽은·깨진·모르는 설정이 접히는 곳. 실돈 클러스터로 접지 않는다.
pub const FALLBACK_CHAIN_ID: u64 = SOLANA_DEVNET_ID;
/// 진짜 신규 설치(지갑도 설정도 없음)의 기본 = 메인넷. 내려받는 사람은 쓰려고 받는다.
/// 기존 사용자는 옮기지 않는다 — 설정 파일이 있으면 그 값, 파일 없이 지갑만 있으면 `FALLBACK_CHAIN_ID`(데브넷).
/// GUI 는 첫 실행에 이 값을 settings.json 에 박아 둔다(지갑을 만든 뒤 「파일 없음 + 지갑 있음」 갈래로 넘어가지 않게).
pub const NEW_INSTALL_CHAIN_ID: u64 = SOLANA_MAINNET_ID;

// ── ~/.budu ────────────────────────────────────────────────────────────────────────────────

/// 홈 아래 데이터 디렉터리 이름. 두 크레이트의 `budu_dir()` 이 홈을 각자 구해(dirs 크레이트 + i18n 에러
/// 문구) 여기에 붙인다 — 이름이 갈리면 GUI 가 만든 지갑을 MCP 가 못 찾는다.
pub const BUDU_DIR_NAME: &str = ".budu";

/// 🔴 시작 가드 — 데이터 폴더가 `.jigap` 이면 **컴파일 자체가 안 된다**.
/// `~/.jigap` 은 개발 맥에 함께 있는 다른 지갑 앱의 실제 메인넷 지갑 폴더다. 같은 폴더·잠금 파일·승인 요청 폴더를
/// 쓰면 그 지갑을 건드린다. 사람이 규칙을 기억하는 데 기대지 않고 빌드가 막는다.
const FORBIDDEN_DIR_NAME: &str = ".jigap";
const fn same_bytes(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}
const _: () = assert!(
    !same_bytes(BUDU_DIR_NAME, FORBIDDEN_DIR_NAME),
    "데이터 폴더가 .jigap 이다 — 실제 지갑 폴더를 건드리게 된다"
);

/// 홈 → 데이터 디렉터리 경로.
pub fn budu_dir_in(home: &Path) -> PathBuf {
    home.join(BUDU_DIR_NAME)
}

// ── 지갑 유무 ───────────────────────────────────────────────────────────────────────────────

/// `~/.budu` 에 지갑 파일(wallet.enc)이 이미 있는가. 옛 평문 wallet.json 은 더 읽지 않으니 지갑으로 치지 않는다.
/// settings.json 이 없거나 필드가 비었을 때 「진짜 신규 설치」와 「기존 사용자」를 가르는 질문이고,
/// 체인 기본값(아래)·언어 기본값(i18n::init)·설정 기본값(Settings) 이 전부 같은 답을 봐야 한다.
pub fn wallet_exists_in(dir: &Path) -> bool {
    dir.join("wallet.enc").exists()
}

// ── settings.json → 체인 ────────────────────────────────────────────────────────────────────

/// settings.json 을 읽은 결과의 세 갈래. 「없음」과 「있는데 못 읽음」이 다른 답을 내므로
/// (신규 기본이 메인넷이 된 순간부터) 읽기 실패를 한 덩이로 뭉치면 안 된다.
#[derive(Debug, PartialEq)]
pub enum SettingsFile {
    /// 파일이 없다.
    Missing,
    /// 파일이 있는데 못 읽었다(권한 등) — 깨진 파일과 같이 보수적으로 다룬다.
    Unreadable,
    /// 본문. 해석은 호출자 몫(깨졌을 수도 있다).
    Text(String),
}

impl SettingsFile {
    /// 경로에서 읽어 세 갈래로 나눈다. `NotFound` 만 Missing, 그 외 IO 실패는 전부 Unreadable.
    pub fn read(path: &Path) -> SettingsFile {
        match std::fs::read_to_string(path) {
            Ok(text) => SettingsFile::Text(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => SettingsFile::Missing,
            Err(_) => SettingsFile::Unreadable,
        }
    }
}

/// settings.json 에서 선택된 체인 ID 만 읽는 가벼운 뷰 — **다른 필드는 무시**한다. 한도 필드 하나가
/// 깨진 파일도 chain_id 는 그대로 읽힌다. 돈이 나가는 쪽(서명·송금)이 이 판정을 쓰므로, 화면·설정
/// (Settings 파싱)도 같은 판정을 따라야 한다(「연습용」 라벨에 메인넷 송금).
#[derive(Deserialize)]
struct ChainSel {
    chain_id: u64,
}

/// settings.json 본문 → chain_id. 깨졌거나 필드가 없으면 `FALLBACK_CHAIN_ID`(데브넷).
/// 값은 **정규화하지 않는다**(미지원 id 도 그대로) — 지원 여부는 각 크레이트의 ChainConfig 탐색이
/// 판단한다(미지원 → 데브넷 폴백). 여기서 접으면 화면이 「모르는 체인」을 알릴 수 없다.
pub fn chain_id_in(text: &str) -> u64 {
    serde_json::from_str::<ChainSel>(text)
        .map(|c| c.chain_id)
        .unwrap_or(FALLBACK_CHAIN_ID)
}

/// **사용자가 선택한 체인 ID — 유일한 판정.** 폴백 갈래:
/// - 파일 없음 + **지갑도 없음** = 진짜 신규 → `NEW_INSTALL_CHAIN_ID`
/// - 파일 없음 + 지갑 있음 → `FALLBACK_CHAIN_ID` (신규 기본을 메인넷으로 바꾸는 날에도 기존 지갑을 조용히 실돈 쪽으로 옮기지 않게)
/// - 있는데 못 읽음(권한·홈 못 정함) → `FALLBACK_CHAIN_ID`
/// - 본문 → `chain_id_in` (정상이면 그 값, 깨졌거나 필드가 없으면 `FALLBACK_CHAIN_ID`)
///
/// `wallet_exists` 는 클로저다 — 파일이 없을 때만 묻는다(이 함수는 체인을 쓰는 모든 곳에서 자주 불린다).
pub fn chain_id_for(file: &SettingsFile, wallet_exists: impl FnOnce() -> bool) -> u64 {
    match file {
        SettingsFile::Missing if wallet_exists() => FALLBACK_CHAIN_ID,
        SettingsFile::Missing => NEW_INSTALL_CHAIN_ID,
        SettingsFile::Unreadable => FALLBACK_CHAIN_ID,
        SettingsFile::Text(text) => chain_id_in(text),
    }
}

// ── settings.json → RPC ────────────────────────────────────────────────────────────────────

/// settings.json 본문 → 사용자 지정 RPC(앞뒤 공백 제거). 없거나 비었거나 깨졌으면 빈 값 =
/// 「활성 체인의 공식 RPC 를 따라간다」. ChainSel 과 같은 이유로 **다른 필드는 무시**한다 — 한도
/// 필드 하나가 깨진 파일에서 GUI 는 Settings 파싱에 실패해 공식 RPC 로 접고 MCP 는 이 필드만 읽어
/// 커스텀 RPC 를 쓰던 것이 두 판정의 뿌리였다.
///
/// 🔴 **단, 파일의 `chain_id` 를 못 알아보면 지정 RPC 도 버린다**. 지정 RPC 는 파일이
/// 말하는 체인의 엔드포인트다. chain_id 가 깨졌거나(타입 틀림·null·키 중복) 미지원 값이면 크레이트는
/// 체인을 데브넷으로 접는데, 그 RPC 가 메인넷 것이면 화면·한도는 「연습용」인 채 블록해시·잔액은 메인넷에서 온다.
/// `pick_rpc` 의 `forced_other_chain` 과 같은 이유(딴 체인의 RPC 는 쓰지 않는다). 필드가 **없는** 파일은
/// 기본 체인(데브넷)의 RPC 로 보고 유지 — `chain_id_in` 도 같은 답.
///
/// 🔴 chain_id 는 **`chain_id_in` 과 같은 방식(serde 파생)** 으로 읽는다. `serde_json::Value`
/// 로 읽으면 같은 키가 두 번 있을 때 마지막 값을 조용히 쓰는데 파생은 중복을 거부한다 —
/// `{"chain_id":103,"chain_id":101,"rpc_url":메인넷}` 에서 체인은 데브넷으로 접히고 RPC 만 메인넷이
/// 살아남는 갈림이 생긴다. 파생끼리면 「체인을 못 읽는 파일 = RPC 도 못 읽는 파일」이 구조로 보장된다
/// (`rpc_kept_implies_chain_recognized` 테스트).
///
/// 값 자체는 검사하지 않는다 — http(s) 여부는 저장 경로(set_settings)의 몫이고, 이미 파일에 있는 값은
/// 어느 프로세스든 **같은 값**을 써야 한다.
pub fn rpc_url_in(text: &str) -> String {
    let Ok(sel) = serde_json::from_str::<RpcSel>(text) else {
        return String::new();
    };
    let chain_known = match sel.chain_id {
        None => true, // 필드 없음 — 기본 체인(데브넷)
        Some(id) => SUPPORTED_CHAIN_IDS.contains(&id),
    };
    if chain_known {
        sel.rpc_url.trim().to_string()
    } else {
        String::new()
    }
}

/// `rpc_url_in` 의 뷰 — 다른 필드는 무시하되 **이 두 필드의 형식은 ChainSel 만큼 엄격**하다(중복 키·
/// 타입 틀림·null 이면 파일 전체를 못 읽은 것으로). `chain_id` 가 없는 건 허용(옛 파일)하지만 null 은
/// 아니다 — `Option` 기본 역직렬화는 null 을 None 으로 받으므로 `present_u64` 로 막는다.
#[derive(Deserialize)]
struct RpcSel {
    #[serde(default, deserialize_with = "present_u64")]
    chain_id: Option<u64>,
    #[serde(default)]
    rpc_url: String,
}

/// 필드가 **있으면** u64 여야 한다(null·문자열·실수는 오류). 없을 때만 serde default(None).
fn present_u64<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    u64::deserialize(d).map(Some)
}

/// **사용자가 지정한 RPC — 유일한 판정.** 파일이 없거나 못 읽으면 빈 값(공식 RPC). 체인 판정과
/// 달리 지갑 유무는 묻지 않는다 — 어느 갈래든 「지정한 게 없다」 는 같은 답이다.
pub fn rpc_url_for(file: &SettingsFile) -> String {
    match file {
        SettingsFile::Missing | SettingsFile::Unreadable => String::new(),
        SettingsFile::Text(text) => rpc_url_in(text),
    }
}

/// 지정 RPC 와 활성 체인의 공식 RPC 중 무엇을 쓸지.
///
/// `forced_other_chain` = 환경변수(`BUDU_CHAIN_ID`, MCP 만)가 settings 와 **다른** 체인을
/// 강제한 상태. 그때 settings 의 rpc_url 은 **딴 체인의 엔드포인트**다 — 그대로 쓰면 이 체인의
/// 컨트랙트를 저쪽 체인에 물어 잔액이 `returned no data ("0x")` 로 죽는다.
/// 커스텀 RPC 를 조용히 버리는 셈이지만, 대안이 「조용히 안 되는 것」이라 이쪽이 낫다. GUI 에는
/// 환경변수로 체인을 갈아타는 경로가 없으므로 항상 false 를 준다.
pub fn pick_rpc(custom: &str, forced_other_chain: bool, default_rpc: &str) -> String {
    if custom.is_empty() || forced_other_chain {
        default_rpc.to_string()
    } else {
        custom.to_string()
    }
}

// ── 숨은 문자 ──────────────────────────────────────────────────────────────────────────

/// 결제 memo 검사 — MCP(402 고르기)와 GUI(서명 직전 `x402::resolve_terms`)가 같은 함수를 쓴다.
/// 사람 눈에 안 보이거나 글 방향을 바꾸는 문자 — 제어·폭 없는 문자·방향 서식·소프트 하이픈·태그 문자(화면의 `\p{C}` 와 맞춘다).
pub fn is_hidden_char(c: char) -> bool {
    c.is_control()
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
        )
}

// ── 체인별·계정별 데이터 파일 이름 ─────────────────────────────────────────────────────────────

/// 체인별로 분리하는 데이터 파일 이름(spend/history/x402_settlements/trusted).
/// 기본 클러스터(데브넷)는 접미 없이("history.json"), 그 외는 "-{chain_id}" 접미("history-101.json") —
/// 데브넷/메인넷의 사용액·내역·신뢰 목록이 절대 섞이지 않게.
/// `chain_id` 는 **정규화된(지원되는) 값**을 넘긴다 — 호출자는 `active_chain().chain_id` 를 준다.
/// 미지원 id 가 여기까지 오면 데브넷 파일과 어긋난 새 파일이 생겨 한도·신뢰 목록이 조용히 리셋된다.
pub fn chain_file_name(chain_id: u64, stem: &str) -> String {
    if chain_id == SOLANA_DEVNET_ID {
        format!("{stem}.json")
    } else {
        format!("{stem}-{chain_id}.json")
    }
}

/// **계정별로도** 분리하는 데이터 파일 이름 — 내역(history)과 SOL 보내기 기록(sol_sends). 체인 접미 뒤에 계정
/// 접미를 덧붙인다: 계정 0 은 **기존 이름 그대로**(무손실), 그 외는 `-a{n}`("history-a2.json",
/// "history-101-a2.json"). 어긋나면 GUI 가 적은 내역을 AI 가 못 본다.
pub fn account_file_name(chain_base: &str, index: u32) -> String {
    match index {
        0 => chain_base.to_string(),
        n => format!("{}-a{n}.json", chain_base.trim_end_matches(".json")),
    }
}

// ── wallet.enc → 계정 ───────────────────────────────────────────────────────────────────────

/// 계정 하나 — 같은 시드의 HD 파생 인덱스(솔라나 m/44'/501'/n'/0') + 그 주소(공개정보, 평문) +
/// 사람이 붙인 라벨(빈 값 = 화면이 「계정 N」으로). wallet.enc 의 `accounts` 항목이자 MCP 상태의 항목.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Account {
    /// 파생 인덱스 n. 0 = 지갑을 만들 때부터 있던 원래 계정.
    pub index: u32,
    pub address: String,
    #[serde(default)]
    pub label: String,
}

/// wallet.enc 의 계정 목록 정규화 — 인덱스 순, **계정 0 은 항상 있고 그 주소는 파일의 `address`
/// 필드가 정본**이다(목록에 0 이 따로 적혀 있어도 주소는 `address` 가 이기고 라벨만 목록 것을 쓴다 —
/// 옛 빌드도 그 필드를 읽으니 둘이 어긋나면 안 된다). 옛 파일(목록 없음)은 계정 0 하나가 된다.
pub fn normalize_accounts(address: &str, listed: &[Account]) -> Vec<Account> {
    let mut list: Vec<Account> = listed.iter().filter(|a| a.index != 0).cloned().collect();
    let zero_label = listed
        .iter()
        .find(|a| a.index == 0)
        .map(|a| a.label.clone())
        .unwrap_or_default();
    list.push(Account {
        index: 0,
        address: address.to_string(),
        label: zero_label,
    });
    list.sort_by_key(|a| a.index);
    list.dedup_by_key(|a| a.index);
    list
}

/// 활성 계정 — `active` 가 목록에 없으면(손상·옛 빌드가 쓴 파일) 계정 0. 돈이 나가는 계정이
/// 「없는 계정」이 되면 안 된다. `list` 는 `normalize_accounts` 의 결과(계정 0 이 반드시 있다).
pub fn pick_active(list: &[Account], active: u32) -> Account {
    list.iter()
        .find(|a| a.index == active)
        .or_else(|| list.iter().find(|a| a.index == 0))
        .or_else(|| list.first())
        .cloned()
        .expect("normalize_accounts 는 계정 0 을 항상 넣는다")
}

#[cfg(test)]
mod tests;
