// 지갑 키 관리 (Session 2~5) — 니모닉 생성·주소 파생·비번 암호화(Argon2id + AES-256-GCM).
// 키는 ~/.budu/wallet.enc 에 암호화 저장. 비번이 있어야만 복호화/서명 가능.
//
// 계정 여러 개 — 시드는 하나, 계정은 HD 파생으로 늘린다.
// 파생 = 솔라나 SLIP-0010 ed25519 m/44'/501'/{n}'/0' (keys.rs, 팬텀과 같은 경로). 주소 = base58.
// 백업은 12단어 하나다(그 시드에서 모든 계정이 다시 나온다). 계정 목록·활성 계정은
// wallet.enc 의 평문 필드(주소는 공개정보)라 MCP 도 비번 없이 읽는다.

use crate::i18n::{tf, ts};
use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::{Aead, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::Argon2;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use zeroize::Zeroizing;

use crate::chain::chain_file;
use crate::keys::{self, KeyError, SolKeypair};
use crate::policy;
use crate::store::budu_dir;

mod account;
mod crypto;
mod file;
pub(crate) use account::*;
pub(crate) use crypto::*;
pub(crate) use file::*;

/// 계정 라벨 최대 글자 수(사람이 붙이는 이름 — 화면 한 줄).
const LABEL_MAX_CHARS: usize = 24;
/// 새 지갑 생성·가져오기 비밀번호 최소 글자 수(SetupScreen.tsx 와 같은 하한 — 기존 지갑 잠금 해제에는 적용하지 않음).
const MIN_PASSWORD_CHARS: usize = 8;

fn validate_new_password(password: &str) -> Result<(), String> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(tf!(
            "비밀번호는 {MIN_PASSWORD_CHARS}자 이상이어야 합니다",
            "Password must be at least {MIN_PASSWORD_CHARS} characters"
        ));
    }
    Ok(())
}

/// 새 지갑을 만들거나 가져올 때 이전 지갑에 남아 있던 자율 결제 한도·에이전트 등록부를 초기화한다.
/// 무인 지출 권한이 새 지갑에 그대로 승계되어 곧바로 서명·봉인되는 것을 막는다.
fn reset_stale_autopay_authority() -> Result<(), String> {
    let mut s = crate::settings::read_settings();
    if s.limits.values().any(|l| l.auto_approve_usdc.trim() != "0") {
        for l in s.limits.values_mut() {
            l.auto_approve_usdc = "0".into();
        }
        crate::settings::save_settings(&s.normalize())?;
    }
    crate::agents::restore_registry(&std::collections::BTreeMap::new())?;
    Ok(())
}

/// KDF(Argon2id) 파라미터 — wallet.enc v3 (메인넷 전 보안 강화).
/// RFC 9106의 메모리 제약 환경 권장값(64 MiB, t=3). 비번 1회 입력당 ~0.5초 수준의 비용으로
/// 오프라인 무차별 대입(파일 탈취 후 비번 추측)을 크게 비싸게 만든다.
const KDF_M_V3: u32 = 65536; // KiB = 64 MiB
const KDF_T_V3: u32 = 3;
const KDF_P_V3: u32 = 1;

/// v2 시절 파라미터 = argon2 crate 0.5의 `Argon2::default()` (19 MiB, t=2, p=1).
/// kdf 필드가 없는 옛 파일은 이 값으로 복호화해야 한다 — 바꾸면 기존 지갑이 안 열린다.
const KDF_M_V2: u32 = 19_456;
const KDF_T_V2: u32 = 2;
const KDF_P_V2: u32 = 1;

/// 파일에서 읽은 KDF 비용의 상한 — v3 의 4배·몇 배 위. 이보다 크면 손상으로 본다.
const KDF_M_MAX: u32 = 262_144; // KiB = 256 MiB
const KDF_T_MAX: u32 = 10;
const KDF_P_MAX: u32 = 4;

fn default_kdf_m() -> u32 {
    KDF_M_V2
}
fn default_kdf_t() -> u32 {
    KDF_T_V2
}
fn default_kdf_p() -> u32 {
    KDF_P_V2
}

/// 프론트로 넘기는 지갑 정보. 니모닉/키는 절대 포함하지 않는다.
#[derive(Serialize)]
pub(crate) struct WalletInfo {
    address: String,
}

