// 비즈니스 데이터 암호화 설정 — 온체인 평문 Memo 노출을 막기 위해
// SHA-256 해시 또는 X25519 공개키 암호화 모드를 관리한다.
// 개인키(`budu-x25519-sec:…`)는 이 기기에 저장하지 않고, 생성 직후 한 번만 표시해
// 재무팀·감사자가 Budu Verify 복호화 용도로 안전하게 보관하게 한다.

use serde::{Deserialize, Serialize};

use crate::i18n::ts;
use crate::settings::{read_settings, read_settings_for_update, save_settings, with_settings_lock};

pub(crate) const MODE_SHA256: &str = "sha256";
pub(crate) const MODE_X25519: &str = "x25519";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct BizPrivacyConfig {
    /// `"sha256"` (기본) 또는 `"x25519"`.
    #[serde(default)]
    pub(crate) mode: String,
    /// X25519 수신자(감사·재무팀) 공개키(`budu-x25519-pub:…`). 개인키는 절대 저장하지 않는다.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) pubkey: String,
}

#[derive(Serialize)]
pub(crate) struct BizPrivacyView {
    pub(crate) mode: String,
    pub(crate) pubkey: String,
}

#[derive(Serialize)]
pub(crate) struct GeneratedBizKeypair {
    pub(crate) pubkey: String,
    pub(crate) seckey: String,
}

/// 현재 유효한 비즈니스 데이터 보호 설정(화면 표시용 — 읽기 실패 시 기본 SHA-256).
pub(crate) fn active_biz_privacy() -> BizPrivacyConfig {
    let Some(cfg) = read_settings().biz_privacy else {
        return BizPrivacyConfig { mode: MODE_SHA256.into(), pubkey: String::new() };
    };
    if cfg.mode == MODE_X25519 {
        BizPrivacyConfig { mode: MODE_X25519.into(), pubkey: cfg.pubkey.trim().into() }
    } else {
        BizPrivacyConfig { mode: MODE_SHA256.into(), pubkey: cfg.pubkey.trim().into() }
    }
}

/// 결제 서명·미리보기용 엄격한 보호 설정 조회 — 설정 파일 손상이나 알 수 없는 모드에서
/// X25519 가 SHA-256 으로 조용히 다운그레이드되지 않도록 닫힌 쪽(Err)으로 차단한다.
pub(crate) fn active_biz_privacy_for_payment(biz_meta: &str) -> Result<BizPrivacyConfig, String> {
    if biz_meta.trim().is_empty() {
        return Ok(BizPrivacyConfig { mode: MODE_SHA256.into(), pubkey: String::new() });
    }
    let settings = read_settings_for_update().ok_or_else(|| {
        ts!(
            "설정 파일을 읽지 못해 비즈니스 데이터 보호 모드를 확인할 수 없습니다. 설정을 확인한 뒤 다시 시도하십시오.",
            "Couldn't read settings to verify the business data protection mode, so nothing was paid."
        )
        .to_string()
    })?;
    parse_biz_privacy_strict(settings.biz_privacy.as_ref())
}

fn parse_biz_privacy_strict(cfg: Option<&BizPrivacyConfig>) -> Result<BizPrivacyConfig, String> {
    let Some(cfg) = cfg else {
        return Ok(BizPrivacyConfig { mode: MODE_SHA256.into(), pubkey: String::new() });
    };
    let mode = cfg.mode.trim();
    if mode == MODE_SHA256 {
        Ok(BizPrivacyConfig { mode: MODE_SHA256.into(), pubkey: cfg.pubkey.trim().into() })
    } else if mode == MODE_X25519 {
        Ok(BizPrivacyConfig { mode: MODE_X25519.into(), pubkey: cfg.pubkey.trim().into() })
    } else {
        Err(ts!(
            "비즈니스 데이터 보호 모드가 비어 있거나 올바르지 않아 결제를 중단했습니다. 설정에서 보호 모드를 다시 저장하십시오.",
            "Business data protection mode in settings is missing or invalid, so nothing was paid. Re-save Business Privacy in Settings."
        )
        .into())
    }
}

#[tauri::command]
pub(crate) fn get_biz_privacy() -> BizPrivacyView {
    let cfg = active_biz_privacy();
    BizPrivacyView { mode: cfg.mode, pubkey: cfg.pubkey }
}

