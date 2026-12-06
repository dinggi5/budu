// 지갑 암호 — Argon2id 키 유도와 wallet.enc 암호화·복호화.

use super::*;

/// Argon2id 작업 버퍼 — 드랍 시(정상·오류 경로 모두) 모든 블록을 0으로 덮는다.
struct ZeroBlocks(Vec<argon2::Block>);

impl Drop for ZeroBlocks {
    fn drop(&mut self) {
        use zeroize::Zeroize as _;
        for b in &mut self.0 {
            b.zeroize();
        }
    }
}

/// 비번 + 솔트 + 명시적 Argon2id 파라미터로 32바이트 대칭키를 유도한다.
/// Zeroizing 반환 — 어느 경로로 드랍돼도(틀린 비번 early-return 포함) 메모리에서 0으로 지워진다.
pub(super) fn derive_key(
    password: &str,
    salt: &[u8],
    m: u32,
    t: u32,
    p: u32,
) -> Result<Zeroizing<[u8; 32]>, String> {
    use argon2::{Algorithm, Block, Params, Version};
    // 파일에 적힌 비용을 그대로 믿지 않는다 — `kdf_m` 이 터무니없이 크면 Argon2 가 그만큼을
    // 한 번에 할당하다 오류를 돌려주기 전에 프로세스가 죽는다. 우리가 쓰는 v2·v3 값보다 넉넉히 위에서 끊는다.
    if m > KDF_M_MAX || t > KDF_T_MAX || p > KDF_P_MAX {
        return Err(ts!(
            "지갑 파일의 암호 설정이 비정상적으로 큽니다. 파일이 손상됐을 수 있습니다 — 복구 문구로 복원하십시오.",
            "The wallet file's key-derivation settings are abnormally large. The file may be damaged — restore from your recovery phrase."
        )
        .into());
    }
    let params = Params::new(m, t, p, Some(32)).map_err(|e| {
        tf!(
            "KDF 파라미터 오류: {e}",
            "Key-derivation parameters are invalid: {e}"
        )
    })?;
    let mut blocks = ZeroBlocks(vec![Block::new(); params.block_count()]);
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(password.as_bytes(), salt, &mut *key, &mut blocks.0)
        .map_err(|e| tf!("키 유도 실패: {e}", "Couldn't derive the key: {e}"))?;
    Ok(key)
}

/// v4 = v3 + **설정 보호 표시**. 암호문을 이 글자(AES-GCM 추가 인증 데이터)에 묶는다 — 비밀번호 없이는 v4 를 만들 수도,
/// v4 에서 표시만 떼어 낼 수도 없다(평문 `version` 칸을 3 으로 고쳐도 복호화가 AAD 로 다시 시도해 표시를 알아본다).
/// 설정 보호(`seal_store`)가 «보호 기록이 없다» 를 «처음» 과 «누가 지웠다» 로 가르는 데 쓴다. 옛 빌드(1.3.1 이하)는
/// v4 를 못 연다 — v2→v3 처럼 앞으로만 올라가는 형식이다(복구 문구로는 언제든 복원된다).
const WALLET_AAD_V4: &[u8] = b"budu.wallet.v4.settings-protected";

/// 니모닉을 비번으로 암호화해서 저장용 구조체로 만든다 (파라미터 지정 — 테스트가 v2 재현용으로도 사용).
pub(super) fn encrypt_with(
    phrase: &str,
    address: &str,
    password: &str,
    version: u32,
    m: u32,
    t: u32,
    p: u32,
) -> Result<EncryptedWallet, String> {
    encrypt_inner(phrase, address, password, version, m, t, p, None)
}

#[allow(clippy::too_many_arguments)]
fn encrypt_inner(
    phrase: &str,
    address: &str,
    password: &str,
    version: u32,
    m: u32,
    t: u32,
    p: u32,
    aad: Option<&[u8]>,
) -> Result<EncryptedWallet, String> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);

    let key = derive_key(password, &salt, m, t, p)?;
    let cipher = Aes256Gcm::new_from_slice(&*key)
        .map_err(|e| tf!("암호기 생성 실패: {e}", "Couldn't set up encryption: {e}"))?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = match aad {
        Some(aad) => cipher.encrypt(nonce, aes_gcm::aead::Payload { msg: phrase.as_bytes(), aad }),
        None => cipher.encrypt(nonce, phrase.as_bytes()),
    }
    .map_err(|e| tf!("암호화 실패: {e}", "Encryption failed: {e}"))?;

    Ok(EncryptedWallet {
        version,
        address: address.to_string(),
        salt: B64.encode(salt),
        nonce: B64.encode(nonce_bytes),
        ciphertext: B64.encode(ciphertext),
        backed_up: false,
        kdf_m: m,
        kdf_t: t,
        kdf_p: p,
        accounts: Vec::new(),
        active: 0,
    })
}