/// 계정 하나 — 같은 시드의 HD 파생 인덱스 + 그 주소. 주소는 공개정보라 평문이고,
/// 비번 없이 잔액·QR·MCP 상태에 쓴다. 라벨은 사람이 붙이는 이름(빈 값 = 화면이 「계정 N」으로).
/// MCP 와 같은 타입(budu-shared/policy.rs) — wallet.enc 의 항목을 두 프로세스가 같은 모양으로 읽는다.
pub(crate) use crate::policy::Account;

/// 지갑 파일 상태. 프론트가 어떤 화면을 띄울지 결정한다.
/// - "encrypted": wallet.enc 존재 (정상)
/// - "none":      지갑 없음 → 새로 생성
#[derive(Serialize)]
pub(crate) struct WalletStatus {
    state: String,
    /// **활성 계정**의 주소. 잔액·받기·보내기 화면이 이 주소를 쓴다.
    address: Option<String>,
    /// 시드 백업 완료 여부 (encrypted 상태일 때만 의미 있음).
    backed_up: bool,
    /// 모든 계정(인덱스 순). encrypted 가 아니면 비어 있다.
    accounts: Vec<Account>,
    /// 활성 계정의 파생 인덱스.
    active: u32,
}

/// 아직 암호화 지갑이 없는가 (= 첫 화면이 설정/가져오기여야 하는가).
/// 메뉴바 앱은 평소엔 조용히 트레이에만 있지만, 첫 실행에는 팝오버를 띄워야 한다.
/// 읽기에 실패하면 보수적으로 true — 안내 화면을 띄우는 쪽이 안전하다.
pub(crate) fn needs_setup() -> bool {
    get_wallet_status()
        .map(|s| s.state != "encrypted")
        .unwrap_or(true)
}

/// 암호화된 지갑 파일 (v2/v3). 주소만 평문(공개정보)이라 비번 없이도 잔액/QR 표시 가능.
/// v3 = KDF 파라미터를 파일에 명시 + 강화값(KDF_*_V3). v2 파일은 kdf 필드가 없어서
/// serde default(=옛 기본값)로 복호화되고, 비번 잠금 해제 성공 시 v3로 재암호화된다.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct EncryptedWallet {
    version: u32,
    pub(crate) address: String,
    salt: String,       // base64
    nonce: String,      // base64
    ciphertext: String, // base64 (암호화된 니모닉)
    /// 사용자가 시드 12단어를 직접 백업했는지. 옛 파일엔 없어서 기본값 false.
    #[serde(default)]
    backed_up: bool,
    /// Argon2id 파라미터 (KiB / 반복 / 병렬). 옛 v2 파일엔 없어서 v2 기본값으로 폴백.
    #[serde(default = "default_kdf_m")]
    kdf_m: u32,
    #[serde(default = "default_kdf_t")]
    kdf_t: u32,
    #[serde(default = "default_kdf_p")]
    kdf_p: u32,
    /// 계정 목록. 옛 파일엔 없다 → `accounts()` 가 계정 0(= `address`) 하나로 정규화.
    /// 계정 0 은 여기 있든 없든 `address` 가 정본이다(옛 빌드도 그 필드를 읽는다).
    #[serde(default)]
    accounts: Vec<Account>,
    /// 활성 계정의 파생 인덱스. 옛 파일엔 없다 → 0.
    #[serde(default)]
    active: u32,
}

impl EncryptedWallet {
    /// 모든 계정을 인덱스 순으로 — 계정 0 은 항상 있고 그 주소는 `address` 필드다.
    /// (파일의 `accounts` 에 0 이 따로 적혀 있어도 `address` 가 이긴다 — 정본은 하나.)
    /// 정규화는 MCP(EncMeta::accounts)와 **같은 함수**(budu-shared/policy.rs) — 두 프로세스가 같은 계정을 본다.
    pub(crate) fn accounts(&self) -> Vec<Account> {
        policy::normalize_accounts(&self.address, &self.accounts)
    }

    /// 활성 계정. `active` 가 목록에 없으면(손상·옛 빌드가 쓴 파일) 계정 0 — 돈이 나가는
    /// 계정이 「없는 계정」이 되면 안 된다. (MCP 와 같은 함수.)
    pub(crate) fn active_account(&self) -> Account {
        policy::pick_active(&self.accounts(), self.active)
    }
}

fn enc_path() -> Result<PathBuf, String> {
    Ok(budu_dir()?.join("wallet.enc"))
}

