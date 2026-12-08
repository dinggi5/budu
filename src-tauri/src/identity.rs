// 회사 신원 — 도메인 증명(did:web 방식)과 웹 검증 링크.
//
// 회사가 자기 도메인에 `https://<도메인>/.well-known/budu.json`(`{v, name, wallets[]}`)을 올리면, 웹 검증 페이지
// (`docs/` → GitHub Pages)가 결제한 지갑이 그 목록에 있는지 보고 «그 도메인이 확인한 지갑» 을 보여 준다.
// 묶는 방향은 «도메인 → 지갑» 하나다: 남의 도메인을 적어도 그 도메인의 파일에 내 지갑은 없다. 그래서 위임장 형식은
// 그대로고, 도메인은 서명 밖의 «힌트» 로 링크에 실린다. 이름은 그 도메인이 스스로 적은 글자일 뿐이다.
// 검증 페이지는 브라우저에서 그 파일을 읽으므로 그 도메인이 CORS(`Access-Control-Allow-Origin`)를 열어야 한다 — `check_identity` 가 그것까지 본다.

use crate::i18n::{tf, ts};
use serde::{Deserialize, Serialize};

/// 웹 검증 페이지 — 공개 저장소 `docs/` 를 GitHub Pages 로 띄운 것.
pub(crate) const VERIFY_PAGE: &str = "https://dinggi5.github.io/budu/";
const PAGE_ORIGIN: &str = "https://dinggi5.github.io";

/// 설정에 저장하는 회사 신원(앱 관리 필드 — `settings::preserve_managed`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct OrgId {
    pub(crate) domain: String,
    pub(crate) name: String,
    /// 저장할 때의 지갑 주소 — budu.json 에 적히는 주소. 다른 계정의 결제 링크엔 도메인을 싣지 않는다
    /// (그 계정이 파일에 없으면 정상 결제가 «검증 실패» 로 보인다). 빈 값 = 옛 설정(지금 계정으로 본다).
    #[serde(default)]
    pub(crate) wallet: String,
    /// 선택 입력: 사업자등록번호/법인등록번호 (정산서·ERP 전표 표기용, budu.json v1 검증과는 무관).
    #[serde(default)]
    pub(crate) biz_reg_no: String,
    /// 선택 입력: 글로벌 법인식별기호 LEI (20자 영숫자, 정산서·ERP 전표 표기용).
    #[serde(default)]
    pub(crate) lei: String,
}

/// `haeun.co.kr` · `dinggi5.github.io/budu` 같은 «호스트[/경로]» 로 맞춘다 — `docs/verifier/verify.js normalizeOrg` 와 같은 규칙.
/// 스킴은 https 만 떼어 주고, 포트·질의·`..`·공백은 받지 않는다.
pub(crate) fn normalize_domain(s: &str) -> Option<String> {
    let t = s.trim();
    let t = t.strip_prefix("https://").unwrap_or(t).trim_end_matches('/');
    let mut parts = t.split('/');
    let host = parts.next()?.to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let label_ok = |l: &&str| !l.is_empty() && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    // 끝 라벨에 글자가 없으면(10.0.0.1 같은 IP) 받지 않는다 — 링크를 연 사람의 브라우저가 내부망으로 요청하게 된다.
    // 끝 라벨은 글자만(또는 punycode) — `10.0.0.0x1` 같은 16진 옥텟도 URL 파서는 IP 로 읽는다(JS 와 같음).
    let tld_ok = labels.last().is_some_and(|l| {
        (l.len() >= 2 && l.bytes().all(|b| b.is_ascii_lowercase())) || l.strip_prefix("xn--").is_some_and(|r| !r.is_empty())
    });
    if labels.len() < 2 || !labels.iter().all(label_ok) || !tld_ok || host.len() > 253 {
        return None;
    }
    let mut out = host;
    for p in parts {
        let ok = !p.is_empty() && p != "." && p != ".." && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._~-".contains(&b));
        if !ok {
            return None;
        }
        out.push('/');
        out.push_str(p);
    }
    Some(out)
}

