// 유사 주소 경고 — 아는 주소와 앞뒤 글자만 닮은 **다른** 주소(주소 포이즈닝)를 알아본다.
//
// 지갑 화면은 주소를 `AbCd…WxYz` 처럼 줄여 보인다. 공격자는 내가 쓰던 주소와 앞뒤 서너 글자가 같은 주소를 만들어
// 소액을 보내 내역에 끼워 넣거나(다음에 내역에서 복사해 쓰게), 판매자의 받는 주소 자리에 내민다.
// 판정은 이 PC 에 있는 것만, 지금 네트워크의 것만 본다 — 화이트리스트, 결제·송금한 적 있는 주소, 내 계정과 연결한 금고 주소.
// 늘 켜져 있고 설정이 없다.
// 세 곳이 같은 판정을 쓴다: 결제 승인(`ipc/risk.rs` — 자율 결제를 세우고 창에 경고), 직접 보내기, 화이트리스트 등록.

use serde::Serialize;

/// 한쪽만 맞아도 닮은 것으로 보는 글자 수(앞 또는 뒤).
const EDGE: usize = 4;
/// 앞뒤가 함께 맞을 때 — 앞에서부터 이어 맞은 글자와 뒤에서부터 이어 맞은 글자를 합쳐 이만큼이면 닮은 것으로 본다
/// (앞 3 + 뒤 2, 앞 2 + 뒤 3, 앞 3 + 뒤 3). 화면이 주소를 앞 4자…뒤 4자로 줄여 보여, 양 끝이 이만큼 같으면 같은 주소로 읽힌다.
const BOTH: usize = 5;

/// 닮은 «아는 주소» 하나 — `source` = "own"(내 계정) | "vault"(연결한 금고) | "trusted"(화이트리스트) | "sent"(보낸 적 있음) | "paid"(결제한 적 있음).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Lookalike {
    pub(crate) known: String,
    pub(crate) source: &'static str,
}

fn same_run<'a>(a: impl Iterator<Item = &'a u8>, b: impl Iterator<Item = &'a u8>) -> usize {
    a.zip(b).take_while(|(x, y)| x.eq_ignore_ascii_case(y)).count()
}

/// 두 주소가 **다른 주소인데 닮았으면** 닮은 정도(앞뒤로 같은 글자 수의 합). 같은 주소거나 안 닮았으면 None.
/// 대소문자는 접어서 본다 — 솔라나 주소는 대소문자가 다르면 다른 주소인데 눈에는 같은 글자로 읽힌다.
/// 기준: 앞에서부터 4자 이상 또는 뒤에서부터 4자 이상이 이어서 같거나, 앞뒤를 합쳐 5자 이상 같다(앞 3 + 뒤 2 등).
/// 한쪽 3자만으로는 우연히도 흔해서 뺀다(아는 주소가 수백 개면 처음 보는 주소 백에 하나꼴로 걸린다).
pub(crate) fn resemblance(a: &str, b: &str) -> Option<usize> {
    let (a, b) = (a.trim().as_bytes(), b.trim().as_bytes());
    if a == b || a.is_empty() || b.is_empty() {
        return None;
    }
    let head = same_run(a.iter(), b.iter());
    // 뒤에서 세는 글자는 앞에서 센 글자와 겹치지 않게(대소문자만 다른 주소는 앞에서 끝까지 센다).
    let rest = a.len().min(b.len()) - head;
    let tail = same_run(a.iter().rev(), b.iter().rev()).min(rest);
    (head >= EDGE || tail >= EDGE || head + tail >= BOTH).then_some(head + tail)
}