/// `account_file` 의 이름 규칙만 떼어낸 순수 함수 (정산 반영이 계정을 지정해 쓴다). MCP 와 같은 함수.
pub(crate) use crate::policy::account_file_name;

/// 상태 응답을 만든다 — 주소는 활성 계정의 것.
fn status_of(w: &EncryptedWallet) -> WalletStatus {
    let active = w.active_account();
    WalletStatus {
        state: "encrypted".into(),
        address: Some(active.address),
        backed_up: w.backed_up,
        accounts: w.accounts(),
        active: active.index,
    }
}

/// 지갑 파일 상태를 알려준다. 비번 없이 호출 가능 (주소는 공개정보).
#[tauri::command]
pub(crate) fn get_wallet_status() -> Result<WalletStatus, String> {
    if enc_path()?.exists() {
        let w = read_encrypted()?;
        return Ok(status_of(&w));
    }
    Ok(WalletStatus {
        state: "none".into(),
        address: None,
        backed_up: false,
        accounts: Vec::new(),
        active: 0,
    })
}

/// 승인 대기 중인 AI 결제가 있으면 계정을 못 바꾼다. 요청은 그 순간의 계정으로
/// 각인돼 있어(MCP 가 `from` 을 적는다) 바꾼 뒤 승인하면 어차피 거절된다 — 거절될 전환을
/// 허용해 「승인 창엔 계정 1, 화면엔 계정 2」를 잠깐이라도 만들 이유가 없다. 먼저 처리(또는
/// 거부)하고 바꾸면 된다. 만료된 요청은 막지 않는다(live_request).
///
/// 예외 = **요청이 각인한 바로 그 계정으로 가는 전환**. 이 검사와 파일
/// 쓰기 사이에 MCP 가 요청을 만들 수 있다(프로세스가 달라 잠글 수 없다) — 그러면 요청은 옛
/// 계정으로 각인된 채 활성은 새 계정이라 승인마다 거절되고, 전환도 막혀 거부밖에 못 한다.
/// 각인 계정으로 돌아가는 건 그 어긋남을 **푸는** 전환이라 허용한다(그러면 승인이 된다).
/// 각인 없는 옛 요청의 계정은 0 이다(ipc::request_account_index).
fn ensure_no_pending_payment(target: Option<u32>) -> Result<(), String> {
    if let Some(req) = crate::ipc::live_request() {
        if target != Some(crate::ipc::request_account_index(&req)) {
            return Err(ts!(
                "승인 대기 중인 결제가 있습니다. 먼저 처리한 뒤 계정을 바꾸십시오.",
                "A payment is waiting for approval. Handle it first, then switch accounts."
            )
            .into());
        }
    }
    Ok(())
}

/// 다음 계정을 파생한다 — 비번이 필요하다(주소를 얻으려면 시드를 풀어야 한다).
/// 인덱스는 「있는 것 중 최대 + 1」: 계정은 지우지 않으므로 빈 자리가 생기지 않고, 같은 시드를
/// 다른 지갑에 넣었을 때의 순서와도 같다. 새 계정이 곧 활성 계정이 된다(메타마스크와 같다).
#[tauri::command]
pub(crate) fn add_account(password: String) -> Result<WalletStatus, String> {
    let password = Zeroizing::new(password);
    let _g = wallet_guard();
    ensure_no_pending_payment(None)?; // 새 계정은 어떤 요청도 각인했을 수 없다
    let mut w = read_encrypted()?;
    let phrase = decrypt_wallet(&w, &password)?;
    let list = w.accounts();
    let next = list
        .iter()
        .map(|a| a.index)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .filter(|&n| n < 0x8000_0000)
        .ok_or_else(|| {
            ts!(
                "계정 번호가 너무 큽니다",
                "That account number is too large"
            )
            .to_string()
        })?;
    let address = signer_for_account(&phrase, next)?.address();
    // 파일의 accounts 엔 0 이 없을 수 있다(옛 파일) — 정규화된 목록 위에 얹어 통째로 적는다.
    let mut accounts = list;
    accounts.push(Account {
        index: next,
        address,
        label: String::new(),
    });
    w.accounts = accounts;
    // 비번 검증(KDF, 0.5초+) 동안 MCP 가 요청을 만들었을 수 있다. 그 요청은
    // 옛 계정으로 각인돼 있는데 여기서 활성을 새 계정으로 바꾸면 승인 창이 계정 칩을 덮어 사용자는
    // 거부밖에 못 한다. 활성을 바꾸기 직전에 한 번 더 본다 — 창을 좁힐 뿐 없애진 못한다(프로세스가
    // 달라 잠글 수 없다). 남은 틈은 승인 시 ensure_request_account 가 잡는다.
    ensure_no_pending_payment(None)?;
    w.active = next;
    write_encrypted(&w)?;
    Ok(status_of(&w))
}

