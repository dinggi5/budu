// 에이전트 키 · 위임장 · 조달 영수증 — GUI(src-tauri)와 MCP(budu-mcp)가 같이 쓴다.
//
// 사슬: 지갑 키 ─(위임장)→ 에이전트 키 ─(요청 서명·영수증)→ 결제.
//   · 에이전트 키 = AI 클라이언트마다 하나(ed25519). 부두가 등록할 때 만들어 `~/.budu/agents/<id>.key` 에 둔다.
//     MCP 등록에는 이름(`BUDU_AGENT=<id>`)만 넣는다 — 사이드카는 요청마다 그 이름의 키 파일을 읽어 서명한다.
//     키를 지우면(«키 회수») 다음 요청부터 바로 「등록 안 된 에이전트」 다. 같은 사용자 권한의 프로세스는 키 파일을
//     읽을 수 있다 — 이름표보다 낫지만 OS 권한 경계는 아니다(ARCHITECTURE «알려진 한계»).
//   · 위임장 = 사람이 비밀번호로 연 «이 에이전트 키에 예산·하루 한도·허용 판매자·만료». 지갑 키로 서명한다.
//   · 영수증 = 사이드카가 결제한 응답을 받은 뒤 «이 시각 이 URL 에서 이 해시의 내용을 받았다» 를 에이전트 키로 서명.
//
// 서명은 전부 솔라나 오프체인 메시지(공식 `solana-offchain-message` 크레이트의 v0 바이트 배치)로 감싼다 —
// `\xffsolana offchain` 으로 시작하는 트랜잭션은 없어서 서명한 문서가 거래로 재사용될 수 없고,
// 누구나 그 크레이트(또는 아래 `offchain_message`)로 RPC 없이 검증한다.
//
// 이 파일은 비밀을 들지 않는다. 키 파일 경로와 형식, 검증만 있다.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod source;
pub use source::*;

/// MCP 등록이 사이드카에 넘기는 환경 변수 — 값은 아래 `AGENTS` 중 하나.
pub const AGENT_ENV: &str = "BUDU_AGENT";

/// 부두가 등록을 대행하는 AI 클라이언트. 키 파일 이름이 되므로 목록 밖 값은 받지 않는다.
pub const AGENTS: &[&str] = &["antigravity", "claude-code", "codex"];

pub fn agent_id_ok(id: &str) -> bool {
    AGENTS.contains(&id)
}

/// `~/.budu/agents/<id>.key` — 에이전트 개인키(0600). 목록 밖 id 면 None.
pub fn key_path(dir: &Path, id: &str) -> Option<PathBuf> {
    agent_id_ok(id).then(|| dir.join("agents").join(format!("{id}.key")))
}

/// `~/.budu/agents/<id>.alive.json` — 그 에이전트의 사이드카가 5초마다 쓰는 하트비트.
pub fn alive_path(dir: &Path, id: &str) -> Option<PathBuf> {
    agent_id_ok(id).then(|| dir.join("agents").join(format!("{id}.alive.json")))
}

/// `~/.budu/agents.json` — 등록부(GUI 만 쓴다). 요청 서명 키가 여기 있어야 「등록된 에이전트」 다.
pub fn registry_path(dir: &Path) -> PathBuf {
    dir.join("agents.json")
}

