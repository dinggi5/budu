// 비즈니스 데이터 암호화 첨부 — 선박명·B/L·인보이스·API 파라미터 같은 기밀이 온체인 평문 Memo 로
// 노출되지 않도록 SHA-256 해시(난수 솔트 포함) 또는 X25519 공개키 암호화(HKDF-SHA256 + AES-256-GCM)로
// 감싸 온체인 기록하고, Budu Verify(docs/verifier/biz.js)에서 복호화 키 보유자만 원문을 열람할 수 있게 한다.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine as _;
use curve25519_dalek::montgomery::MontgomeryPoint;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize as _, Zeroizing};

use crate::agent_shared::{hex, mandate_hash, MEMO_PREFIX};

pub const PUB_PREFIX: &str = "budu-x25519-pub:";
pub const SEC_PREFIX: &str = "budu-x25519-sec:";

/// 비즈니스 메타데이터 평문 상한(UTF-8 바이트).
pub const MAX_BIZ_PLAINTEXT_BYTES: usize = 2048;
/// 온체인 SPL Memo 에 인라인으로 싣는 `budu:` 메모 상한 — `svm_x402::MAX_MEMO_BYTES`(256B)와 동일.
/// 이를 넘는 X25519 암호문은 온체인에 암호문 SHA-256 해시(`:xh:`)를 싣고 암호문 본문은 검증 링크 번들로 전달한다.
pub const MAX_ONCHAIN_BIZ_MEMO_BYTES: usize = 256;