fn file_url(domain: &str) -> String {
    format!("https://{domain}/.well-known/budu.json")
}

/// 회사가 올릴 budu.json 본문(보기 좋게). 지갑은 신원이 묶인 주소 하나(`OrgId.wallet`).
fn budu_json(name: &str, wallet: &str) -> String {
    let v = serde_json::json!({ "v": 1, "name": name, "wallets": [wallet] });
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
}

#[derive(Serialize)]
pub(crate) struct IdentityView {
    domain: String,
    name: String,
    biz_reg_no: String,
    lei: String,
    /// 올릴 자리(`https://…/.well-known/budu.json`). 도메인이 없으면 빈 값.
    url: String,
    /// 올릴 내용. 이름이 없으면 빈 값.
    json: String,
    /// 신원이 묶인 지갑(저장 때 고정). 지금 계정과 다르면 `other`.
    wallet: String,
    other: bool,
}

#[tauri::command]
pub(crate) fn get_identity() -> IdentityView {
    let mut org = crate::settings::read_settings().org.unwrap_or_default();
    let active = crate::wallet::active_account().map(|a| a.address).unwrap_or_default();
    // 옛 설정(지갑 칸 없음)은 처음 볼 때 지금 계정으로 한 번 고정한다 — 비워 두면 모든 계정 링크에 도메인이 실린다.
    if org.wallet.is_empty() && !org.domain.is_empty() && !active.is_empty() {
        crate::settings::with_settings_lock(|| {
            if let Some(mut s) = crate::settings::read_settings_for_update() {
                if let Some(o) = s.org.as_mut().filter(|o| o.wallet.is_empty()) {
                    o.wallet = active.clone();
                    if crate::settings::save_settings(&s).is_ok() {
                        org.wallet = active.clone();
                    }
                }
            }
        });
    }
    let wallet = if org.wallet.is_empty() { active.clone() } else { org.wallet.clone() };
    IdentityView {
        other: !org.domain.is_empty() && !active.is_empty() && wallet != active,
        url: if org.domain.is_empty() { String::new() } else { file_url(&org.domain) },
        json: if org.name.is_empty() || wallet.is_empty() { String::new() } else { budu_json(&org.name, &wallet) },
        domain: org.domain,
        name: org.name,
        biz_reg_no: org.biz_reg_no,
        lei: org.lei,
        wallet,
    }
}

fn clean_str(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_control() && !crate::policy::is_hidden_char(*c))
        .collect::<String>()
        .trim()
        .chars()
        .take(max_chars)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// 회사 도메인·이름·선택적 사업자/LEI 를 저장한다. 도메인·이름 둘 다 비우면 회사 신원을 끈다.