/// 키 파일 내용. `secret` = ed25519 시드 32바이트 base58.
#[derive(Serialize, Deserialize)]
pub struct KeyFile {
    pub id: String,
    pub secret: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Registry {
    #[serde(default)]
    pub agents: Vec<RegEntry>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RegEntry {
    pub id: String,
    /// 에이전트 공개키 base58.
    pub pubkey: String,
    pub registered_at: u64,
}

impl Registry {
    pub fn key_of(&self, id: &str) -> Option<&str> {
        self.agents.iter().find(|a| a.id == id).map(|a| a.pubkey.as_str())
    }
}

/// 등록부 읽기 — 없거나 깨졌으면 빈 등록부(= 모든 키가 「등록 안 됨」, 닫힌 쪽).
pub fn read_registry(dir: &Path) -> Registry {
    std::fs::read_to_string(registry_path(dir))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

// ── 요청 서명 ──────────────────────────────────────────────────────────────────────────────

/// 결제 요청 파일에 붙는 에이전트 서명.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AgentSig {
    /// 에이전트 이름(`AGENTS` 중 하나) — 이름표. 판정은 `pubkey` 가 등록부의 그 이름 키와 같은지로 한다.
    pub id: String,
    pub pubkey: String,
    /// `request_message` 에 대한 ed25519 서명 base58.
    pub sig: String,
}

/// 서명하는 요청 칸 — 두 크레이트의 `PaymentRequest` 가 모양이 달라 칸을 따로 받는다.
/// `lease` 와 서명 자신(`agent`)만 빠진다: 임대는 기다리는 동안 수정 시각만 바뀌는 표시라 돈과 무관하다.
#[derive(Clone, Copy)]
pub struct ReqFields<'a> {
    pub id: &'a str,
    pub created: u64,
    pub kind: &'a str,
    pub token: &'a str,
    pub to: &'a str,
    pub amount: &'a str,
    pub memo: &'a str,
    pub resource: &'a str,
    pub chain_id: u64,
    pub account: u32,
    pub from: &'a str,
    pub job: &'a str,
    pub svm: Option<&'a crate::policy::SvmTerms>,
    /// 외부 응답 본문에서 추출된 다른 출처(Cross-Origin) 연쇄 결제 출처. 빈 문자열 = 일반 요청.
    pub tainted_from: &'a str,
    /// 1.4.2+ MCP 가 출처 추적 검사를 실제로 수행했음을 나타내는 서명된 플래그.
    /// 구버전(≤1.4.1) MCP 요청은 false 이고 꼬리를 붙이지 않아 수동 승인 호환은 유지하되,
    /// 새 GUI 는 `taint_checked == true` 인 요청만 자율 결제·프로젝트 예산에 허용한다.
    pub taint_checked: bool,
    /// 1.5.3+ 비즈니스 기밀 메타데이터(선박명·B/L·인보이스 등). 빈 값이면 서명 꼬리를 붙이지 않아 기존 서명과 동일.
    pub biz_meta: &'a str,
}

const REQ_DOMAIN: &[u8] = b"budu agent request v1\0";

/// 요청의 정해진 직렬화 — 칸마다 u32 LE 길이 + 바이트(경계가 모호하지 않게). 숫자는 십진 문자열.
/// 이 바이트를 오프체인 메시지로 감싸 서명한다(`request_signing_bytes`).
pub fn request_message(f: &ReqFields) -> Vec<u8> {
    let mut out = REQ_DOMAIN.to_vec();
    let mut put = |b: &[u8]| {
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(b);
    };
    put(f.id.as_bytes());
    put(f.created.to_string().as_bytes());
    put(f.kind.as_bytes());
    put(f.token.as_bytes());
    put(f.to.as_bytes());
    put(f.amount.as_bytes());
    put(f.memo.as_bytes());
    put(f.resource.as_bytes());
    put(f.chain_id.to_string().as_bytes());
    put(f.account.to_string().as_bytes());
    put(f.from.as_bytes());
    put(f.job.as_bytes());
    match f.svm {
        None => put(b"-"),
        Some(s) => {
            put(b"svm");
            put(s.network.as_bytes());
            put(s.asset.as_bytes());
            put(s.pay_to.as_bytes());
            put(s.amount.as_bytes());
            put(s.fee_payer.as_bytes());
            match &s.memo {
                None => put(b"-"),
                Some(m) => {
                    put(b"memo");
                    put(m.as_bytes());
                }
            }
        }
    }
    // 구버전(≤1.4.1: `taint_checked == false && tainted_from.is_empty()`)만 꼬리를 생략해
    // 기존 수동 승인 호환을 유지한다. 1.4.2+ 요청은 빈 `tainted_from` 이어도 `taint:v1` 꼬리를
    // 반드시 서명에 포함해, 구버전 MCP 서명을 새 버전으로 위조하거나 출처 필드를 지울 수 없게 한다.
    if f.taint_checked || !f.tainted_from.is_empty() {
        put(if f.taint_checked { b"taint:v1" } else { b"taint:v0" });
        put(f.tainted_from.as_bytes());
    }
    if !f.biz_meta.is_empty() {
        put(b"biz:v1");
        put(f.biz_meta.as_bytes());
    }
    out
}

/// 요청 서명이 실제로 서명하는 바이트 — 정해진 직렬화를 오프체인 메시지로 감싼 것.
/// 직렬화엔 0 바이트가 있어 UTF-8 이 아닐 수 있으니 hex 로 바꿔 넣는다(ASCII = 형식 0).
pub fn request_signing_bytes(f: &ReqFields) -> Option<Vec<u8>> {
    offchain_message(hex(&request_message(f)).as_bytes())
}

/// 요청 서명 검증 — 서명이 그 `pubkey` 의 것인가만 본다(등록부 대조는 호출자).
pub fn verify_request(f: &ReqFields, a: &AgentSig) -> bool {
    request_signing_bytes(f).is_some_and(|m| verify_raw(&a.pubkey, &m, &a.sig))
}

// ── 솔라나 오프체인 메시지 ────────────────────────────────────────────────────────────────────

/// 공식 `solana-offchain-message` v0 와 같은 바이트:
/// `\xffsolana offchain`(16) ‖ 버전 0(1) ‖ 형식(1: 0=출력 가능 ASCII ≤1212, 1=UTF-8 ≤1212, 2=UTF-8 ≤65515) ‖ 길이 u16 LE ‖ 본문.
/// 빈 본문·UTF-8 아님·너무 긴 본문은 None. 서명은 이 버퍼 전체에 한다.
pub fn offchain_message(body: &[u8]) -> Option<Vec<u8>> {
    const LEDGER_MAX: usize = 1212;
    const MAX: usize = 65515;
    if body.is_empty() || body.len() > MAX {
        return None;
    }
    let format = if body.len() <= LEDGER_MAX && body.iter().all(|b| (0x20..=0x7e).contains(b)) {
        0u8
    } else {
        std::str::from_utf8(body).ok()?;
        if body.len() <= LEDGER_MAX {
            1
        } else {
            2
        }
    };
    let mut out = b"\xffsolana offchain".to_vec();
    out.push(0);
    out.push(format);
    out.extend_from_slice(&(body.len() as u16).to_le_bytes());
    out.extend_from_slice(body);
    Some(out)
}

/// 서명한 문서 한 장 — 본문(JSON 글자 그대로)·서명자·서명. 검증하는 쪽은 `message` 를 다시 직렬화하지 않고
/// 받은 글자 그대로 오프체인 메시지로 감싸 검증한다(정규화 규칙이 필요 없다).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SignedNote {
    pub message: String,
    /// 서명자 공개키 base58.
    pub signer: String,
    /// ed25519 서명 base58.
    pub sig: String,
}

