// 외부 응답 출처 추적(Taint Tracking) — 최근 외부 응답 본문·교차 출처 리다이렉트에 숨긴 다른 출처
// URL/주소로 연쇄 결제를 유도하는 간접 프롬프트 인젝션을 감지한다.
//
// `x402_fetch` 가 외부 서버에서 받은 응답(무료·유료·캐시)과 리다이렉트 홉에서 다른 출처 URL 의
// origin·솔라나 주소를 추출해 최근 16건(15분)을 메모리와 `~/.budu/taint/` 에 보관한다.
// 이후 402 결제를 요청할 때 대상 origin 이나 수취 주소(`pay_to`)가 다른 출처 응답·리다이렉트에서
// 나왔거나, 최근 다른 출처 응답을 끝까지 검사하지 못했다면 `tainted_from` 을 `PaymentRequest` 에
// 실어 Ed25519 로 서명해 GUI 에 넘긴다. 같은 출처(Same-Origin) 정상 흐름은 제외한다.

use std::collections::VecDeque;
use std::sync::Mutex;

use reqwest::Url;
use serde::{Deserialize, Serialize};

use crate::fetch::FetchedBody;

mod extract;
mod store;

pub(crate) use extract::{extract_references, MAX_SCAN_BYTES};

/// 최근 응답 보관 개수 상한.
pub(super) const MAX_ENTRIES: usize = 16;
/// 출처 오염 기억 수명(15분).
pub(super) const TAINT_TTL_SECS: u64 = 15 * 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct ResponseTaint {
    pub(super) source_origin: String,
    pub(super) at_secs: u64,
    #[serde(default)]
    pub(super) cross_origins: Vec<String>,
    #[serde(default)]
    pub(super) addresses: Vec<String>,
    /// 교차 출처 리다이렉트 홉에서 기록된 항목인가(승인 창 문구 구분용).
    #[serde(default)]
    pub(super) from_redirect: bool,
    /// 스캔 상한(512 KiB)·항목 상한(64건)·저장 지연/읽기 실패로 일부만 검사했으면 true.
    #[serde(default)]
    pub(super) partial: bool,
}

#[derive(Default)]
pub(crate) struct TaintTracker {
    entries: VecDeque<ResponseTaint>,
}

static TRACKER: Mutex<TaintTracker> = Mutex::new(TaintTracker {
    entries: VecDeque::new(),
});

/// `http`/`https` URL 의 표준 origin (`scheme://host[:port]`, 소문자·기본 포트 및 호스트 끝점 제거).
pub fn origin_of_url(u: &Url) -> Option<String> {
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let host = u.host_str()?.trim_end_matches('.');
    if host.is_empty() {
        return None;
    }
    match u.port() {
        Some(p) => Some(format!("{}://{host}:{p}", u.scheme())),
        None => Some(format!("{}://{host}", u.scheme())),
    }
}

impl TaintTracker {
    fn prune(&mut self, now: u64) {
        self.entries.retain(|e| {
            e.at_secs <= now.saturating_add(60) && now.saturating_sub(e.at_secs) <= TAINT_TTL_SECS
        });
        while self.entries.len() > MAX_ENTRIES {
            self.entries.pop_front();
        }
    }