/// 니모닉을 비번으로 암호화한다 — 강화 KDF(v3). 설정 보호 표시는 `encrypt_protected`.
pub(super) fn encrypt_wallet(phrase: &str, address: &str, password: &str) -> Result<EncryptedWallet, String> {
    encrypt_with(phrase, address, password, 3, KDF_M_V3, KDF_T_V3, KDF_P_V3)
}

/// v4 — 설정 보호를 한 번 세운 지갑(`WALLET_AAD_V4`).
pub(super) fn encrypt_protected(phrase: &str, address: &str, password: &str) -> Result<EncryptedWallet, String> {
    encrypt_inner(phrase, address, password, 4, KDF_M_V3, KDF_T_V3, KDF_P_V3, Some(WALLET_AAD_V4))
}

/// 암호화된 지갑에서 니모닉을 복호화한다. 비번이 틀리면 GCM 인증 실패 → 에러.
/// Zeroizing 반환 — 니모닉은 키 그 자체이므로 모든 호출 경로에서 드랍 시 메모리를 0으로 지운다.
pub(crate) fn decrypt_wallet(
    w: &EncryptedWallet,
    password: &str,
) -> Result<Zeroizing<String>, String> {
    decrypt_wallet_marked(w, password).map(|(p, _)| p)
}

/// `decrypt_wallet` + 설정 보호 표시(v4 AAD 로 풀렸는가). 평문 `version` 칸은 누구나 고칠 수 있어서
/// 칸이 가리키는 쪽을 먼저 해 보고, 안 되면 다른 쪽으로 한 번 더 해 본다 — 표시를 떼어 낼 수도, 붙일 수도 없다.
pub(crate) fn decrypt_wallet_marked(
    w: &EncryptedWallet,
    password: &str,
) -> Result<(Zeroizing<String>, bool), String> {
    if w.salt.len() > 64 || w.nonce.len() > 32 || w.ciphertext.len() > 16_384 {
        return Err(ts!(
            "지갑 파일이 손상됐습니다(암호 필드 길이).",
            "The wallet file is damaged (encrypted field length)."
        )
        .into());
    }
    let salt = B64
        .decode(&w.salt)
        .map_err(|e| tf!("솔트 디코드 실패: {e}", "Couldn't decode the salt: {e}"))?;
    let nonce_bytes = B64
        .decode(&w.nonce)
        .map_err(|e| tf!("논스 디코드 실패: {e}", "Couldn't decode the nonce: {e}"))?;
    let ciphertext = B64.decode(&w.ciphertext).map_err(|e| {
        tf!(
            "암호문 디코드 실패: {e}",
            "Couldn't decode the ciphertext: {e}"
        )
    })?;

    // 파일에 기록된 파라미터로 키 유도 — v2(필드 없음)는 serde default = 옛 기본값.
    let key = derive_key(password, &salt, w.kdf_m, w.kdf_t, w.kdf_p)?;
    let cipher = Aes256Gcm::new_from_slice(&*key)
        .map_err(|e| tf!("암호기 생성 실패: {e}", "Couldn't set up encryption: {e}"))?;
    // 🔴 `Nonce::from_slice` 는 길이가 12 가 아니면 **패닉**한다 — JSON 모양만 맞는 깨진 wallet.enc
    // (`"nonce": ""` 등)가 잠금 해제·백업·결제에서 앱을 죽였다. 길이를 먼저 본다.
    if nonce_bytes.len() != 12 {
        return Err(ts!(
            "지갑 파일이 손상됐습니다(논스 길이).",
            "The wallet file is damaged (nonce length)."
        )
        .into());
    }
    let nonce = Nonce::from_slice(&nonce_bytes);
    let with_aad = || {
        cipher
            .decrypt(nonce, aes_gcm::aead::Payload { msg: ciphertext.as_ref(), aad: WALLET_AAD_V4 })
            .ok()
    };
    let plain = || cipher.decrypt(nonce, ciphertext.as_ref()).ok();
    let found = if w.version >= 4 {
        with_aad().map(|p| (p, true)).or_else(|| plain().map(|p| (p, false)))
    } else {
        plain().map(|p| (p, false)).or_else(|| with_aad().map(|p| (p, true)))
    };
    let (plaintext, marked) = found.ok_or_else(|| {
        ts!("비밀번호가 올바르지 않습니다", "That password isn't right").to_string()
    })?;
    let plaintext = Zeroizing::new(plaintext);

    String::from_utf8(plaintext.to_vec())
        .map(|p| (Zeroizing::new(p), marked))
        .map_err(|e| {
            tf!(
                "복호화 데이터 손상: {e}",
                "The decrypted data is damaged: {e}"
            )
        })
}
