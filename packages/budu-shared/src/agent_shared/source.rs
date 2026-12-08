// 원천 API 감사 증빙(`SourceEvidence`) — 판매자 게이트웨이 응답의 `meta_receipt` 에서 추출·검증해
// 에이전트 키가 서명하는 조달 영수증(`ReceiptBody`)에 함께 고정한다.
// 추후 zkTLS · 공공기관 전자서명 증빙 훅(`attestations`)을 그대로 수용하는 확장 구조다.

use serde::{Deserialize, Serialize};

use crate::policy::{SOLANA_DEVNET_ID, SOLANA_MAINNET_ID};

/// 1클릭 Budu Verify 페이지 기본 주소.
pub const VERIFY_PAGE_PREFIX: &str = "https://dinggi5.github.io/budu/#tx=";

fn is_false(v: &bool) -> bool {
    !*v
}

fn default_true() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

/// 추후 zkTLS · 공공기관 전자서명 검증 증빙 훅 항목 1건.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SourceAttestation {
    /// 증명 종류(예: "zktls", "official-signature").
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub verifier: String,
    /// 증명 원문 SHA-256 hex(64자).
    pub proof_hash: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub verified_at: String,
}

/// 원천 공공/민간 API(KMA · KHOA · MOF 등) 감사 증빙.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SourceEvidence {
    /// 원천 API 응답 원문 SHA-256 소문자 hex(64자).
    pub source_hash: String,
    /// 출처 식별자(예: "kma", "khoa", "mof", "busan-arrival-brief", "sample").
    pub source: String,
    /// 제공 기관·서비스 설명.
    pub provider: String,
    /// 원천 데이터 수집 시각(ISO-8601 UTC).
    pub collected_at: String,
    /// 1클릭 Budu Verify 공식 검증 링크(`#tx=<sig>` 또는 `#tx=<sig>&net=devnet`).
    pub verify_url: String,
    /// 묶음 응답 등 하위 출처 중 하나라도 시연 샘플이 섞였는지 여부.
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_sample: bool,
    /// 모든 하위 출처가 원천 API 수신 바이트 원문에서 직접 해시됐는지 여부(false 면 가공 JSON 대체 해시).
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub raw_captured: bool,
    /// 추후 zkTLS · 공공기관 전자서명 증빙 목록(없으면 생략).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attestations: Vec<SourceAttestation>,
}

pub fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn clean_bounded(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !crate::policy::is_hidden_char(*c))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(max_chars).collect())
}

fn tx_token_safe(tx: &str) -> bool {
    !tx.is_empty()
        && !tx.chars().any(char::is_whitespace)
        && !tx.contains(['&', '#', '?', '/', '%'])
}

/// 확인한 체인(`chain_id`)과 정산 tx(`settle_tx`)로 공식 Budu Verify URL 을 재구성한다.
/// 추가 파라미터(`&p=` 등)나 네트워크 불일치를 원천 차단하기 위해 정확 일치 비교의 기준으로 사용한다.
pub fn canonical_verify_url(settle_tx: &str, chain_id: u64) -> Option<String> {
    let tx = settle_tx.trim();
    if !tx_token_safe(tx) {
        return None;
    }
    match chain_id {
        SOLANA_MAINNET_ID => Some(format!("{VERIFY_PAGE_PREFIX}{tx}")),
        SOLANA_DEVNET_ID => Some(format!("{VERIFY_PAGE_PREFIX}{tx}&net=devnet")),
        _ => None,
    }
}

/// `verify_url` 이 공식 Budu Verify 주소이며 기대하는 정산 tx · 네트워크와 추가 파라미터 없이 정확히 일치하는지 검증한다.
pub fn verify_url_matches_tx(url: &str, expected_settle_tx: &str, chain_id: u64) -> bool {
    canonical_verify_url(expected_settle_tx, chain_id).is_some_and(|expected| url == expected)
}

/// `SourceEvidence` 의 형식·해시·링크 불변식을 검증한다(영수증 파싱·추출 공용).
/// 원천 증빙이 붙은 영수증은 반드시 서명된 정산 tx(`expected_settle_tx`)가 비어 있지 않고 공식 `verify_url` 과 정확히 일치해야 한다.
pub fn source_evidence_valid(se: &SourceEvidence, expected_settle_tx: &str, chain_id: u64) -> bool {
    if !is_hex64(&se.source_hash) {
        return false;
    }
    if se.source.trim().is_empty()
        || se.provider.trim().is_empty()
        || se.collected_at.trim().is_empty()
    {
        return false;
    }
    if !verify_url_matches_tx(&se.verify_url, expected_settle_tx, chain_id) {
        return false;
    }
    if se.attestations.len() > 8 {
        return false;
    }
    se.attestations
        .iter()
        .all(|a| !a.kind.trim().is_empty() && is_hex64(&a.proof_hash))
}

