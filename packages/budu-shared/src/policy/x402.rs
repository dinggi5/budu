// 결제 방식(x402-svm) 타입 및 응답 캐시 절약 기록(savings.jsonl).

use serde::{Deserialize, Serialize};

use super::chain_file_name;

/// x402 솔라나 `exact` — 지갑이 트랜잭션을 조립해 부분 서명하고(정산은 페이실리테이터), 지금은 이것 하나다.
/// 🔴 옛 `"x402"`(EVM) 와 요청·결과 모양이 달라 이름째 다르다 — 옛 빌드와 섞이면 하트비트의 `kinds` 대조에서 막힌다(닫힌 쪽).
pub const KIND_X402: &str = "x402-svm";

/// 출처 추적 서명 꼬리(`taint:v1`)와 연쇄 결제 경고·자율 결제 차단을 이해하는 GUI 능력 태그.
/// 구버전 GUI(≤1.4.1)는 `x402-svm` 만 싣고 이 태그가 없으므로, MCP 가 요청을 쓰기 전에 감지해
/// 잘못된 서명 실패 대신 업데이트 안내로 안전하게 멈춘다(닫힌 쪽).
pub const CAP_TAINT_V1: &str = "taint-v1";

/// 1.5.3+ 비즈니스 기밀 메타데이터 암호화·해시 온체인 첨부를 이해하는 GUI 능력 태그.
/// `biz_meta` 가 실린 요청을 구버전 GUI 가 조용히 버리지 않도록 MCP 가 사전 확인한다.
pub const CAP_BIZ_MEMO_V1: &str = "biz-memo-v1";

/// x402 솔라나 결제 조건 — MCP 가 402 에서 **고른** 요구를 GUI 에 넘기는 칸(요청 파일 `svm`). 비밀 없음.
/// GUI 는 이 값으로 트랜잭션을 조립하기 전에 활성 클러스터·요청의 `to`/`amount` 와 다시 대조한다(MCP 를 믿지 않는다).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SvmTerms {
    /// CAIP-2 (`solana:` + genesis 앞 32자).
    pub network: String,
    /// 토큰 민트(USDC) base58.
    pub asset: String,
    /// 받는 지갑 주소(ATA 아님) base58.
    pub pay_to: String,
    /// base unit 정수 문자열.
    pub amount: String,
    /// 수수료 지불자(페이실리테이터) base58 — 서명자 0번 자리.
    pub fee_payer: String,
    /// 판매자가 정한 Memo(`extra.memo`). 없으면 지갑이 16바이트 난수 hex 를 넣는다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memo: Option<String>,
}

/// GUI 가 승인 뒤 돌려주는 부분 서명 트랜잭션(비밀 없음). MCP 는 `transaction` 만 결제 헤더에 싣는다.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SvmSigned {
    /// 부분 서명된 v0 트랜잭션 전체(base64) — `PAYMENT-SIGNATURE` 의 `payload.transaction`.
    pub transaction: String,
    /// **우리 서명**(`signatures[1]`, base58). 결정적이라 정산 확정·중복 판정의 열쇠.
    pub signature: String,
    /// 트랜잭션의 블록해시(base58)와 그 마지막 유효 블록 높이 — 「영원히 안 들어감」 판정용.
    pub blockhash: String,
    pub last_valid_block_height: u64,
}

/// 하트비트에 `kinds` 가 없는 앱이 할 수 있다고 볼 것 — 없음. 부두는 처음부터 `kinds` 를 싣는다.
/// (못 읽으면 아무 요청도 보내지 않는 쪽으로 닫힌다.)
pub fn kinds_legacy() -> Vec<String> {
    Vec::new()
}

/// 지금 빌드의 앱이 처리하는 방식·능력 전부 — GUI 가 하트비트에 싣는다. 승인 경로(`approve_kind`·`auto_work`)의
/// match 팔과 같이 움직여야 한다.
pub fn kinds_supported() -> Vec<String> {
    vec![KIND_X402.into(), CAP_TAINT_V1.into(), CAP_BIZ_MEMO_V1.into()]
}

/// 캐시로 돌려준 응답 한 건 — MCP 가 `savings[-체인].jsonl` 에 덧붙이고 GUI 가 «오늘 중복 n건 · x 절약» 으로 센다.
/// 돈이 안 나간 기록이라 한도·예산·정산 어디에도 쓰지 않는다(표시용). 금액은 그때 다시 냈을 값(USDC 십진수).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct SavingEntry {
    pub ts: u64,
    /// 캐시가 답한 URL(`clip_resource` 로 자른 값).
    pub url: String,
    pub amount: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pay_to: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub job: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub agent: String,
}

/// 절약 기록 파일 이름 — 체인별(`savings.jsonl` · `savings-101.jsonl`). 계정과는 상관없다(돈이 안 나갔다).
pub fn savings_file_name(chain_id: u64) -> String {
    format!("{}l", chain_file_name(chain_id, "savings"))
}

/// 절약 기록 텍스트에서 `since`(유닉스 초) 이후 줄만 — 깨진 줄은 건너뛴다(표시용이라 막을 까닭이 없다).
pub fn read_savings_since(text: &str, since: u64) -> Vec<SavingEntry> {
    text.lines()
        .filter_map(|l| serde_json::from_str::<SavingEntry>(l).ok())
        .filter(|e| e.ts >= since)
        .collect()
}
