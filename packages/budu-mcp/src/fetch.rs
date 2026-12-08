// x402_fetch 가 보내는 요청과 받은 응답.
//
// 요청: method·headers·JSON body 를 한 덩이(`FetchRequest`)로 만든다. **첫 요청과 결제 헤더를 실은 재요청이 같은
// 덩이를 쓴다** — 사람이 승인한 결제는 「이 요청」에 대한 값이라, 재요청이 다른 method·body 로 나가면 서명한 것과
// 다른 걸 산다. 덩이를 두 번 만들지 않고 `apply` 하나로 두 요청을 조립하는 게 그 보장이다.
//
// 응답: 글자(JSON·텍스트)는 예전처럼 본문으로, 이미지·PDF 같은 바이너리는 파일로 저장하고 경로를 돌려준다.
// 작은 이미지는 MCP image content 로도 붙인다(main.rs). 글자라도 표시 상한을 넘으면 전체를 파일로 남긴다 —
// 돈을 내고 받은 응답이 잘려서 사라지면 안 된다.

use std::path::{Path, PathBuf};

use reqwest::header::CONTENT_TYPE;

mod request;
mod save;
pub use request::*;
pub use save::*;
use crate::{tf, ts};

/// 받는 응답 상한(바이트) — 이걸 넘으면 그 자리에서 읽기를 멈춘다(메모리 보호). 이미지 생성 결과(수 MB)가 들어갈 크기.
pub const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;

/// 표시용 본문 문자 상한 — 에이전트/터미널 컨텍스트 보호. 넘으면 전체는 파일로 남긴다.
pub const MAX_BODY_CHARS: usize = 100_000;

/// MCP image content 로 붙일 이미지 상한(원본 바이트). base64 로 약 4/3 배가 된다. 넘으면 파일만.
pub const MAX_INLINE_IMAGE_BYTES: usize = 3 * 1024 * 1024;

/// MCP image content 로 붙일 이미지.
#[derive(Clone, Debug, PartialEq)]
pub struct InlineImage {
    pub mime: String,
    pub data: Vec<u8>,
}

/// 받은 응답 — 글자 본문 + (있으면) 저장한 파일·붙일 이미지.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FetchedBody {
    /// AI/터미널에 보여 줄 글자. 바이너리면 저장 위치를 알리는 한 줄.
    pub text: String,
    /// 응답의 Content-Type(소문자, 파라미터 제외). 없으면 빈 값.
    pub content_type: String,
    /// 응답 크기(바이트, 읽은 만큼).
    pub bytes: usize,
    /// 파일로 저장했으면 그 경로. 빈 값 = 저장 안 함.
    pub saved_file: String,
    /// 저장이 기다림 상한(`SAVE_WAIT`) 안에 안 끝났을 때 **쓰고 있던 경로**.
    /// 결과가 먼저 나가도 파일은 뒤에 여기 생긴다 — 이게 없으면 뒤늦게 저장된 파일을 아무도 못 찾는다.
    pub saving_file: String,
    /// 남겨야 할 내용(바이너리 전체·잘린 글자의 전체)을 파일로 못 남겼다 — 받은 바이트는 이 호출과 함께
    /// 사라진다. 결제 뒤라면 다시 받으려면 또 결제해야 하니 `deliver` 가 알림을 붙인다.
    pub save_failed: bool,
    /// 작은 이미지면 MCP image content 로 붙일 원본.
    pub image: Option<InlineImage>,
    /// 본문을 끝까지 받지 못했다(연결 끊김·시간 초과). 받은 만큼만 `text`/`saved_file` 에 있다.
    pub incomplete: bool,
    /// 저장이 `SAVE_WAIT` 안에 안 끝나 결과가 먼저 나갔다 — 남겼는지 **모른다**. «내용 받음» 신호를 붙이지 않는다
    /// (못 받았다고 단정하지도 않는다).
    pub save_pending: bool,
    /// 받은 바이트 전체의 SHA-256(hex) — 조달 영수증에 싣는다. 끝까지 못 받았으면 받은 만큼의 해시다(그땐 영수증을 안 만든다).
    pub sha256: String,
    /// 긴 JSON 본문을 표시 상한(`MAX_BODY_CHARS`)으로 자르기 전에 추출한 `{"meta_receipt": ...}` 조각.
    pub meta_receipt_raw: Option<String>,
    /// 비텍스트(바이너리·비UTF-8) 응답 여부 — Content-Type 이 비어도 출처 추적(`taint`)이 `partial` 로 기록한다.
    pub binary: bool,
}