/// `known`(주소, 출처) 가운데 `addr` 와 가장 닮은 것. `addr` 가 그 안에 **그대로** 있으면 아는 주소라 None.
pub(crate) fn closest(addr: &str, known: &[(String, &'static str)]) -> Option<Lookalike> {
    let addr = addr.trim();
    if addr.is_empty() || known.iter().any(|(k, _)| k.trim() == addr) {
        return None;
    }
    known
        .iter()
        .filter_map(|(k, source)| resemblance(addr, k).map(|score| (score, k, *source)))
        // 가장 닮은 것, 같으면 먼저 나온 출처(내 계정 → 금고 → 화이트리스트 → 송금 → 결제).
        .fold(None, |best: Option<(usize, &String, &'static str)>, x| match best {
            Some(b) if b.0 >= x.0 => Some(b),
            _ => Some(x),
        })
        .map(|(_, k, source)| Lookalike { known: k.trim().to_string(), source })
}

/// 이 체인에서 이 지갑이 아는 주소 모음 — 내 계정 · 연결한 금고 · 화이트리스트 · 보낸 주소 · 결제한 주소(`paid`).
/// 화이트리스트 · 보낸 기록 · 결제 내역 · 금고 설정은 네트워크별 파일이라 다른 네트워크에서 쓰던 주소는 여기 없다.
/// 못 읽는 것은 건너뛴다 — 경고는 읽힌 것만으로 낸다(결제 내역을 못 읽는 경우는 `ipc/risk.rs` 가 따로 사람에게 넘긴다).
fn known_addrs(paid: &[crate::history::Paid]) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = Vec::new();
    if let Ok(w) = crate::wallet::read_encrypted() {
        out.extend(w.accounts().into_iter().map(|a| (a.address, "own")));
    }
    out.extend(crate::vault::get_vault_config().map(|c| (c.vault, "vault")));
    let chain = crate::chain::active_chain().chain_id;
    out.extend(crate::trusted::read_trusted_for(chain).unwrap_or_default().into_iter().map(|a| (a, "trusted")));
    out.extend(crate::send::sent_tos().into_iter().map(|a| (a, "sent")));
    out.extend(paid.iter().map(|p| (p.to.clone(), "paid")));
    out
}

/// `addr` 가 아는 주소와 닮은 다른 주소면 그 아는 주소. 아는 주소 그대로거나 닮은 것이 없으면 None.
/// `paid` = 이미 읽어 둔 결제 내역(`history::paid_everywhere`) — 판정 한 번에 내역을 두 번 읽지 않게.
pub(crate) fn lookalike_among(addr: &str, paid: &[crate::history::Paid]) -> Option<Lookalike> {
    closest(addr, &known_addrs(paid))
}

/// `addr` 가 아는 주소 가운데 **자기 말고 다른** 주소와 닮았는가 — `addr` 자신이 이미 아는 주소여도 본다.
/// 자동 학습(`ipc::address_warned`)이 쓴다: 경고를 보고 한 번 결제한 닮은 주소는 승인 창에서는 아는 주소가 되지만,
/// 화이트리스트에 저절로 들어가지는 않게.
pub(crate) fn resembles_known(addr: &str, paid: &[crate::history::Paid]) -> bool {
    known_addrs(paid).iter().any(|(k, _)| resemblance(addr, k).is_some())
}

/// `lookalike_among` 과 같되 결제 내역도 여기서 읽는다(못 읽으면 나머지 모음만으로).
pub(crate) fn lookalike_of(addr: &str) -> Option<Lookalike> {
    lookalike_among(addr, &crate::history::paid_everywhere().unwrap_or_default())
}

/// 화면용 — 보내기 확인 단계와 화이트리스트 등록이 묻는다. 주소(공개 정보)만 오간다.
/// 내역 파일을 통째로 읽으므로 화면 스레드가 아닌 곳에서 돈다(`async`).
#[tauri::command(async)]
pub(crate) fn check_lookalike(to: String) -> Option<Lookalike> {
    lookalike_of(&to)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINE: &str = "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU";

    /// 닮음 기준 — 앞 4자 / 뒤 4자 / 앞뒤 합쳐 5자. 같은 주소·한쪽 3자·앞뒤 합쳐 4자·전혀 다른 주소는 아니다.
    /// 대소문자만 다른 주소는 닮은 주소다.
    #[test]
    fn resemblance_needs_four_on_one_side_or_five_across_both() {
        let r = |b: &str| resemblance(MINE, b);
        assert_eq!(r(MINE), None, "같은 주소");
        assert_eq!(r(&format!("  {MINE} ")), None, "앞뒤 공백만 다른 것은 같은 주소");
        assert_eq!(r("7xKXQq9vN1mYcR4sPz8LwE2hGdFa6TbUoJiV3nMkHyBx"), Some(4), "앞 4자");
        assert_eq!(r("9bQmVn3LrT8cYxW2sPdF6hGjKaE4uZoN1iMBtRgAsU"), Some(4), "뒤 4자(길이가 달라도)");
        assert_eq!(r("7xKQq9vN1mYcR4sPz8LwE2hGdFa6TbUoJiV3nMkHyAsU"), Some(6), "앞 3자 + 뒤 3자");
        assert_eq!(r("7xKQq9vN1mYcR4sPz8LwE2hGdFa6TbUoJiV3nMkHyBsU"), Some(5), "앞 3자 + 뒤 2자");
        assert_eq!(r("7xQq9vN1mYcR4sPz8LwE2hGdFa6TbUoJiV3nMkHyBAsU"), Some(5), "앞 2자 + 뒤 3자");
        assert_eq!(r("7xQq9vN1mYcR4sPz8LwE2hGdFa6TbUoJiV3nMkHyBxsU"), None, "앞 2자 + 뒤 2자");
        assert_eq!(r("7Qq9vN1mYcR4sPz8LwE2hGdFa6TbUoJiV3nMkHyBxAsU"), None, "앞 1자 + 뒤 3자");
        assert_eq!(r("7xKQq9vN1mYcR4sPz8LwE2hGdFa6TbUoJiV3nMkHyBxW"), None, "앞 3자만");
        assert_eq!(r("9bQmVn3LrT8cYxW2sPdF6hGjKaE4uZoN1iMBtRgHyAsU"), None, "뒤 3자만");
        assert_eq!(r("4vMsoUT2BWatFweudnQM1xedRLfJgJ7hswhcpz4xgBTy"), None, "전혀 다른 주소");
        // 대소문자만 다른 주소 — 솔라나에선 다른 주소다(보내면 돈이 사라질 수 있다).
        assert_eq!(r(&MINE.replace("gAsU", "gasu")), Some(MINE.len()));
        assert_eq!(r("7XKXqq9vN1mYcR4sPz8LwE2hGdFa6TbUoJiV3nMkHyBx"), Some(4), "앞 4자, 대소문자 접음");
        assert_eq!(r(""), None);
    }

    /// 아는 주소 그대로면 경고하지 않고, 닮은 것이 여럿이면 가장 닮은 것을 고른다.
    #[test]
    fn closest_skips_known_and_picks_the_most_similar() {
        let known = vec![
            ("4vMsoUT2BWatFweudnQM1xedRLfJgJ7hswhcpz4xgBTy".to_string(), "own"),
            ("7xKXQq9vN1mYcR4sPz8LwE2hGdFa6TbUoJiV3nMkHyBx".to_string(), "sent"),
            (MINE.to_string(), "trusted"),
        ];
        assert_eq!(closest(MINE, &known), None, "아는 주소 그대로");
        let fake = "7xKXtg9vN1mYcR4sPz8LwE2hGdFa6TbUoJiV3nMkgAsU";
        assert_eq!(closest(fake, &known), Some(Lookalike { known: MINE.into(), source: "trusted" }));
        assert_eq!(closest("9bQmVn3LrT8cYxW2sPdF6hGjKaE4uZoN1iMBtRgHyAsU", &known), None, "닮은 것 없음");
        assert_eq!(closest(fake, &[]), None, "아는 주소가 없으면 경고도 없다");
        assert_eq!(closest("  ", &known), None);
    }

    /// 아는 주소 모음 — 화이트리스트와 결제한 적 있는 주소를 읽어 닮은 주소를 잡고, 그 주소로 결제한 뒤에는 아는 주소가 된다.
    #[test]
    fn lookalike_reads_whitelist_and_past_payments() {
        let _d = crate::store::test_dir::use_temp("lookalike");
        let chain = crate::chain::active_chain().chain_id;
        let trusted = "Fq3LwT8cYxW2sPdF6hGjKaE4uZoN1iMBtRg9bQmVn7Kd";
        crate::trusted::replace_trusted_for(chain, &[trusted.to_string()]).unwrap();
        let fake = "Fq3LpZ5mXvR7nB2kJ9hT4cW8sYdG6aE1uQoNiMtVn7Kd";
        assert_eq!(check_lookalike(fake.into()), Some(Lookalike { known: trusted.into(), source: "trusted" }));
        assert_eq!(check_lookalike(trusted.into()), None);
        // 결제한 적 있는 주소와 닮은 주소.
        let seller = "Hs8RtK2mVn5LwQ9cYxP3dF7hGjBaE6uZoN4iMBtW1eXr";
        crate::history::log_attempt_for_agent("USDC", seller, "0.01", "settled", "", "https://lookalike.example/a", "", "", "");
        let near = "Hs8RzN6pXvQ3nB8kJ2hT5cW9sYdG7aE4uQoNiMtW1eXr";
        assert_eq!(check_lookalike(near.into()), Some(Lookalike { known: seller.into(), source: "paid" }));
        // 사람이 확인하고 그 주소로 결제한 뒤에는 아는 주소다.
        let paid = || crate::history::paid_everywhere().unwrap();
        assert!(resembles_known(near, &paid()), "아직 결제하지 않은 닮은 주소");
        crate::history::log_attempt_for_agent("USDC", near, "0.01", "settled", "", "https://lookalike.example/b", "", "", "");
        assert_eq!(check_lookalike(near.into()), None);
        // 그래도 «다른 아는 주소와 닮은 주소» 라는 사실은 남는다(자동 학습이 본다). 닮은 것이 없는 아는 주소는 아니다.
        assert!(resembles_known(near, &paid()));
        assert!(resembles_known(seller, &paid()), "닮은 쌍의 다른 쪽도");
        assert!(!resembles_known(trusted, &paid()));
    }
}