/// `biz_reg_no` / `lei` 가 생략(`None`)되면 기존 값을 유지하고, 명시적 빈 문자열(`Some("")`)만 삭제로 처리한다.
#[tauri::command]
pub(crate) fn set_identity(
    domain: String,
    name: String,
    biz_reg_no: Option<String>,
    lei: Option<String>,
) -> Result<IdentityView, String> {
    let name: String = name.chars().filter(|c| !c.is_control() && !crate::policy::is_hidden_char(*c)).collect();
    let name = name.trim().chars().take(64).collect::<String>();
    let next_biz = biz_reg_no.as_deref().map(|v| clean_str(v, 32));
    let next_lei = lei.as_deref().map(|v| clean_str(v, 20).to_ascii_uppercase());
    if let Some(ref l) = next_lei {
        if !l.is_empty() && (l.len() != 20 || !l.bytes().all(|b| b.is_ascii_alphanumeric())) {
            return Err(ts!("LEI 코드는 20자리 영문·숫자여야 합니다", "LEI must be 20 alphanumeric characters").into());
        }
    }
    let base_org = if domain.trim().is_empty() && name.is_empty() {
        None
    } else {
        let d = normalize_domain(&domain).ok_or_else(|| ts!("도메인 모양이 아닙니다 (예: haeun.co.kr)", "That isn't a domain (e.g. haeun.co.kr)").to_string())?;
        if name.is_empty() {
            return Err(ts!("회사 이름을 적어 주세요", "Enter the company name").into());
        }
        Some((d, name))
    };
    crate::settings::with_settings_lock(|| {
        let mut s = crate::settings::read_settings_for_update()
            .ok_or_else(|| ts!("설정 파일을 읽지 못해서 저장하지 않았습니다", "Couldn't read the settings file, so nothing was saved.").to_string())?;
        // 이미 묶인 지갑은 이름·도메인을 고쳐도 그대로 — 계정을 바꾼 채 저장해 조용히 다시 묶이면 나간 링크가 «검증 실패» 가 된다.
        // 다른 지갑으로 옮기려면 둘 다 비워 끈 뒤 다시 저장한다.
        let org = match base_org {
            Some((d, name)) => {
                let prev = s.org.as_ref();
                let wallet = match prev.map(|p| p.wallet.clone()).filter(|w| !w.is_empty()) {
                    Some(w) => w,
                    None => crate::wallet::active_account()
                        .map(|a| a.address)
                        .map_err(|_| ts!("지갑을 먼저 만들어 주세요", "Create a wallet first").to_string())?,
                };
                let biz_reg_no = next_biz.clone().unwrap_or_else(|| prev.map(|p| p.biz_reg_no.clone()).unwrap_or_default());
                let lei = next_lei.clone().unwrap_or_else(|| prev.map(|p| p.lei.clone()).unwrap_or_default());
                Some(OrgId { domain: d, name, wallet, biz_reg_no, lei })
            }
            None => None,
        };
        if org.is_some() {
            s.business_mode = true;
        }
        s.org = org;
        crate::settings::save_settings(&s)
    })?;
    Ok(get_identity())
}

/// 도메인에 올린 파일 확인 결과. state: ok · redirect · missing · format · wallet · cors · unreachable · none.
#[derive(Serialize, Debug, PartialEq)]
pub(crate) struct IdentityCheck {
    state: String,
    /// 그 도메인이 적은 이름(형식이 맞을 때).
    name: String,
}

/// 받은 응답을 판정한다(순수 — 테스트용). `acao` = Access-Control-Allow-Origin 헤더 값.
fn judge(status: u16, acao: Option<&str>, body: &str, wallet: &str) -> IdentityCheck {
    let out = |state: &str, name: &str| IdentityCheck { state: state.into(), name: name.into() };
    if (300..400).contains(&status) {
        return out("redirect", ""); // 페이지도 리다이렉트를 안 따라간다 — 그 주소에서 바로 줘야 한다
    }
    if status != 200 {
        return out("missing", "");
    }
    let parsed = serde_json::from_str::<serde_json::Value>(body).ok().filter(|j| j["v"] == 1);
    let Some(j) = parsed else { return out("format", "") };
    let name = j["name"].as_str().unwrap_or("").trim().chars().take(64).collect::<String>();
    let Some(list) = j["wallets"].as_array().filter(|_| !name.is_empty()) else { return out("format", "") };
    if !list.iter().any(|w| w.as_str() == Some(wallet)) {
        return out("wallet", &name);
    }
    // 검증 페이지는 브라우저에서 읽는다 — CORS 가 없으면 파일이 맞아도 페이지는 «확인 못 함» 이 된다.
    if !matches!(acao.map(str::trim), Some("*") | Some(PAGE_ORIGIN)) {
        return out("cors", &name);
    }
    out("ok", &name)
}