/// 활성 계정을 바꾼다. 없는 인덱스는 거부.
#[tauri::command]
pub(crate) fn switch_account(index: u32) -> Result<WalletStatus, String> {
    let _g = wallet_guard();
    ensure_no_pending_payment(Some(index))?;
    let mut w = read_encrypted()?;
    if !w.accounts().iter().any(|a| a.index == index) {
        return Err(ts!(
            "이 지갑에 없는 계정입니다",
            "That account doesn't exist in this wallet"
        )
        .into());
    }
    if w.active != index {
        w.active = index;
        write_encrypted(&w)?;
    }
    Ok(status_of(&w))
}

/// 라벨을 다듬는다: 앞뒤 공백 제거, 제어 문자 제거, 최대 글자 수로 자른다 (순수 함수).
fn clean_label(label: &str) -> String {
    label
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(LABEL_MAX_CHARS)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// 계정 이름을 바꾼다 (비번 불필요 — 비밀이 아닌 메타데이터). 빈 값 = 기본 이름(「계정 N」)으로.
#[tauri::command]
pub(crate) fn rename_account(index: u32, label: String) -> Result<WalletStatus, String> {
    let _g = wallet_guard();
    let mut w = read_encrypted()?;
    let mut accounts = w.accounts();
    let Some(a) = accounts.iter_mut().find(|a| a.index == index) else {
        return Err(ts!(
            "이 지갑에 없는 계정입니다",
            "That account doesn't exist in this wallet"
        )
        .into());
    };
    a.label = clean_label(&label);
    w.accounts = accounts;
    write_encrypted(&w)?;
    Ok(status_of(&w))
}

/// 새 12단어 니모닉을 생성하고 비번으로 암호화 저장한다.
/// (비번 분실 시 복구 불가 — 시드 백업 흐름이 생성 직후 이어진다.)
#[tauri::command]
pub(crate) fn create_wallet(password: String) -> Result<WalletInfo, String> {
    let password = Zeroizing::new(password); // 사용 후 메모리에서 0으로 덮음
    validate_new_password(&password)?;
    let _g = wallet_guard();
    if enc_path()?.exists() {
        return Err(ts!("이미 지갑이 있습니다", "A wallet already exists").into());
    }
    let phrase = keys::generate_phrase();
    let address = derive_address(&phrase)?;

    // 새 지갑이 예전 지갑의 자율 결제 권한·에이전트 키를 그대로 물려받아 봉인하지 않게 초기화한다.
    reset_stale_autopay_authority()?;
    // 새 지갑은 처음부터 설정 보호를 세운다 — 보호 기록을 먼저 쓰고, 써졌을 때만 표시(v4). 못 썼으면 v3 로 두고
    // 첫 잠금 해제가 세운다(`seal_store::on_unlock`).
    let w = if crate::seal_store::seal_now(&phrase).is_ok() {
        encrypt_protected(&phrase, &address, &password)?
    } else {
        encrypt_wallet(&phrase, &address, &password)?
    };
    create_encrypted(&w)?;

    Ok(WalletInfo { address })
}

/// 복구 문구 정규화: 앞뒤·중간 공백과 줄바꿈을 단일 공백으로 모으고 영문 소문자로 바꾼다.
/// (붙여넣을 때 섞여 들어오는 줄바꿈·중복 공백·대문자를 흡수한다. BIP-39 영문 단어는 전부
/// 소문자 ASCII라 소문자화는 유효한 문구를 절대 깨지 않는다 — 비-ASCII 입력은 그대로 두되
/// 어차피 파생 검증에서 거부된다.)
///
/// 결과를 처음부터 `Zeroizing<String>` 버퍼에 직접 쌓는다 — split/join/to_lowercase 가 만드는
/// 중간 String 사본(니모닉 평문이 든)이 제로화 안 된 채 드랍되는 걸 피하기 위함. 용량을 입력
/// 길이로 잡아두면(정규화 결과는 항상 더 짧다) 재할당이 없어 이 버퍼가 유일한 힙 사본이 된다.
fn normalize_mnemonic(phrase: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(phrase.len()));
    for word in phrase.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        for c in word.chars() {
            out.push(c.to_ascii_lowercase());
        }
    }
    out
}