pub fn verify_note(n: &SignedNote) -> bool {
    offchain_message(n.message.as_bytes()).is_some_and(|m| verify_raw(&n.signer, &m, &n.sig))
}

/// base58 공개키·서명으로 검증. 어느 하나라도 꼴이 틀리면 false.
pub fn verify_raw(pubkey: &str, msg: &[u8], sig: &str) -> bool {
    use ed25519_dalek::Verifier as _;
    let Some(pk) = b58_32(pubkey) else { return false };
    let Ok(sig) = bs58::decode(sig.trim()).into_vec() else { return false };
    let Ok(sig): Result<[u8; 64], _> = sig.try_into() else { return false };
    let Ok(vk) = ed25519_dalek::VerifyingKey::from_bytes(&pk) else { return false };
    vk.verify(msg, &ed25519_dalek::Signature::from_bytes(&sig)).is_ok()
}

pub fn b58_32(s: &str) -> Option<[u8; 32]> {
    bs58::decode(s.trim()).into_vec().ok()?.try_into().ok()
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 공개키 끝 4자 — 화면의 «키 …7F3A».
pub fn key_tail(pubkey: &str) -> String {
    let t = pubkey.trim();
    t.get(t.len().saturating_sub(4)..).unwrap_or(t).to_string()
}

// ── 위임장 ────────────────────────────────────────────────────────────────────────────────

pub const MANDATE_KIND: &str = "budu.mandate";

/// 위임장 본문. 금액은 USDC base unit(6자리) 십진 문자열. 칸 순서가 곧 JSON 순서다(serde 는 선언 순서로 쓴다).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MandateBody {
    pub v: u32,
    pub kind: String,
    pub id: String,
    pub chain_id: u64,
    /// 서명한 지갑 주소 = 서명자. 회사 서명자(신원 단계)는 `signer_role` 로 넓힌다 — 지금은 "wallet" 하나.
    pub from: String,
    pub signer_role: String,
    pub agent: String,
    pub agent_key: String,
    /// 위임장 전체 예산(0 = 없음 = 지갑 한도만).
    pub budget: String,
    /// 하루(UTC) 한도(0 = 없음).
    pub daily: String,
    /// 허용 판매자 payTo 목록. 빈 목록 = 판매자 제한 없음.
    pub sellers: Vec<String>,
    /// 유닉스 초. 0 = 만료 없음.
    pub expires_at: u64,
    pub issued_at: u64,
    /// 같은 에이전트의 직전 위임장 id(바꾼 판의 사슬). 첫 판은 빈 값.
    pub prev: String,
    /// 이 판이 위임장을 **끝낸다**(사람이 «위임장 끝내기» 를 눌렀다). 끝낸 판엔 한도가 없다.
    pub revoked: bool,
}