/// 저장한 도메인의 budu.json 을 실제로 받아 본다. 리다이렉트는 따라가지 않는다(검증 페이지도 안 따라간다).
#[tauri::command]
pub(crate) async fn check_identity() -> IdentityCheck {
    let none = |s: &str| IdentityCheck { state: s.into(), name: String::new() };
    let Some(org) = crate::settings::read_settings().org else { return none("none") };
    let wallet = if org.wallet.is_empty() {
        match crate::wallet::active_account() {
            Ok(a) => a.address,
            Err(_) => return none("none"),
        }
    } else {
        org.wallet.clone()
    };
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(c) => c,
        Err(_) => return none("unreachable"),
    };
    let res = match client.get(file_url(&org.domain)).header("Origin", PAGE_ORIGIN).send().await {
        Ok(r) => r,
        Err(_) => return none("unreachable"),
    };
    let status = res.status().as_u16();
    let acao = res.headers().get("access-control-allow-origin").and_then(|v| v.to_str().ok()).map(str::to_owned);
    // 파일은 작다 — 64KB 넘게 읽지 않는다.
    let mut body = Vec::new();
    let mut res = res;
    while let Ok(Some(chunk)) = res.chunk().await {
        body.extend_from_slice(&chunk);
        if body.len() > 65_536 {
            return none("format");
        }
    }
    judge(status, acao.as_deref(), &String::from_utf8_lossy(&body), &wallet)
}

/// 검증 링크 묶음(순수 — 테스트용). `#` 뒤는 서버로 가지 않는다.
fn link_for(
    settle_tx: &str,
    payment_sig: &str,
    chain_id: u64,
    mandate: Option<&crate::agent_shared::SignedNote>,
    receipt: Option<&crate::agent_shared::SignedNote>,
    org: &str,
    biz_cipher: &str,
) -> String {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
    let net = if chain_id == crate::policy::SOLANA_DEVNET_ID { "devnet" } else { "mainnet" };
    let mut url = format!("{VERIFY_PAGE}#tx={settle_tx}&net={net}");
    // `s` = 우리 부분 서명 — 판매자가 말한 정산 tx 가 정말 이 결제인지 페이지가 대조한다(영수증이 없어도).
    let mut bundle = serde_json::json!({ "m": mandate, "r": receipt, "o": org, "s": payment_sig });
    if !biz_cipher.is_empty() {
        bundle["b"] = serde_json::Value::String(biz_cipher.to_string());
    }
    url.push_str("&p=");
    url.push_str(&B64.encode(bundle.to_string()));
    url
}

/// 정산된 결제 한 줄의 Budu Verify 링크를 만든다(정산서·ERP 증빙 링크용, 위임장 캐시 재사용).
pub(crate) fn verify_link_for_entry(
    e: &crate::history::HistoryEntry,
    chain_id: u64,
    org_domain: &str,
    mandate_cache: &mut std::collections::HashMap<String, Option<crate::agent_shared::SignedNote>>,
) -> String {
    if e.status != "settled" || e.settle_tx.is_empty() || !crate::history::is_signature_row(&e.status) {
        return String::new();
    }
    let mandate = if e.mandate.is_empty() {
        None
    } else {
        mandate_cache
            .entry(e.mandate.clone())
            .or_insert_with(|| crate::agents::mandate_note(chain_id, &e.mandate))
            .as_ref()
    };
    let receipt = e.receipt.as_ref().filter(|n| {
        crate::agent_shared::parse_receipt(n).is_some_and(|r| r.settle_tx == e.settle_tx)
    });
    link_for(&e.settle_tx, &e.detail, chain_id, mandate, receipt, org_domain, &e.biz_cipher)
}