/// 판매자 JSON 응답 본문에서 `meta_receipt` 를 안전하게 추출해 `SourceEvidence` 로 정규화한다.
/// 정산 tx(`expected_settle_tx`)·체인(`chain_id`)과 정확히 일치하지 않는 `verify_url`(여분 파라미터 포함)이나
/// 손상된 `source_hash` 는 거부(`None`)한다.
pub fn extract_source_evidence(body_text: &str, expected_settle_tx: &str, chain_id: u64) -> Option<SourceEvidence> {
    let tx = expected_settle_tx.trim();
    let expected_url = canonical_verify_url(tx, chain_id)?;
    let val: serde_json::Value = serde_json::from_str(body_text).ok()?;
    let meta = val.get("meta_receipt")?.as_object()?;
    let source_hash = meta.get("source_hash")?.as_str()?.trim().to_string();
    if !is_hex64(&source_hash) {
        return None;
    }
    let source = clean_bounded(meta.get("source")?.as_str()?, 64)?;
    let provider = clean_bounded(meta.get("provider")?.as_str()?, 160)?;
    let collected_at = clean_bounded(meta.get("collected_at")?.as_str()?, 64)?;
    let raw_verify_url = meta.get("verify_url")?.as_str()?.trim();
    if raw_verify_url != expected_url {
        return None;
    }
    let sources_arr = meta.get("sources").and_then(|v| v.as_array());
    let sources_has_sample = sources_arr.is_some_and(|arr| {
        arr.iter()
            .any(|item| item.get("source").and_then(|s| s.as_str()) == Some("sample"))
    });
    let sources_any_not_raw = sources_arr.is_some_and(|arr| {
        arr.iter()
            .any(|item| item.get("raw_captured").and_then(|b| b.as_bool()) == Some(false))
    });
    let has_sample = meta
        .get("has_sample")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || source == "sample"
        || sources_has_sample;
    let top_raw_captured = match meta.get("raw_captured") {
        None => true,
        Some(serde_json::Value::Bool(b)) => *b,
        Some(_) => false,
    };
    let raw_captured = top_raw_captured && !sources_any_not_raw;

    let mut attestations = Vec::new();
    if let Some(arr) = meta.get("attestations").and_then(|v| v.as_array()) {
        for item in arr.iter().take(8) {
            let Some(obj) = item.as_object() else { continue };
            let Some(kind) = obj.get("kind").and_then(|v| v.as_str()).and_then(|s| clean_bounded(s, 48)) else {
                continue;
            };
            let Some(proof_hash) = obj.get("proof_hash").and_then(|v| v.as_str()).map(str::trim) else {
                continue;
            };
            if !is_hex64(proof_hash) {
                continue;
            }
            let verifier = obj
                .get("verifier")
                .and_then(|v| v.as_str())
                .and_then(|s| clean_bounded(s, 120))
                .unwrap_or_default();
            let verified_at = obj
                .get("verified_at")
                .and_then(|v| v.as_str())
                .and_then(|s| clean_bounded(s, 64))
                .unwrap_or_default();
            attestations.push(SourceAttestation {
                kind,
                verifier,
                proof_hash: proof_hash.to_string(),
                verified_at,
            });
        }
    }
    let out = SourceEvidence {
        source_hash,
        source,
        provider,
        collected_at,
        verify_url: expected_url,
        has_sample,
        raw_captured,
        attestations,
    };
    source_evidence_valid(&out, tx, chain_id).then_some(out)
}

fn parse_strict_units(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u64>().ok()
}

/// 영수증 1건이 위임장의 금액 상한(건당 예산·일일 한도)과 유효 기간([issued_at - 600, expires_at + 600]) 안인지 검증한다.
pub(super) fn check_receipt_scope(m: &super::MandateBody, r: &super::ReceiptBody) -> Result<(), &'static str> {
    let amt = parse_strict_units(&r.amount).ok_or("amount")?;
    let budget = parse_strict_units(&m.budget).ok_or("budget")?;
    let daily = parse_strict_units(&m.daily).ok_or("daily")?;
    if budget > 0 && amt > budget {
        return Err("budget");
    }
    if daily > 0 && amt > daily {
        return Err("daily");
    }
    if r.received_at.saturating_add(600) < m.issued_at {
        return Err("before");
    }
    if m.expires_at > 0 && r.received_at > m.expires_at.saturating_add(600) {
        return Err("expired");
    }
    Ok(())
}