/// 서명이 맞고 형식이 위임장이며 서명자 = `from` 인 경우만.
pub fn parse_mandate(n: &SignedNote) -> Option<MandateBody> {
    if !verify_note(n) {
        return None;
    }
    let m: MandateBody = serde_json::from_str(&n.message).ok()?;
    (m.v == 1 && m.kind == MANDATE_KIND && m.from == n.signer && agent_id_ok(&m.agent)).then_some(m)
}

// ── 결제 메모의 위임장 약속 ─────────────────────────────────────────────────────────────────────
//
// 판매자가 `extra.memo` 를 정하지 않은 결제는 메모 자리에 `budu:<위임장 해시>:<난수>` 를 싣는다(GUI `x402/mod.rs`).
// 메모는 지갑이 서명하는 트랜잭션 안이라, 영수증 없이 체인만 봐도 «이 결제는 그 위임장 아래서 냈다» 가 지갑 서명으로 묶인다.
// 해시 = 위임장 원문(서명한 JSON 글자 그대로) SHA-256 의 앞 16바이트 hex. 난수 = 공식 클라이언트와 같은 16바이트 hex —
// 같은 금액·같은 판매자 결제가 같은 바이트가 되지 않게 하는 원래 역할은 그대로다. 웹 검증 페이지(`docs/verifier/verify.js`)가 같은 규칙으로 읽는다.

pub const MEMO_PREFIX: &str = "budu:";

/// 위임장 원문의 약속 — SHA-256 앞 16바이트, 소문자 hex 32자.
pub fn mandate_hash(message: &str) -> String {
    use sha2::Digest as _;
    hex(&sha2::Sha256::digest(message.as_bytes())[..16])
}