const X25519_BASEPOINT: MontgomeryPoint = MontgomeryPoint([
    9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0,
]);

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BizAttachment<'a> {
    /// `budu:<m|->:<nonce32>:h:<sha256_64>` — 평문 대신 난수 솔트 SHA-256 해시만 온체인 기록.
    Hash(&'a str),
    /// `budu:<m|->:<nonce32>:x:<enc_b64>` — X25519 + AES-256-GCM 암호문 전체를 온체인 기록.
    EncryptedInline(&'a str),
    /// `budu:<m|->:<nonce32>:xh:<sha256_64>` — 대용량 X25519 암호문의 SHA-256 해시를 온체인 기록.
    EncryptedHash(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedBuduMemo<'a> {
    pub mandate_hash: Option<&'a str>,
    pub nonce: &'a str,
    pub biz: Option<BizAttachment<'a>>,
}

fn is_hex_len(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_b64url(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// 비즈니스 메타데이터 검증 — 조용히 잘라내거나 바꾸지 않고 원문 바이트를 그대로 유지한다.
/// 상한(2,048B) 초과나 BiDi·제어문자(`\n`·`\t` 제외, `\r` 포함)가 섞이면 공백 전용 입력이라도 거절한다.
/// (`\r` 을 막아 HTML `<textarea>` 의 CRLF→LF 정규화로 인한 해시 불일치를 원천 차단한다.)
pub fn validate_biz_meta(s: &str) -> Result<&str, &'static str> {
    if s.len() > MAX_BIZ_PLAINTEXT_BYTES {
        return Err("biz_meta exceeds 2048 UTF-8 bytes");
    }
    if s.chars().any(|c| crate::policy::is_hidden_char(c) && !matches!(c, '\n' | '\t')) {
        return Err("biz_meta contains disallowed control or bidi characters");
    }
    if s.trim().is_empty() {
        return Ok("");
    }
    Ok(s)
}

/// X25519 개인키 32바이트 → 공개키 32바이트 (RFC 7748).
pub fn public_from_secret(sk: &[u8; 32]) -> [u8; 32] {
    X25519_BASEPOINT.mul_clamped(*sk).to_bytes()
}

/// 감사·재무팀용 새 X25519 키 쌍 생성. 반환 = `(공개키 문자열, 개인키 문자열)`.
pub fn generate_keypair() -> (String, String) {
    use aes_gcm::aead::rand_core::RngCore as _;
    let mut sk = Zeroizing::new([0u8; 32]);
    aes_gcm::aead::OsRng.fill_bytes(&mut *sk);
    let pk = public_from_secret(&sk);
    (format_public_key(&pk), format_secret_key(&sk))
}

pub fn format_public_key(pk: &[u8; 32]) -> String {
    format!("{PUB_PREFIX}{}", B64.encode(pk))
}

pub fn format_secret_key(sk: &[u8; 32]) -> String {
    format!("{SEC_PREFIX}{}", B64.encode(sk))
}

/// Curve25519 u-좌표 정규 범위(`[0, 2^255 - 19)`) 검사 — 상위 비트 255 가 켜져 있거나 `>= p` 이면
/// 수신자가 `public_from_secret` 으로 복원한 정규 공개키와 HKDF salt 가 달라져 영구 복호화 불가가 된다.
fn is_canonical_field_elem(arr: &[u8; 32]) -> bool {
    if arr[31] & 0x80 != 0 {
        return false;
    }
    if arr[31] < 0x7f {
        return true;
    }
    if arr[1..31].iter().any(|&b| b != 0xff) {
        return true;
    }
    arr[0] < 0xed
}

/// `budu-x25519-pub:<base64url>`(또는 32바이트 bare base64url) 파싱.
/// 개인키 접두·비정규 인코딩(상위 비트/`>= p`)·전부 0 키·저위수(low-order) Curve25519 점은 저장·서명 전에 거절한다.
pub fn parse_public_key(s: &str) -> Option<[u8; 32]> {
    let t = s.trim();
    if t.starts_with(SEC_PREFIX) {
        return None;
    }
    let body = t.strip_prefix(PUB_PREFIX).unwrap_or(t);
    let bytes = B64.decode(body).ok()?;
    let arr: [u8; 32] = bytes.try_into().ok()?;
    if !is_canonical_field_elem(&arr)
        || arr == [0u8; 32]
        || MontgomeryPoint(arr).mul_clamped([9u8; 32]).to_bytes() == [0u8; 32]
    {
        return None;
    }
    Some(arr)
}

/// `budu-x25519-sec:<base64url>`(또는 32바이트 bare base64url) 파싱. 공개키 접두·전부 0 키는 거절.
pub fn parse_secret_key(s: &str) -> Option<[u8; 32]> {
    let t = s.trim();
    if t.starts_with(PUB_PREFIX) {
        return None;
    }
    let body = t.strip_prefix(SEC_PREFIX).unwrap_or(t);
    let bytes = B64.decode(body).ok()?;
    let arr: [u8; 32] = bytes.try_into().ok()?;
    (arr != [0u8; 32]).then_some(arr)
}

/// 난수 솔트 포함 SHA-256 해시(`budu.biz.v1:<nonce>:<plaintext>`).
/// 같은 선박명·B/L 이 다른 결제에 쓰여도 온체인 해시가 서로 달라 상관관계를 추론할 수 없다.
pub fn biz_hash(nonce: &str, plaintext: &str) -> Option<String> {
    if nonce.is_empty() || plaintext.is_empty() || plaintext.len() > MAX_BIZ_PLAINTEXT_BYTES {
        return None;
    }
    let mut h = Sha256::new();
    h.update(b"budu.biz.v1:");
    h.update(nonce.as_bytes());
    h.update(b":");
    h.update(plaintext.as_bytes());
    Some(hex(&h.finalize()))
}

/// 대용량 X25519 암호문(`enc_b64`)의 온체인 약속 해시(`:xh:`).
pub fn cipher_hash(enc_b64: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"budu.biz.x25519.ct.v1:");
    h.update(enc_b64.as_bytes());
    hex(&h.finalize())
}

/// RFC 5869 HKDF-SHA256 (32바이트 출력) — WebCrypto `deriveKey("HKDF", "SHA-256")` 와 바이트 단위 동일.
fn hkdf_sha256_32(ikm: &[u8; 32], salt: &[u8], info: &[u8]) -> Zeroizing<[u8; 32]> {
    let mut extract = <HmacSha256 as Mac>::new_from_slice(salt).expect("hmac key");
    extract.update(ikm);
    let mut raw_prk = extract.finalize().into_bytes();
    let mut prk = Zeroizing::new([0u8; 32]);
    prk.copy_from_slice(&raw_prk);
    raw_prk.as_mut_slice().zeroize();

    let mut expand = <HmacSha256 as Mac>::new_from_slice(&*prk).expect("hmac prk");
    expand.update(info);
    expand.update(&[1u8]);
    let mut raw_okm = expand.finalize().into_bytes();
    let mut out = Zeroizing::new([0u8; 32]);
    out.copy_from_slice(&raw_okm);
    raw_okm.as_mut_slice().zeroize();
    out
}

/// X25519 + HKDF-SHA256 + AES-256-GCM 암호화(결정적 테스트·벡터 생성용 내부 함수).
pub fn seal_x25519_with(
    recipient_pk: &[u8; 32],
    mandate_tag: &str,
    nonce: &str,
    plaintext: &str,
    ephemeral_sk: &[u8; 32],
    iv: &[u8; 12],
) -> Result<String, &'static str> {
    if plaintext.is_empty() || plaintext.len() > MAX_BIZ_PLAINTEXT_BYTES || nonce.is_empty() {
        return Err("invalid plaintext or nonce");
    }
    let epk = public_from_secret(ephemeral_sk);
    let ss = Zeroizing::new(MontgomeryPoint(*recipient_pk).mul_clamped(*ephemeral_sk).to_bytes());
    if *ss == [0u8; 32] {
        return Err("low-order x25519 key");
    }
    let mut salt = [0u8; 64];
    salt[..32].copy_from_slice(&epk);
    salt[32..].copy_from_slice(recipient_pk);
    let info = format!("budu.biz.x25519.v1:{nonce}");
    let key = hkdf_sha256_32(&ss, &salt, info.as_bytes());
    let aad = format!("budu.biz.x25519.v1:{nonce}:{mandate_tag}");
    let cipher = Aes256Gcm::new_from_slice(&*key).map_err(|_| "aes key")?;
    let ct = cipher
        .encrypt(
            Nonce::from_slice(iv),
            Payload { msg: plaintext.as_bytes(), aad: aad.as_bytes() },
        )
        .map_err(|_| "encrypt failed")?;
    let mut blob = Vec::with_capacity(32 + 12 + ct.len());
    blob.extend_from_slice(&epk);
    blob.extend_from_slice(iv);
    blob.extend_from_slice(&ct);
    Ok(B64.encode(&blob))
}

/// X25519 공개키 암호화 — 매 호출마다 새 임시 키(`epk`)와 12바이트 IV 를 OS CSPRNG 로 생성한다.
pub fn seal_x25519(
    recipient_pk: &[u8; 32],
    mandate_tag: &str,
    nonce: &str,
    plaintext: &str,
) -> Result<String, &'static str> {
    use aes_gcm::aead::rand_core::RngCore as _;
    let mut esk = Zeroizing::new([0u8; 32]);
    let mut iv = [0u8; 12];
    aes_gcm::aead::OsRng.fill_bytes(&mut *esk);
    aes_gcm::aead::OsRng.fill_bytes(&mut iv);
    seal_x25519_with(recipient_pk, mandate_tag, nonce, plaintext, &esk, &iv)
}