/// 가져온 복구 문구를 검증·정규화해 암호화 지갑(backed_up=true)으로 만든다.
/// 순수 함수(디스크 미접근) — 명령은 파일 존재 검사·쓰기만 감싼다. 테스트가 직접 호출한다.
/// 사용자가 12단어를 직접 입력했다는 건 이미 시드를 보유했다는 뜻 → 백업 플로우가 불필요하다.
fn build_imported_wallet(phrase: &str, password: &str) -> Result<EncryptedWallet, String> {
    let normalized = normalize_mnemonic(phrase);
    let count = normalized.split_whitespace().count();
    if !matches!(count, 12 | 15 | 18 | 21 | 24) {
        return Err(tf!(
            "복구 문구는 12·15·18·21·24단어 중 하나여야 합니다 (지금 {count}개)",
            "A recovery phrase has 12, 15, 18, 21, or 24 words (this one has {count})"
        ));
    }
    // BIP-39 체크섬·단어 검증 + 주소 파생. 잘못된 단어·순서·체크섬이면 여기서 거부된다.
    // (원시 파생 에러는 내부 정보라 노출하지 않고 사람 말 메시지로 바꾼다.)
    let address = derive_address(&normalized).map_err(|_| {
        ts!(
            "복구 문구가 올바르지 않습니다. 단어와 순서를 다시 확인해 주십시오.",
            "That recovery phrase isn't valid. Check the words and their order."
        )
        .to_string()
    })?;

    let mut w = encrypt_wallet(&normalized, &address, password)?;
    w.backed_up = true;
    Ok(w)
}

/// 가져온 지갑도 처음부터 설정 보호를 세운다(`create_wallet` 과 같은 순서 — 기록 먼저, 표시는 그다음).
fn protect_imported(w: EncryptedWallet, phrase: &str, password: &str) -> EncryptedWallet {
    let normalized = normalize_mnemonic(phrase);
    if crate::seal_store::seal_now(&normalized).is_err() {
        return w;
    }
    match encrypt_protected(&normalized, &w.address, password) {
        Ok(mut nw) => {
            nw.backed_up = w.backed_up;
            nw
        }
        Err(_) => w,
    }
}

/// 기존 복구 문구(BIP-39 12~24단어)를 가져와 비번으로 암호화 저장한다.
/// 다른 지갑에서 옮겨오거나 비번을 잊어 재설정할 때 사용. wallet.enc 가 이미 있으면 거부한다
/// (덮어쓰면 기존 키가 영구 유실되므로 — 가져오려면 사용자가 명시적으로 정리해야 한다).
#[tauri::command]
pub(crate) fn import_wallet(password: String, phrase: String) -> Result<WalletInfo, String> {
    let password = Zeroizing::new(password); // 사용 후 메모리에서 0으로 덮음
    let phrase = Zeroizing::new(phrase);
    validate_new_password(&password)?;
    let _g = wallet_guard();
    if enc_path()?.exists() {
        return Err(ts!("이미 지갑이 있습니다", "A wallet already exists").into());
    }
    let w = build_imported_wallet(&phrase, &password)?;
    reset_stale_autopay_authority()?;
    let w = protect_imported(w, &phrase, &password);
    let address = w.address.clone();
    create_encrypted(&w)?;
    Ok(WalletInfo { address })
}

/// 비번으로 시드 니모닉(12단어)을 복호화해서 돌려준다. 백업 화면에서만 호출.
/// 비번이 틀리면 복호화 단계에서 거부된다. (자산 영구 손실 방지용 — 비번을 잊어도
/// 이 12단어만 있으면 다른 지갑에서 복구 가능하다.)
#[tauri::command]
pub(crate) fn reveal_mnemonic(password: String) -> Result<Vec<String>, String> {
    let password = Zeroizing::new(password);
    let w = read_encrypted()?;
    let phrase = decrypt_wallet(&w, &password)?;
    Ok(phrase.split_whitespace().map(|s| s.to_string()).collect())
}

/// 사용자가 시드 백업을 마쳤다고 표시한다. 비번은 필요 없다(비밀이 아닌 메타데이터).
#[tauri::command]
pub(crate) fn mark_backed_up() -> Result<(), String> {
    let _g = wallet_guard();
    let mut w = read_encrypted()?;
    if !w.backed_up {
        w.backed_up = true;
        write_encrypted(&w)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