impl FetchedBody {
    /// 글자 본문만 있는 응답(테스트·오류 표시용).
    pub fn text(s: impl Into<String>) -> Self {
        Self {
            text: s.into(),
            ..Self::default()
        }
    }
}

/// 응답 본문을 스트리밍으로 읽되 누적이 상한을 넘으면 즉시 멈춘다(Content-Length 없는 응답도 전량 버퍼링 안 함).
/// 반환: (읽은 바이트, 상한을 넘어 잘렸는지).
pub async fn read_limited(resp: reqwest::Response, cap: usize) -> Result<(Vec<u8>, bool), String> {
    match read_partial(resp, cap).await {
        (buf, truncated, None) => Ok((buf, truncated)),
        (_, _, Some(e)) => Err(e),
    }
}

/// `read_limited` 와 같되, 중간에 끊겨도 **받은 만큼을 버리지 않는다**(결제 뒤 응답용). 세 번째 값 = 끊긴 이유.
async fn read_partial(mut resp: reqwest::Response, cap: usize) -> (Vec<u8>, bool, Option<String>) {
    let mut buf: Vec<u8> = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if buf.len() + chunk.len() > cap {
                    buf.extend_from_slice(&chunk[..cap - buf.len()]);
                    return (buf, true, None);
                }
                buf.extend_from_slice(&chunk);
            }
            Ok(None) => return (buf, false, None),
            Err(e) => {
                return (
                    buf,
                    false,
                    Some(tf!("본문 읽기 실패: {e}", "Couldn't read the body: {e}")),
                )
            }
        }
    }
}

/// 파일 저장을 기다리는 상한. macOS 가 다운로드 폴더 접근 권한을 묻는 동안 결과가 묶이지 않게 한다.
const SAVE_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// 응답을 읽어 `FetchedBody` 로. **실패해도 Err 를 내지 않는다** — 결제 뒤에 부르는 자리라, 여기서 Err 가 나가면
/// 「돈은 나갔는데 결과가 오류」가 된다. 읽기·저장 실패는 글자 본문에 적는다.
pub async fn read_response(resp: reqwest::Response) -> FetchedBody {
    let content_type = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(mime_of)
        .unwrap_or_default();
    let (bytes, truncated, read_err) = read_partial(resp, MAX_RESPONSE_BYTES).await;
    let sha256 = {
        use sha2::Digest as _;
        crate::agent_shared::hex(&sha2::Sha256::digest(&bytes))
    };
    // 파일 저장(20초 상한)이 늦어져 `late_save_body` 로 빠지더라도 서명·요약에 필요한 최소 `meta_receipt` 는 미리 확보한다.
    let pre_meta = (!truncated)
        .then(|| extract_meta_receipt_slice(&content_type, &bytes))
        .flatten();
    // 파일 쓰기는 막힐 수 있는 일이라(권한 창) 따로 돌리고 오래 기다리지 않는다.
    let ct = content_type.clone();
    let len = bytes.len();
    let trying: Trying = Default::default();
    let t = trying.clone();
    let mut body = match tokio::time::timeout(
        SAVE_WAIT,
        tokio::task::spawn_blocking(move || classify_tracked(ct, bytes, truncated, Some(&t))),
    )
    .await
    {
        Ok(Ok(b)) => b,
        _ => {
            let mut b = late_save_body(
                content_type,
                len,
                trying.lock().ok().and_then(|g| g.clone()),
            );
            // 상한에서 끊긴 응답이면 저장이 늦어도 재결제 경고는 그대로 가야 한다.
            b.incomplete = truncated;
            b.save_pending = true;
            b
        }
    };
    body.sha256 = sha256;
    if body.meta_receipt_raw.is_none() {
        body.meta_receipt_raw = pre_meta;
    }
    if let Some(e) = read_err {
        body.incomplete = true;
        body.text.push_str(&tf!(
            "\n…(응답을 끝까지 받지 못했어요: {e})",
            "\n…(the response didn't arrive in full: {e})"
        ));
    }
    body
}