    fn push(&mut self, entry: ResponseTaint, now: u64) {
        self.prune(now);
        if self.entries.len() >= MAX_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    fn merge_persisted(&mut self, disk: Vec<ResponseTaint>, now: u64) {
        self.prune(now);
        for item in disk {
            if !self.entries.iter().any(|e| e == &item) {
                self.entries.push_back(item);
            }
        }
        let mut sorted: Vec<ResponseTaint> = self.entries.drain(..).collect();
        sorted.sort_by_key(|e| e.at_secs);
        if sorted.len() > MAX_ENTRIES {
            let drop = sorted.len() - MAX_ENTRIES;
            sorted.drain(..drop);
        }
        self.entries = sorted.into();
    }

    fn snapshot(&self) -> Vec<ResponseTaint> {
        self.entries.iter().cloned().collect()
    }

    #[cfg(test)]
    pub(crate) fn record_text(
        &mut self,
        source_origin: String,
        text: &str,
        extra_partial: bool,
        now: u64,
    ) {
        let refs = extract_references(text, &source_origin);
        let partial = refs.partial || extra_partial;
        if refs.cross_origins.is_empty() && refs.addresses.is_empty() && !partial {
            return;
        }
        self.push(
            ResponseTaint {
                source_origin,
                at_secs: now,
                cross_origins: refs.cross_origins,
                addresses: refs.addresses,
                from_redirect: false,
                partial,
            },
            now,
        );
    }

    #[cfg(test)]
    pub(crate) fn record_cross_origin(
        &mut self,
        source_origin: String,
        target_origin: String,
        from_redirect: bool,
        now: u64,
    ) {
        if source_origin == target_origin {
            return;
        }
        self.push(
            ResponseTaint {
                source_origin,
                at_secs: now,
                cross_origins: vec![target_origin],
                addresses: Vec::new(),
                from_redirect,
                partial: false,
            },
            now,
        );
    }

    /// 결제 대상 URL(`requested_url` → `hops` → `final_url`) 및 수취 주소(`pay_to`)가
    /// 다른 출처 응답·리다이렉트에서 이어진 연쇄 결제인지 검사한다.
    /// 반환 형식: 본문 일치 `<origin>`, 교차 출처 리다이렉트 `redirect:<origin>`, 미완전 검사 `partial:<origin>`.
    pub(crate) fn check(
        &mut self,
        requested_url: &Url,
        final_url: &Url,
        hops: &[Url],
        pay_to: &str,
        now: u64,
    ) -> Option<String> {
        self.prune(now);
        let req_origin = origin_of_url(requested_url);
        let final_origin = origin_of_url(final_url);

        // 1) 이번 요청 자체가 다른 출처를 거쳐 리다이렉트된 뒤 402 를 낸 경우(a → b → a 포함).
        if let Some(fo) = &final_origin {
            for hop in std::iter::once(requested_url).chain(hops.iter()) {
                if let Some(ho) = origin_of_url(hop) {
                    if ho != *fo {
                        return Some(format!("redirect:{ho}"));
                    }
                }
            }
        }

        let pay_to = pay_to.trim();
        // 2) 최근 외부 응답을 최신순으로 정확 대조 — 같은 출처(Same-Origin) 정상 흐름은 제외.
        for entry in self.entries.iter().rev() {
            let tag = |orig: &str| {
                if entry.from_redirect {
                    format!("redirect:{orig}")
                } else {
                    orig.to_string()
                }
            };
            if let Some(fo) = &final_origin {
                if entry.source_origin != *fo {
                    if entry.cross_origins.iter().any(|o| o == fo) {
                        return Some(tag(&entry.source_origin));
                    }
                    if !pay_to.is_empty() && entry.addresses.iter().any(|a| a == pay_to) {
                        return Some(tag(&entry.source_origin));
                    }
                }
            }
            if let Some(ro) = &req_origin {
                if entry.source_origin != *ro && entry.cross_origins.iter().any(|o| o == ro) {
                    return Some(tag(&entry.source_origin));
                }
            }
        }

        // 3) 스캔 상한·항목 상한·저장 지연 등으로 일부만 검사한 다른 출처 응답이 최근에 있었으면 닫힌 쪽.
        if let Some(fo) = &final_origin {
            for entry in self.entries.iter().rev() {
                if entry.partial && entry.source_origin != *fo {
                    return Some(format!("partial:{}", entry.source_origin));
                }
            }
        }
        None
    }
}

fn push_and_persist(entries_to_add: Vec<ResponseTaint>, now: u64) {
    if entries_to_add.is_empty() {
        return;
    }
    let path = store::store_path();
    let disk = path
        .as_deref()
        .map(|p| store::load_in(p, now))
        .unwrap_or_default();
    let snapshot = {
        let mut g = TRACKER.lock().unwrap_or_else(|e| e.into_inner());
        g.merge_persisted(disk, now);
        for e in entries_to_add {
            g.push(e, now);
        }
        g.snapshot()
    };
    if let Some(p) = path {
        store::save_in(&p, &snapshot);
    }
}

/// 외부 응답 본문(파일 저장 텍스트·저장 지연 포함)을 **잠금 밖에서** 파싱해 기록한다.
pub fn record_response(source_url: &Url, body: &FetchedBody) {
    let Some(source_origin) = origin_of_url(source_url) else {
        return;
    };
    let mut combined = body.text.clone();
    let mut extra_partial = body.save_pending;

    // 100K 자를 넘어 파일로 저장된 텍스트 응답도 상한(512 KiB)까지 읽는다.
    // 읽기에 실패하거나 상한을 넘기면 `partial = true` 로 남겨 후속 교차 출처 결제를 보수적으로 막는다.
    if !body.saved_file.is_empty() {
        let ct = body.content_type.as_str();
        let text_like = ct.is_empty() || crate::fetch::is_textual(ct);
        if text_like {
            match std::fs::File::open(&body.saved_file) {
                Ok(mut f) => {
                    use std::io::Read as _;
                    let mut buf = Vec::new();
                    match f.by_ref().take((MAX_SCAN_BYTES + 1) as u64).read_to_end(&mut buf) {
                        Ok(_) => {
                            if buf.len() > MAX_SCAN_BYTES {
                                extra_partial = true;
                                buf.truncate(MAX_SCAN_BYTES);
                            }
                            combined = String::from_utf8_lossy(&buf).into_owned();
                        }
                        Err(_) => extra_partial = true,
                    }
                }
                Err(_) => extra_partial = true,
            }
        }
    }

    // 파싱은 전역 잠금 밖에서 수행한다.
    let refs = extract_references(&combined, &source_origin);
    let partial = refs.partial || extra_partial;
    if refs.cross_origins.is_empty() && refs.addresses.is_empty() && !partial {
        return;
    }
    let now = crate::payment::now_secs();
    push_and_persist(
        vec![ResponseTaint {
            source_origin,
            at_secs: now,
            cross_origins: refs.cross_origins,
            addresses: refs.addresses,
            from_redirect: false,
            partial,
        }],
        now,
    );
}

/// 차단된 3xx 리다이렉트가 다른 출처를 가리킨 경우 출처를 기록해 후속 연쇄 결제를 잡는다.
pub fn record_redirect(source_url: &Url, location: &str) {
    let Some(source_origin) = origin_of_url(source_url) else {
        return;
    };
    let Ok(target) = source_url.join(location) else {
        return;
    };
    let Some(target_origin) = origin_of_url(&target) else {
        return;
    };
    if source_origin == target_origin {
        return;
    }
    let now = crate::payment::now_secs();
    push_and_persist(
        vec![ResponseTaint {
            source_origin,
            at_secs: now,
            cross_origins: vec![target_origin],
            addresses: Vec::new(),
            from_redirect: true,
            partial: false,
        }],
        now,
    );
}

/// 일반 GET 이 따라간 리다이렉트 홉 목록(`requested_url` → 중간 홉 → `final_url`)에서
/// 모든 교차 출처 이동을 기록한다(예: A → B 무료 응답 뒤 B 결제 시 A 출처 경고).
pub fn record_redirect_chain(chain: &[Url]) {
    let now = crate::payment::now_secs();
    let mut out = Vec::new();
    for pair in chain.windows(2) {
        if let (Some(from), Some(to)) = (origin_of_url(&pair[0]), origin_of_url(&pair[1])) {
            if from != to {
                out.push(ResponseTaint {
                    source_origin: from,
                    at_secs: now,
                    cross_origins: vec![to],
                    addresses: Vec::new(),
                    from_redirect: true,
                    partial: false,
                });
            }
        }
    }
    push_and_persist(out, now);
}

/// 결제 요청 직전 호출 — 교차 출처 연쇄 결제이면 원인 출처를 정리해 돌려준다.
pub fn check_payment(
    requested_url: &Url,
    final_url: &Url,
    hops: &[Url],
    pay_to: &str,
) -> Option<String> {
    let now = crate::payment::now_secs();
    let disk = store::store_path()
        .as_deref()
        .map(|p| store::load_in(p, now))
        .unwrap_or_default();
    let mut g = TRACKER.lock().unwrap_or_else(|e| e.into_inner());
    g.merge_persisted(disk, now);
    g.check(requested_url, final_url, hops, pay_to, now)
        .map(|s| crate::policy::clip_tainted_from(&s))
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests;