/// X25519 개인키 복호화 — AAD(nonce·mandate_tag)와 GCM 인증 태그를 검증한 뒤 UTF-8 원문을 돌려준다.
pub fn open_x25519(
    recipient_sk: &[u8; 32],
    mandate_tag: &str,
    nonce: &str,
    enc_b64: &str,
) -> Result<String, &'static str> {
    let blob = B64.decode(enc_b64).map_err(|_| "bad base64")?;
    if blob.len() < 32 + 12 + 16 {
        return Err("ciphertext too short");
    }
    let epk: [u8; 32] = blob[..32].try_into().unwrap();
    let iv: [u8; 12] = blob[32..44].try_into().unwrap();
    let ct = &blob[44..];
    let recipient_pk = public_from_secret(recipient_sk);
    let ss = Zeroizing::new(MontgomeryPoint(epk).mul_clamped(*recipient_sk).to_bytes());
    if *ss == [0u8; 32] {
        return Err("low-order x25519 key");
    }
    let mut salt = [0u8; 64];
    salt[..32].copy_from_slice(&epk);
    salt[32..].copy_from_slice(&recipient_pk);
    let info = format!("budu.biz.x25519.v1:{nonce}");
    let key = hkdf_sha256_32(&ss, &salt, info.as_bytes());
    let aad = format!("budu.biz.x25519.v1:{nonce}:{mandate_tag}");
    let cipher = Aes256Gcm::new_from_slice(&*key).map_err(|_| "aes key")?;
    let pt = cipher
        .decrypt(Nonce::from_slice(&iv), Payload { msg: ct, aad: aad.as_bytes() })
        .map_err(|_| "decrypt failed")?;
    String::from_utf8(pt).map_err(|_| "invalid utf8")
}