/// 저장이 `SAVE_WAIT` 안에 안 끝났을 때의 결과. 쓰던 경로를 알면 「끝나면 여기 생긴다」를 말하고
/// `saving_file` 에 싣는다 — 저장 작업은 멈추지 않고 뒤에서 계속 돈다.
fn late_save_body(content_type: String, len: usize, trying: Option<PathBuf>) -> FetchedBody {
    let Some(path) = trying else {
        return FetchedBody {
            text: tf!(
                "({len} 바이트를 받았는데 파일 저장이 끝나지 않았어요. macOS 가 다운로드 폴더 접근을 묻고 있으면 허용해 주세요.)",
                "(Received {len} bytes, but saving the file didn't finish. If macOS is asking for access to the Downloads folder, allow it.)"
            ),
            content_type,
            bytes: len,
            ..FetchedBody::default()
        };
    };
    // 지금 폴더가 거절되면 다음 폴더에 **같은 이름**으로 쓴다(`save_bytes`) — 그 자리도 알려 준다.
    let shown = path.display().to_string();
    let name = path.file_name().map(PathBuf::from).unwrap_or_default();
    let dirs = download_dirs();
    let later: Vec<String> = dirs
        .iter()
        .skip_while(|d| !path.starts_with(d))
        .skip(1)
        .map(|d| d.join(&name).display().to_string())
        .collect();
    let mut text = tf!(
        "({len} 바이트를 받았어요. 파일 저장이 아직 안 끝났어요 — 끝나면 여기 생겨요: {shown}. macOS 가 다운로드 폴더 접근을 묻고 있으면 허용해 주세요.",
        "(Received {len} bytes. Saving the file hasn't finished yet — when it does, it will be at: {shown}. If macOS is asking for access to the Downloads folder, allow it."
    );
    if let Some(alt) = later.first() {
        text.push_str(&tf!(
            " 거절하면 여기 저장해요: {alt}",
            " If access is denied, it goes here instead: {alt}"
        ));
    }
    text.push(')');
    FetchedBody {
        text,
        content_type,
        bytes: len,
        saving_file: shown,
        ..FetchedBody::default()
    }
}

/// 읽은 바이트를 글자/파일/이미지로 나눈다(네트워크 없이 테스트할 수 있게 따로 둔다).
pub fn classify(content_type: String, bytes: Vec<u8>, truncated: bool) -> FetchedBody {
    classify_tracked(content_type, bytes, truncated, None)
}

