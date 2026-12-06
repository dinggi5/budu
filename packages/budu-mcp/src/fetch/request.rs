// x402_fetch 가 보내는 HTTP 요청(method · headers · JSON body) 조립.
//
// 첫 요청과 결제 헤더를 실은 재요청이 같은 `FetchRequest` 덩이를 `apply` 하나로 조립한다.

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE};
use reqwest::Method;

use crate::{tf, ts};

/// 보낼 JSON body 상한(바이트). 유료 API 요청 body 는 보통 수백 바이트다.
pub const MAX_REQUEST_BODY_BYTES: usize = 256 * 1024;

/// 호출자가 지정할 수 없는 헤더(소문자). 결제 헤더는 지갑이 붙이고, 연결·길이 헤더는 HTTP 클라이언트가 정한다.
const RESERVED_HEADERS: &[&str] = &[
    "payment-signature",
    "x-payment",
    "payment-required",
    "payment-response",
    "x-payment-response",
    // 위임장 헤더(`flow.rs MANDATE_HEADER`)도 지갑이 붙인다 — 호출자가 넣으면 판매자가 받는 위임장이 두 장이 된다.
    "x-budu-mandate",
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authorization",
    "te",
    "trailer",
    "upgrade",
    "expect",
    // 압축 해제 기능을 켜지 않은 클라이언트라, 압축된 응답을 받으면 돈을 내고 깨진 본문을 받는다.
    "accept-encoding",
];

/// 허용하는 method. 이 밖의 값은 막는다(HEAD 는 본문이 없어 결제할 대상이 없다).
const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE"];

/// 한 번 정하면 첫 요청·결제 재요청·증거 재제출이 **같은 값으로** 쓰는 요청.
#[derive(Clone, Debug, PartialEq)]
pub struct FetchRequest {
    pub method: Method,
    /// 호출자가 준 헤더(검증 끝난 값). body 가 있고 Content-Type 을 안 줬으면 `application/json` 이 여기 들어 있다.
    pub headers: Vec<(HeaderName, HeaderValue)>,
    /// 직렬화한 JSON body(바이트 그대로 두 요청에 싣는다).
    pub body: Option<Vec<u8>>,
}

impl Default for FetchRequest {
    fn default() -> Self {
        Self::get()
    }
}

impl FetchRequest {
    /// 인자 없는 GET — 예전 x402_fetch 와 같다.
    pub fn get() -> Self {
        Self {
            method: Method::GET,
            headers: Vec::new(),
            body: None,
        }
    }

    /// 도구 인자에서 만든다. 못 읽는 값은 **막는다**(빼고 보내면 승인한 것과 다른 요청이 나간다).
    pub fn build(
        method: Option<&str>,
        headers: &[(String, String)],
        body: Option<&serde_json::Value>,
    ) -> Result<Self, String> {
        let method = match method {
            None => Method::GET,
            Some(m) => {
                let up = m.trim().to_ascii_uppercase();
                if !METHODS.contains(&up.as_str()) {
                    return Err(tf!(
                        "method 는 GET·POST·PUT·PATCH·DELETE 중 하나여야 해요: {m:?}",
                        "method must be one of GET, POST, PUT, PATCH, DELETE: {m:?}"
                    ));
                }
                Method::from_bytes(up.as_bytes()).map_err(|_| {
                    tf!(
                        "method 를 읽지 못했어요: {m:?}",
                        "Couldn't read the method: {m:?}"
                    )
                })?
            }
        };

        let body = match body {
            None | Some(serde_json::Value::Null) => None,
            Some(v @ serde_json::Value::Object(_)) => {
                if method == Method::GET {
                    return Err(ts!(
                        "GET 요청엔 body 를 실을 수 없어요. body 를 보내려면 method 를 POST 등으로 지정하세요.",
                        "A GET request can't carry a body. Set method (for example POST) to send one."
                    )
                    .into());
                }
                let bytes = serde_json::to_vec(v).map_err(|e| {
                    tf!(
                        "body 를 JSON 으로 만들지 못했어요: {e}",
                        "Couldn't serialize the body as JSON: {e}"
                    )
                })?;
                if bytes.len() > MAX_REQUEST_BODY_BYTES {
                    return Err(tf!(
                        "body 가 너무 커요({} 바이트, 최대 {}).",
                        "The body is too large ({} bytes, max {}).",
                        bytes.len(),
                        MAX_REQUEST_BODY_BYTES
                    ));
                }
                Some(bytes)
            }
            Some(_) => {
                return Err(ts!(
                    "body 는 JSON 객체({ ... })여야 해요.",
                    "body must be a JSON object ({ ... })."
                )
                .into())
            }
        };

        let mut out: Vec<(HeaderName, HeaderValue)> = Vec::new();
        for (k, v) in headers {
            let name = HeaderName::from_bytes(k.trim().as_bytes()).map_err(|_| {
                tf!(
                    "헤더 이름을 읽지 못했어요: {k:?}",
                    "Invalid header name: {k:?}"
                )
            })?;
            if RESERVED_HEADERS.contains(&name.as_str()) {
                return Err(tf!(
                    "이 헤더는 지갑이 정해요 — 빼고 다시 요청하세요: {}",
                    "This header is set by the wallet — leave it out and try again: {}",
                    name.as_str()
                ));
            }
            if out.iter().any(|(n, _)| *n == name) {
                return Err(tf!(
                    "같은 헤더가 두 번 왔어요: {}",
                    "The same header was given twice: {}",
                    name.as_str()
                ));
            }
            let value = HeaderValue::from_str(v.trim()).map_err(|_| {
                tf!(
                    "헤더 값을 읽지 못했어요({}): 줄바꿈·제어 문자는 넣을 수 없어요.",
                    "Invalid value for header {}: no line breaks or control characters.",
                    name.as_str()
                )
            })?;
            out.push((name, value));
        }
        if body.is_some() && !out.iter().any(|(n, _)| *n == CONTENT_TYPE) {
            out.push((CONTENT_TYPE, HeaderValue::from_static("application/json")));
        }

        Ok(Self {
            method,
            headers: out,
            body,
        })
    }

    /// 예전과 같은 「인자 없는 GET」인가 — 그때만 첫 요청이 리다이렉트를 따라간다(flow.rs).
    pub fn is_plain_get(&self) -> bool {
        self.method == Method::GET && self.headers.is_empty() && self.body.is_none()
    }

    /// 요청을 조립한다 — **첫 요청과 결제 재요청이 이 함수 하나로 만들어진다.**
    pub fn apply(&self, client: &reqwest::Client, url: &str) -> reqwest::RequestBuilder {
        let mut headers = HeaderMap::new();
        for (n, v) in &self.headers {
            headers.insert(n.clone(), v.clone());
        }
        let mut b = client.request(self.method.clone(), url).headers(headers);
        if let Some(body) = &self.body {
            b = b.body(body.clone());
        }
        b
    }
}
