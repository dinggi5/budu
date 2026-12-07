// 상시 안전장치(연타 차단 · 판매자 주소 고정 · 유사 주소 경고) — 비밀번호 없이 나가는 결제(자율 한도 · 프로젝트 예산)를
// 사람 앞으로 돌리는 이유와, 승인 창이 보일 경고.
//
// 켜고 끄는 설정이 없다(늘 켜져 있다). 판정은 요청과 이 PC 의 기록(결제 내역 · 화이트리스트 · 보낸 기록 · 내 계정과 연결한 금고 주소)만 본다. 이유가 하나라도 있으면 그 길을 막고(`holds_*`),
// 승인 창은 같은 판정을 `payment_risks` 로 받아 기본 영역에 경고로 보인다 — 막기만 하고 이유를 안 보이면 사람은
// 왜 창이 떴는지 모른 채 비밀번호를 넣는다. 새 안전장치는 `Risk` 에 갈래를 더하고 `assess` 에서 채운다.

use super::*;

/// 이 결제를 사람이 보고 정해야 하는 이유 하나. 화면(`approval/RiskWarnings.tsx`)이 `kind` 로 문장을 고른다.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Risk {
    /// 연타 차단 — 같은 결제 대상에 금액만 다른 결제가 방금 있었다(`secs` 초 전, 그때 금액 `amount`).
    AmountChanged { secs: u64, amount: String },
    /// 연타 차단 — 같은 판매자에게 `mins` 분 안에 `count` 번 결제했다.
    Rapid { count: usize, mins: u64 },
    /// 판매자 주소 고정 — 이 판매자(`host`)에 전에 결제한 받는 주소는 `known`(많으면 앞의 몇 개, 나머지는 `more` 개)이고
    /// 이번 주소는 거기 없다.
    PayToChanged { host: String, known: Vec<String>, more: usize },
    /// 유사 주소 경고 — 받는 주소 `to` 가 아는 주소 `known`(`source` = own | vault | trusted | sent | paid)과 앞뒤 글자만 닮은 다른 주소다.
    Lookalike { to: String, known: String, source: &'static str },
    /// 판정에 필요한 것을 읽지 못했다 — `what` = "resource"(결제 대상 URL) | "history"(결제 내역).
    Unverified { what: &'static str },
}

/// 승인 창에 실어 보내는 «전에 결제한 주소» 의 최대 개수.
const KNOWN_SHOWN: usize = 3;

/// 요청 하나의 판정 — 자율 결제 경로와 승인 창이 같은 함수를 쓴다. 체인·계정은 부르는 쪽이 요청의 것으로 고정한다.
pub(crate) fn assess(req: &PaymentRequest) -> Vec<Risk> {
    let mut risks = Vec::new();
    let unread = |risks: &mut Vec<Risk>, what: &'static str| {
        let r = Risk::Unverified { what };
        if !risks.contains(&r) {
            risks.push(r);
        }
    };
    let origin = crate::history::origin_of(&req.resource);
    if origin.is_none() {
        // 판매자를 가를 수 없는 URL — 주소 고정도 «같은 대상» 판정도 못 한다. 조용히 통과시키지 않는다.
        unread(&mut risks, "resource");
    }
    match crate::history::recent_burst(&req.token, &req.to, &req.amount, &req.resource) {
        Ok(b) => {
            if let Some((secs, amount)) = b.other_amount {
                risks.push(Risk::AmountChanged { secs, amount });
            }
            if b.count >= crate::history::RAPID_MAX {
                risks.push(Risk::Rapid {
                    count: b.count,
                    mins: crate::history::REPEAT_WINDOW_SECS / 60,
                });
            }
        }
        Err(()) => unread(&mut risks, "history"),
    }
    // 이 지갑이 결제한 곳 전부 — 주소 고정과 유사 주소 경고가 같이 쓴다(내역을 한 번만 읽는다).
    let paid = crate::history::paid_everywhere();
    if let Some(origin) = &origin {
        match paid.as_ref().map(|p| crate::history::pay_tos_of(p, origin)) {
            Ok(known) if !known.is_empty() && !known.iter().any(|k| k == req.to.trim()) => {
                let host = origin.split_once("://").map_or(origin.as_str(), |(_, h)| h).to_string();
                let more = known.len().saturating_sub(KNOWN_SHOWN);
                risks.push(Risk::PayToChanged {
                    host,
                    known: known.into_iter().take(KNOWN_SHOWN).collect(),
                    more,
                });
            }
            Ok(_) => {}
            Err(_) => unread(&mut risks, "history"),
        }
    }
    // 유사 주소 — 아는 주소(화이트리스트·결제·송금한 주소·내 계정·연결한 금고)와 앞뒤 글자만 닮은 다른 주소(`lookalike.rs`).
    if let Some(l) = crate::lookalike::lookalike_among(&req.to, paid.as_deref().unwrap_or_default()) {
        risks.push(Risk::Lookalike { to: req.to.trim().to_string(), known: l.known, source: l.source });
    }
    risks
}

/// 이 받는 주소를 화이트리스트에 **저절로** 넣으면 안 되는가(`x402.rs` 의 자동 학습이 서명 전에 묻는다).
/// 실수로 한 번 승인한 것이 그 뒤의 비밀번호 없는 결제 허용으로 굳지 않게, 아래 주소는 설정에서 직접 넣어야만 들어간다.
/// - 다른 아는 주소와 앞뒤 글자가 닮은 주소 — 경고를 보고 한 번 결제해 «아는 주소» 가 된 뒤에도.
/// - 이 판매자(출처)에 이 주소 말고 다른 받는 주소로 결제한 적이 있을 때 — 주소가 바뀐 판매자, 받는 주소가 여럿인 판매자.
/// - 확인하지 못했을 때 — 결제 대상 URL 에서 판매자를 가를 수 없거나 결제 내역을 읽지 못했다(`assess` 의 `Unverified`).
pub(crate) fn address_warned(to: &str, resource: &str) -> bool {
    let Ok(paid) = crate::history::paid_everywhere() else {
        return true;
    };
    let Some(origin) = crate::history::origin_of(resource) else {
        return true;
    };
    let to = to.trim();
    crate::history::pay_tos_of(&paid, &origin).iter().any(|k| k != to) || crate::lookalike::resembles_known(to, &paid)
}

/// 자율 한도 결제를 막는가 — 이유가 하나라도 있으면.
pub(crate) fn holds_autopay(risks: &[Risk]) -> bool {
    !risks.is_empty()
}

/// 프로젝트 예산 결제를 막는가 — 건수 상한(`Rapid`)만 뺀 전부. 예산은 사람이 그 프로젝트·그 판매자에 총액을 정해 연 것이라
/// 같은 판매자에게 여러 번 사는 것이 정상이고, 상한은 예산이 맡는다.
pub(crate) fn holds_job(risks: &[Risk]) -> bool {
    risks.iter().any(|r| !matches!(r, Risk::Rapid { .. }))
}

/// 대기 중인 요청 `id` 에 걸린 경고들(`payment_risks` 명령의 본체). 요청의 체인·계정이 지금과 다르면 빈 목록
/// (그 요청은 어차피 승인되지 않고, 다른 계정의 내역으로 판정하면 틀린 경고가 된다).
pub(super) fn risks_of_pending(id: &str) -> Vec<Risk> {
    let Some(req) = read_request().filter(|r| r.id == id) else {
        return Vec::new();
    };
    if req.kind != crate::policy::KIND_X402
        || ensure_request_chain(&req).is_err()
        || ensure_request_account(&req).is_err()
    {
        return Vec::new();
    }
    assess(&req)
}
