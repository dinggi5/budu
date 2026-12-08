// 유사 주소 경고(Address Poisoning 탐지) — 토글 없이 기본 상시 활성.
//
// 로컬 주소 코퍼스(내 계정 주소 · 화이트리스트 · 과거 결제 주소 · 과거 직접 송금 주소)와 대조해
// 앞 3자 이상·뒤 3자 이상이 겹치거나(대소문자 무시) 같은 길이에서 1~2글자만 다른 유사 주소를 탐지한다.
// 화이트리스트 등록 · 직접 송금 · 결제 승인 창 3곳에서 경고와 글자 비교 UI 를 띄우고,
// 자율 결제(전역 한도 · 프로젝트 예산)는 유사 주소가 감지되거나 코퍼스를 읽지 못하면 사람 승인으로 넘긴다.

use std::collections::HashMap;

use serde::Serialize;

use crate::chain::{active_chain, chain_by_id};
use crate::i18n::tf;
use crate::solana::parse_pubkey;

const MIN_EDGE_MATCH: usize = 3;
const MAX_TYPO_DIFF: usize = 2;
const MAX_MATCHES: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CorpusEntry {
    pub(crate) address: String,
    /// 출처: "account" | "whitelist" | "payment" | "send"
    pub(crate) source: &'static str,
    /// 부가 이름(내 계정 이름 또는 과거 결제 호스트). 없으면 빈 문자열.
    pub(crate) label: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct SimilarMatch {
    pub(crate) address: String,
    pub(crate) source: &'static str,
    pub(crate) label: String,
    pub(crate) prefix_match: usize,
    pub(crate) suffix_match: usize,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct SimilarCheck {
    pub(crate) matches: Vec<SimilarMatch>,
    pub(crate) unreadable: bool,
}

fn source_rank(source: &str) -> u8 {
    match source {
        "account" => 0,
        "whitelist" => 1,
        "payment" => 2,
        "send" => 3,
        _ => 4,
    }
}

/// Base58 디코딩 전에 길이를 먼저 거른다 — 비정상적으로 긴 입력이 UI 스레드에서 디코더를 점유하지 않게.
pub(crate) fn looks_like_pubkey(s: &str) -> bool {
    let t = s.trim();
    (32..=44).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// 두 솔라나 주소가 주소 오염(Address Poisoning) 또는 오타로 의심될 만큼 유사한지 판정한다.
/// 정확히 같은 주소는 `None` — 다른 주소이면서 앞 3자·뒤 3자 이상 일치(대소문자 무시, 앞·뒤 독립 계산)하거나
/// 같은 길이에서 1~2글자만 다르면 `(앞 일치 수, 뒤 일치 수)` 를 돌려준다.
pub(crate) fn similarity(candidate: &str, known: &str) -> Option<(usize, usize)> {
    let a = candidate.trim();
    let b = known.trim();
    if a.is_empty() || b.is_empty() || a == b {
        return None;
    }
    if !looks_like_pubkey(a)
        || !looks_like_pubkey(b)
        || parse_pubkey(a).is_none()
        || parse_pubkey(b).is_none()
    {
        return None;
    }
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let pre = ab
        .iter()
        .zip(bb.iter())
        .take_while(|(x, y)| x.eq_ignore_ascii_case(y))
        .count();
    // 앞·뒤를 독립적으로 센다 — 대소문자만 여러 곳 바뀐 주소에서 `pre == len` 이어도 뒤 일치가 0 이 되지 않게.
    let suf = ab
        .iter()
        .rev()
        .zip(bb.iter().rev())
        .take_while(|(x, y)| x.eq_ignore_ascii_case(y))
        .count();
    if pre >= MIN_EDGE_MATCH && suf >= MIN_EDGE_MATCH {
        return Some((pre, suf));
    }
    if ab.len() == bb.len() {
        let diff = ab.iter().zip(bb.iter()).filter(|(x, y)| x != y).count();
        if diff <= MAX_TYPO_DIFF {
            return Some((pre, suf));
        }
    }
    None
}

/// 코퍼스에서 `candidate` 와 유사한 기존 주소 목록을 찾아 최대 `MAX_MATCHES` 개 돌려준다(순수 함수).
pub(crate) fn find_similar_in(candidate: &str, corpus: &[CorpusEntry]) -> Vec<SimilarMatch> {
    let cand = candidate.trim();
    if !looks_like_pubkey(cand) || parse_pubkey(cand).is_none() {
        return Vec::new();
    }
    // 같은 주소가 여러 출처에 있으면 우선순위가 높은 출처(내 계정 > 화이트리스트 > 결제 > 송금)로 합친다.
    let mut best: HashMap<&str, &CorpusEntry> = HashMap::new();
    for e in corpus {
        let addr = e.address.trim();
        if addr.is_empty() || addr == cand {
            continue;
        }
        match best.get(addr) {
            None => {
                best.insert(addr, e);
            }
            Some(prev) => {
                let r_new = source_rank(e.source);
                let r_prev = source_rank(prev.source);
                if r_new < r_prev || (r_new == r_prev && prev.label.is_empty() && !e.label.is_empty()) {
                    best.insert(addr, e);
                }
            }
        }
    }
    let mut matches: Vec<SimilarMatch> = best
        .into_values()
        .filter_map(|e| {
            let (pre, suf) = similarity(cand, &e.address)?;
            Some(SimilarMatch {
                address: e.address.trim().to_string(),
                source: e.source,
                label: e.label.clone(),
                prefix_match: pre,
                suffix_match: suf,
            })
        })
        .collect();
    matches.sort_by(|a, b| {
        (b.prefix_match + b.suffix_match)
            .cmp(&(a.prefix_match + a.suffix_match))
            .then_with(|| source_rank(a.source).cmp(&source_rank(b.source)))
            .then_with(|| a.address.cmp(&b.address))
    });
    matches.truncate(MAX_MATCHES);
    matches
}

fn host_of(url: &str) -> String {
    reqwest::Url::parse(url.trim())
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default()
}

fn clean_label(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string()
}

/// 지정한 체인의 로컬 주소 코퍼스를 모은다. 반환 = `(항목 목록, 일부 파일을 읽지 못했는지)`.
fn collect_corpus(
    chain_id: u64,
    extra_account: Option<u32>,
    extra_trusted: Option<&[String]>,
) -> (Vec<CorpusEntry>, bool) {
    let mut entries = Vec::new();
    let mut unreadable = false;

    // 1) 내 계정 주소 + 계정별 결제/송금 기록을 읽을 계정 목록.
    let mut accounts: Vec<(u32, String)> = Vec::new();
    match crate::wallet::read_encrypted() {
        Ok(w) => {
            for acc in w.accounts() {
                let addr = acc.address.trim().to_string();
                let raw_label = clean_label(&acc.label);
                let label = if raw_label.is_empty() {
                    tf!("계정 {}", "Account {}", acc.index + 1)
                } else {
                    raw_label
                };
                if !addr.is_empty() {
                    entries.push(CorpusEntry {
                        address: addr.clone(),
                        source: "account",
                        label,
                    });
                }
                accounts.push((acc.index, addr));
            }
        }
        Err(_) => {
            if crate::settings::wallet_exists() {
                unreadable = true;
            }
        }
    }
    if let Some(idx) = extra_account {
        if !accounts.iter().any(|(i, _)| *i == idx) {
            accounts.push((idx, String::new()));
        }
    }

    // 2) 화이트리스트(해당 체인 디스크 + 설정 보호 서명 원본 — 디스크에서 빠진 원본도 유사 비교에 남긴다).
    match crate::trusted::read_trusted_for(chain_id) {
        Ok(addrs) => {
            for addr in addrs {
                entries.push(CorpusEntry {
                    address: addr,
                    source: "whitelist",
                    label: String::new(),
                });
            }
        }
        Err(_) => unreadable = true,
    }
    if let Some(sealed_addrs) = extra_trusted {
        for addr in sealed_addrs {
            entries.push(CorpusEntry {
                address: addr.clone(),
                source: "whitelist",
                label: String::new(),
            });
        }
    }

    // 3) 과거 결제(history + archive 전체) + 4) 과거 직접 송금(sol_sends).
    for (idx, owner) in &accounts {
        let (list, part_unreadable) = crate::history::paid_addresses_for(chain_id, *idx, owner);
        if part_unreadable {
            unreadable = true;
        }
        for (to, resource) in list {
            entries.push(CorpusEntry {
                address: to,
                source: "payment",
                label: clean_label(&host_of(&resource)),
            });
        }
        match crate::send::sent_addresses_for(chain_id, *idx) {
            Ok(list) => {
                for to in list {
                    entries.push(CorpusEntry {
                        address: to,
                        source: "send",
                        label: String::new(),
                    });
                }
            }
            Err(()) => unreadable = true,
        }
    }

    (entries, unreadable)
}

/// 자율 결제(전역 한도 · 프로젝트 예산) 문 — 유사 주소가 발견되거나 코퍼스 파일을 읽지 못하면 사람 승인으로 넘긴다.
/// `extra_trusted` 로 설정 보호에 서명된 화이트리스트 원본을 함께 넘겨 디스크 삭제 우회를 막는다.
pub(crate) fn autopay_needs_human_with(to: &str, extra_trusted: Option<&[String]>) -> bool {
    let chain_id = active_chain().chain_id;
    let account = crate::wallet::active_account_index();
    let (corpus, unreadable) = collect_corpus(chain_id, Some(account), extra_trusted);
    unreadable || !find_similar_in(to, &corpus).is_empty()
}

pub(crate) fn autopay_needs_human(to: &str) -> bool {
    autopay_needs_human_with(to, None)
}

/// 화이트리스트 등록 · 직접 송금 · 결제 승인 창이 부르는 유사 주소 검사.
#[tauri::command]
pub(crate) fn check_similar_address(
    address: String,
    chain_id: Option<u64>,
    account: Option<u32>,
) -> SimilarCheck {
    if !looks_like_pubkey(&address) {
        return SimilarCheck { matches: Vec::new(), unreadable: false };
    }
    let chain = chain_id
        .and_then(chain_by_id)
        .map(|c| c.chain_id)
        .unwrap_or_else(|| active_chain().chain_id);
    let (corpus, unreadable) = collect_corpus(chain, account, None);
    let matches = find_similar_in(&address, &corpus);
    SimilarCheck { matches, unreadable }
}

#[cfg(test)]
mod tests;