/// 결제 내역의 한 줄(지갑 서명 = `detail`) → 웹 검증 링크. 체인에서 정산된 결제만.
#[tauri::command]
pub(crate) fn verify_link(signature: String) -> Result<String, String> {
    let chain_id = crate::chain::active_chain().chain_id;
    let rows = crate::history::get_history(Some(100_000));
    let e = rows
        .iter()
        .find(|e| e.status == "settled" && e.detail == signature && crate::history::is_signature_row(&e.status))
        .ok_or_else(|| ts!("정산된 결제만 검증 링크를 만들 수 있습니다", "Only settled payments have a verification link").to_string())?;
    if e.settle_tx.is_empty() {
        return Err(ts!("정산 tx 를 아직 모릅니다", "The settlement tx isn't known yet").into());
    }
    let mandate = if e.mandate.is_empty() {
        None
    } else {
        Some(crate::agents::mandate_note(chain_id, &e.mandate).ok_or_else(|| {
            tf!("이 결제의 AI 예산({})을 파일에서 찾지 못했습니다", "This payment's mandate ({}) isn't in the file", e.mandate)
        })?)
    };
    // 회사 파일에 적힌 지갑의 결제만 도메인을 싣는다.
    let addr = crate::wallet::active_account().map(|a| a.address).unwrap_or_default();
    let org = crate::settings::read_settings()
        .org
        .filter(|o| !o.wallet.is_empty() && o.wallet == addr)
        .map(|o| o.domain)
        .unwrap_or_default();
    let receipt = e.receipt.as_ref().filter(|n| {
        crate::agent_shared::parse_receipt(n).is_some_and(|r| r.settle_tx == e.settle_tx)
    });
    Ok(link_for(&e.settle_tx, &e.detail, chain_id, mandate.as_ref(), receipt, &org, &e.biz_cipher))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_rules_match_the_web_page() {
        assert_eq!(normalize_domain("https://Dinggi5.GitHub.io/budu/").as_deref(), Some("dinggi5.github.io/budu"));
        assert_eq!(normalize_domain(" haeun.co.kr ").as_deref(), Some("haeun.co.kr"));
        for bad in ["localhost", "a.b:8080", "a.com/../x", "a.com/?q", "http://a.com", "a.com/x y", "", "a..com", "10.0.0.1", "169.254.169.254", "10.0.0.0x1", "127.0.0.0x1"] {
            assert_eq!(normalize_domain(bad), None, "{bad}");
        }
    }

    #[test]
    fn check_judges_file_wallet_and_cors() {
        let body = r#"{"v":1,"name":"부두 팀","wallets":["W1"]}"#;
        let st = |s: u16, a: Option<&str>, b: &str, w: &str| judge(s, a, b, w).state;
        assert_eq!(judge(200, Some("*"), body, "W1"), IdentityCheck { state: "ok".into(), name: "부두 팀".into() });
        assert_eq!(st(200, Some(PAGE_ORIGIN), body, "W1"), "ok");
        assert_eq!(st(200, None, body, "W1"), "cors");
        assert_eq!(st(200, Some("https://evil.example"), body, "W1"), "cors");
        assert_eq!(st(200, Some("*"), body, "W2"), "wallet");
        assert_eq!(st(404, Some("*"), body, "W1"), "missing");
        assert_eq!(st(301, Some("*"), "", "W1"), "redirect");
        assert_eq!(st(200, Some("*"), r#"{"v":2,"name":"a","wallets":["W1"]}"#, "W1"), "format");
        assert_eq!(st(200, Some("*"), r#"{"v":1,"name":"","wallets":["W1"]}"#, "W1"), "format");
        assert_eq!(st(200, Some("*"), "<html>", "W1"), "format");
    }

    #[test]
    fn link_carries_payment_sig_and_bundle() {
        assert!(link_for("TX", "SIG", 103, None, None, "", "").starts_with(&format!("{VERIFY_PAGE}#tx=TX&net=devnet&p=")));
        let n = crate::agent_shared::SignedNote { message: "{}".into(), signer: "S".into(), sig: "G".into() };
        let url = link_for("TX", "SIG", 101, Some(&n), None, "haeun.co.kr", "CIPHER_B64");
        let p = url.split("&p=").nth(1).unwrap();
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
        let j: serde_json::Value = serde_json::from_slice(&B64.decode(p).unwrap()).unwrap();
        assert_eq!(j["o"], "haeun.co.kr");
        assert_eq!(j["m"]["signer"], "S");
        assert!(j["r"].is_null());
        assert_eq!(j["s"], "SIG");
        assert_eq!(j["b"], "CIPHER_B64");
        assert!(j.get("w").is_none(), "계정 이름은 링크에 싣지 않는다");
        assert!(url.contains("net=mainnet"));
    }
}