/// 표시 상한(`MAX_BODY_CHARS`) 절단·파일 저장 지연에 영향받지 않도록 서명에 필요한 최소 `meta_receipt` 필드만 추린다.
/// `sources` 배열이 16 KiB 를 넘더라도 `has_sample`·`raw_captured` 판정만 반영하고 본 배열은 덜어내 유실을 막는다.
fn extract_meta_receipt_slice(content_type: &str, bytes: &[u8]) -> Option<String> {
    if content_type != "application/json" {
        return None;
    }
    let full = std::str::from_utf8(bytes).ok()?;
    if !full.contains("\"meta_receipt\"") {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(full).ok()?;
    let meta = val.get("meta_receipt")?.as_object()?;
    let sources_arr = meta.get("sources").and_then(|v| v.as_array());
    let has_sample = meta.get("has_sample").and_then(|v| v.as_bool()).unwrap_or(false)
        || meta.get("source").and_then(|v| v.as_str()) == Some("sample")
        || sources_arr.is_some_and(|arr| {
            arr.iter()
                .any(|it| it.get("source").and_then(|s| s.as_str()) == Some("sample"))
        });
    let top_raw = match meta.get("raw_captured") {
        None => true,
        Some(serde_json::Value::Bool(b)) => *b,
        Some(_) => false,
    };
    let sub_not_raw = sources_arr.is_some_and(|arr| {
        arr.iter()
            .any(|it| it.get("raw_captured").and_then(|b| b.as_bool()) == Some(false))
    });
    let mut compact = serde_json::Map::new();
    for k in ["source_hash", "source", "provider", "collected_at", "verify_url"] {
        if let Some(v) = meta.get(k) {
            compact.insert(k.to_string(), v.clone());
        }
    }
    compact.insert("has_sample".to_string(), serde_json::Value::Bool(has_sample));
    compact.insert(
        "raw_captured".to_string(),
        serde_json::Value::Bool(top_raw && !sub_not_raw),
    );
    if let Some(arr) = meta.get("attestations").and_then(|v| v.as_array()) {
        compact.insert(
            "attestations".to_string(),
            serde_json::Value::Array(arr.iter().take(8).cloned().collect()),
        );
    }
    let wrapped = serde_json::json!({ "meta_receipt": compact }).to_string();
    (wrapped.len() <= 16_384).then_some(wrapped)
}

fn non_utf8_charset(content_type: &str) -> bool {
    content_type.split(';').skip(1).any(|p| {
        let Some((k, v)) = p.split_once('=') else { return false };
        if !k.trim().eq_ignore_ascii_case("charset") { return false; }
        let cs = v.trim().trim_matches('"').trim_matches('\'');
        !cs.is_empty() && !matches!(cs.to_ascii_lowercase().as_str(), "utf-8" | "utf8" | "us-ascii" | "ascii")
    })
}

fn classify_tracked(content_type: String, bytes: Vec<u8>, truncated: bool, trying: Option<&Trying>) -> FetchedBody {
    let len = bytes.len();
    let valid_utf8 = std::str::from_utf8(&bytes).is_ok();
    let textual = if content_type.is_empty() { valid_utf8 } else { is_textual(&content_type) };

    if textual {
        let opaque_encoding = !valid_utf8 || non_utf8_charset(&content_type);
        let meta_receipt_raw = (!truncated)
            .then(|| extract_meta_receipt_slice(&content_type, &bytes))
            .flatten();
        let full = String::from_utf8_lossy(&bytes).into_owned();
        let over_chars = full.chars().count() > MAX_BODY_CHARS;
        let mut text = if over_chars { full.chars().take(MAX_BODY_CHARS).collect() } else { full };
        let mut saved_file = String::new();
        let mut save_failed = false;
        if over_chars || truncated {
            if truncated {
                text.push_str(&tf!(
                    "\n…(응답이 {}MB를 넘어 거기까지만 받았어요)",
                    "\n…(the response was over {} MB — only that much was read)",
                    MAX_RESPONSE_BYTES / (1024 * 1024)
                ));
            }
            match save_bytes(&bytes, extension_for(&content_type), trying) {
                Ok(p) => {
                    saved_file = p.display().to_string();
                    text.push_str(&tf!(
                        "\n…(본문이 길어 잘랐어요 — 받은 전체는 파일에 있어요: {saved_file})",
                        "\n…(body truncated — everything received is in this file: {saved_file})"
                    ));
                }
                Err(e) => {
                    save_failed = true;
                    text.push_str(&tf!(
                        "\n…(본문이 길어 잘랐어요. 전체를 파일로 남기지 못했어요: {e})",
                        "\n…(body truncated, and saving the full body failed: {e})"
                    ))
                }
            }
        }
        return FetchedBody {
            text, content_type, bytes: len, saved_file, saving_file: String::new(), save_failed,
            image: None, incomplete: truncated, save_pending: false, sha256: String::new(),
            meta_receipt_raw, binary: opaque_encoding,
        };
    }

    let shown_type = if content_type.is_empty() {
        "application/octet-stream".to_string()
    } else {
        content_type.clone()
    };
    // 상한을 넘은 바이너리는 앞부분만으로는 쓸 수 없다 — 저장하지 않고 그렇게 말한다.
    if truncated {
        return FetchedBody {
            text: tf!(
                "({shown_type} 응답이 {}MB를 넘어 받지 못했어요.)",
                "(The {shown_type} response was over {} MB, so it wasn't kept.)",
                MAX_RESPONSE_BYTES / (1024 * 1024)
            ),
            content_type,
            bytes: len,
            incomplete: true,
            binary: true,
            ..FetchedBody::default()
        };
    }
    let image =
        (inline_image_mime(&content_type) && len <= MAX_INLINE_IMAGE_BYTES).then(|| InlineImage {
            mime: content_type.clone(),
            data: bytes.clone(),
        });
    let (text, saved_file, save_failed) = match save_bytes(&bytes, extension_for(&content_type), trying) {
        Ok(p) => {
            let path = p.display().to_string();
            (
                tf!(
                    "({shown_type} · {len} 바이트 — 파일로 저장했어요: {path})",
                    "({shown_type} · {len} bytes — saved to: {path})"
                ),
                path,
                false,
            )
        }
        Err(e) => (
            tf!(
                "({shown_type} · {len} 바이트 — 파일로 저장하지 못했어요: {e})",
                "({shown_type} · {len} bytes — couldn't save it to a file: {e})"
            ),
            String::new(),
            true,
        ),
    };
    FetchedBody {
        text,
        content_type,
        bytes: len,
        saved_file,
        saving_file: String::new(),
        save_failed,
        image,
        incomplete: false,
        save_pending: false,
        sha256: String::new(),
        meta_receipt_raw: None,
        binary: true,
    }
}

#[cfg(test)]
mod tests;