/// 비즈니스 데이터 보호 모드와 X25519 감사 공개키를 저장한다.
#[tauri::command]
pub(crate) fn set_biz_privacy(mode: String, pubkey: String) -> Result<BizPrivacyView, String> {
    let mode = mode.trim().to_ascii_lowercase();
    if mode != MODE_SHA256 && mode != MODE_X25519 {
        return Err(ts!(
            "지원하지 않는 보호 방식입니다 (sha256 또는 x25519).",
            "Unsupported protection mode (use sha256 or x25519)."
        )
        .into());
    }
    let pk_trim = pubkey.trim();
    let normalized_pk = if pk_trim.is_empty() {
        if mode == MODE_X25519 {
            return Err(ts!(
                "X25519 암호화 모드에서는 감사 공개키(budu-x25519-pub:…)를 입력해야 합니다.",
                "X25519 mode requires an audit public key (budu-x25519-pub:…)."
            )
            .into());
        }
        String::new()
    } else {
        let raw = budu_shared::biz_memo::parse_public_key(pk_trim).ok_or_else(|| {
            ts!(
                "올바른 X25519 공개키(budu-x25519-pub:…)가 아닙니다. 개인키가 아닌 공개키를 입력하십시오.",
                "Invalid X25519 public key (budu-x25519-pub:…). Enter the public key, not the secret key."
            )
            .to_string()
        })?;
        budu_shared::biz_memo::format_public_key(&raw)
    };
    with_settings_lock(|| {
        let mut s = read_settings_for_update().ok_or_else(|| {
            ts!(
                "설정 파일을 읽지 못해서 저장하지 않았습니다",
                "Couldn't read the settings file, so nothing was saved."
            )
            .to_string()
        })?;
        s.biz_privacy = Some(BizPrivacyConfig {
            mode: mode.clone(),
            pubkey: normalized_pk.clone(),
        });
        save_settings(&s)
    })?;
    Ok(BizPrivacyView { mode, pubkey: normalized_pk })
}

/// 감사·재무팀용 X25519 키 쌍을 새로 생성한다. 개인키는 디스크에 저장하지 않고 반환값으로 한 번만 전달한다.
#[tauri::command]
pub(crate) fn generate_biz_keypair() -> GeneratedBizKeypair {
    let (pubkey, seckey) = budu_shared::biz_memo::generate_keypair();
    GeneratedBizKeypair { pubkey, seckey }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_keypair_formats_and_validates() {
        let kp = generate_biz_keypair();
        assert!(kp.pubkey.starts_with(budu_shared::biz_memo::PUB_PREFIX));
        assert!(kp.seckey.starts_with(budu_shared::biz_memo::SEC_PREFIX));
        let pk = budu_shared::biz_memo::parse_public_key(&kp.pubkey).unwrap();
        let sk = budu_shared::biz_memo::parse_secret_key(&kp.seckey).unwrap();
        assert_eq!(budu_shared::biz_memo::public_from_secret(&sk), pk);
    }

    #[test]
    fn set_biz_privacy_rejects_bad_inputs_before_touching_disk() {
        let kp = generate_biz_keypair();
        assert!(set_biz_privacy("aes".into(), String::new()).is_err());
        assert!(set_biz_privacy("x25519".into(), String::new()).is_err());
        // 개인키를 공개키 칸에 넣어도 거절한다.
        assert!(set_biz_privacy("x25519".into(), kp.seckey.clone()).is_err());
        assert!(set_biz_privacy("sha256".into(), kp.seckey).is_err());
        assert!(set_biz_privacy("x25519".into(), "not-base64url!".into()).is_err());
        // 저위수(low-order) 공개키도 저장 시점에 거절한다.
        let mut low = [0u8; 32];
        low[0] = 1;
        assert!(set_biz_privacy("x25519".into(), budu_shared::biz_memo::format_public_key(&low)).is_err());
        // 비어 있거나 알 수 없는 모드는 엄격 조회에서 SHA-256 으로 다운그레이드하지 않고 Err 반환.
        let empty_mode = BizPrivacyConfig { mode: String::new(), pubkey: kp.pubkey };
        assert!(parse_biz_privacy_strict(Some(&empty_mode)).is_err());
        let bad = BizPrivacyConfig { mode: "unknown".into(), pubkey: String::new() };
        assert!(parse_biz_privacy_strict(Some(&bad)).is_err());
        assert_eq!(parse_biz_privacy_strict(None).unwrap().mode, MODE_SHA256);
    }
}