/// SHA-256 해시 모드 온체인 메모 생성: `budu:<m32|->:<nonce32>:h:<sha256_64>`.
pub fn build_hash_memo(mandate_msg: Option<&str>, nonce32: &str, plaintext: &str) -> Option<String> {
    if !is_hex_len(nonce32, 32) {
        return None;
    }
    let h = biz_hash(nonce32, plaintext)?;
    let mtag = mandate_msg.map(mandate_hash).unwrap_or_else(|| "-".into());
    Some(format!("{MEMO_PREFIX}{mtag}:{nonce32}:h:{h}"))
}

/// X25519 암호화 모드 온체인 메모 생성.
/// 상한(`MAX_ONCHAIN_BIZ_MEMO_BYTES`) 안이면 암호문 전체를 온체인(`:x:`)에 싣고 `None` 을,
/// 상한을 넘으면 암호문 해시(`:xh:`)를 온체인에 싣고 검증 링크용 암호문 `Some(enc_b64)` 를 돌려준다.
pub fn build_x25519_memo(
    mandate_msg: Option<&str>,
    nonce32: &str,
    recipient_pk: &[u8; 32],
    plaintext: &str,
) -> Result<(String, Option<String>), &'static str> {
    if !is_hex_len(nonce32, 32) {
        return Err("invalid nonce");
    }
    let mtag = mandate_msg.map(mandate_hash).unwrap_or_else(|| "-".into());
    let enc_b64 = seal_x25519(recipient_pk, &mtag, nonce32, plaintext)?;
    let inline = format!("{MEMO_PREFIX}{mtag}:{nonce32}:x:{enc_b64}");
    if inline.len() <= MAX_ONCHAIN_BIZ_MEMO_BYTES {
        Ok((inline, None))
    } else {
        let ch = cipher_hash(&enc_b64);
        Ok((format!("{MEMO_PREFIX}{mtag}:{nonce32}:xh:{ch}"), Some(enc_b64)))
    }
}

/// `budu:` 온체인 메모 파싱 — 기존 `budu:<m32>:<n32>` 와 1.5.3 비즈니스 첨부(`:h:`, `:x:`, `:xh:`) 모두 지원.
pub fn parse_budu_memo(memo: &str) -> Option<ParsedBuduMemo<'_>> {
    let rest = memo.strip_prefix(MEMO_PREFIX)?;
    let mut parts = rest.split(':');
    let m_raw = parts.next()?;
    let nonce = parts.next()?;
    if !is_hex_len(nonce, 32) {
        return None;
    }
    let mandate_hash = if m_raw == "-" {
        None
    } else if is_hex_len(m_raw, 32) {
        Some(m_raw)
    } else {
        return None;
    };
    let Some(kind) = parts.next() else {
        // 기존 `budu:<m32>:<n32>` 형식은 위임장 해시가 반드시 있어야 한다.
        return mandate_hash.map(|_| ParsedBuduMemo { mandate_hash, nonce, biz: None });
    };
    let val = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let biz = match kind {
        "h" if is_hex_len(val, 64) => BizAttachment::Hash(val),
        "x" if is_b64url(val) => BizAttachment::EncryptedInline(val),
        "xh" if is_hex_len(val, 64) => BizAttachment::EncryptedHash(val),
        _ => return None,
    };
    Some(ParsedBuduMemo { mandate_hash, nonce, biz: Some(biz) })
}

#[cfg(test)]
mod tests;