fn hex32(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `budu:<해시>:<난수>`. 난수가 소문자 hex 32자가 아니면 None(약속을 싣지 않는다).
pub fn mandate_memo(message: &str, nonce: &str) -> Option<String> {
    hex32(nonce).then(|| format!("{MEMO_PREFIX}{}:{nonce}", mandate_hash(message)))
}

/// 메모가 위임장 약속이면 (해시, 난수). 모양이 조금이라도 다르면 None.
/// 기존 `budu:<m32>:<n32>` 와 1.5.3 비즈니스 첨부(`budu:<m32>:<n32>:(h|x|xh):…`) 모두 같은 규칙으로 읽는다.
pub fn parse_mandate_memo(memo: &str) -> Option<(&str, &str)> {
    let parsed = crate::biz_memo::parse_budu_memo(memo)?;
    parsed.mandate_hash.map(|h| (h, parsed.nonce))
}

// ── 조달 영수증 ──────────────────────────────────────────────────────────────────────────────

pub const RECEIPT_KIND: &str = "budu.receipt";

/// 조달 영수증 본문 — 사이드카가 결제한 응답을 다 받은 뒤 에이전트 키로 서명한다.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ReceiptBody {
    pub v: u32,
    pub kind: String,
    pub chain_id: u64,
    /// 우리 부분 서명(정산 tx 의 signatures[1]) — 체인에서 그 결제를 찾는 열쇠.
    pub payment_sig: String,
    /// 판매자가 말한 정산 tx(판매자 주장, 비면 모름).
    pub settle_tx: String,
    pub pay_to: String,
    /// base unit 십진 문자열.
    pub amount: String,
    pub method: String,
    pub url: String,
    /// 응답 본문을 다 받은 시각(유닉스 초).
    pub received_at: u64,
    /// 응답 본문 SHA-256(hex) · 바이트 수 · Content-Type.
    pub sha256: String,
    pub bytes: u64,
    pub content_type: String,
    pub job: String,
    /// 이 결제를 덮은 위임장 id(없으면 빈 값).
    pub mandate: String,
    pub agent: String,
    /// 원천 공공/민간 API 감사 증빙(`meta_receipt` 포함 게이트웨이 응답일 때만).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_evidence: Option<SourceEvidence>,
}

pub fn parse_receipt(n: &SignedNote) -> Option<ReceiptBody> {
    if !verify_note(n) {
        return None;
    }
    let r: ReceiptBody = serde_json::from_str(&n.message).ok()?;
    let ev_ok = r
        .source_evidence
        .as_ref()
        .is_none_or(|se| source_evidence_valid(se, r.settle_tx.as_str(), r.chain_id));
    (r.v == 1 && r.kind == RECEIPT_KIND && ev_ok).then_some(r)
}

/// 영수증이 위임장 범위 안의 것인가 — 검증 페이지가 보여 줄 판정. 금액 누적은 영수증 한 장으로는 알 수 없어
/// 여기서 보지 않는다(여러 장을 모아 합계를 보는 건 검증 페이지 몫).
pub fn receipt_within(mandate: &SignedNote, receipt: &SignedNote) -> Result<(MandateBody, ReceiptBody), &'static str> {
    let m = parse_mandate(mandate).ok_or("mandate signature")?;
    let r = parse_receipt(receipt).ok_or("receipt signature")?;
    if m.revoked {
        return Err("mandate revoked");
    }
    if receipt.signer != m.agent_key || r.agent != m.agent {
        return Err("agent key");
    }
    if r.mandate != m.id {
        return Err("mandate id");
    }
    if r.chain_id != m.chain_id {
        return Err("chain");
    }
    if !m.sellers.is_empty() && !m.sellers.iter().any(|s| s == &r.pay_to) {
        return Err("seller");
    }
    if m.expires_at > 0 && r.received_at > m.expires_at.saturating_add(600) {
        // 결제는 만료 전에 서명돼도 응답은 조금 뒤에 온다 — 10분 여유.
        return Err("expired");
    }
    Ok((m, r))
}

#[cfg(test)]
mod tests;
