// 앱 내 자동 업데이트 — tauri-plugin-updater 기반 확인 · Ed25519 서명 검증 다운로드 · 안전 재시작.
//
// 보안 원칙:
// - Ed25519 서명 및 버전 바인딩 검증은 tauri-plugin-updater(requireSignedVersion)가 tauri.conf.json 의 공개키로 강제 수행한다.
// - 모든 금융 작업(결제 승인 · 자율 결제 · 송금 · 금고 충전/생성 · 빈 토큰 계정 회수)은 FINANCE_GATE 공유 읽기 잠금을 보유하고,
//   업데이터 설치·재시작 구간은 배타 쓰기 잠금을 쥔 채 수행해 진행 중 작업 중단과 TOCTOU 경합을 원천 차단한다.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;

/// 확인된 업데이트 객체 보관(설치 시 재사용).
#[derive(Default)]
pub(crate) struct UpdaterState(pub(crate) tokio::sync::Mutex<Option<tauri_plugin_updater::Update>>);

static INSTALLING: AtomicBool = AtomicBool::new(false);

/// 금융 작업(공유 읽기) ↔ 업데이트 설치·재시작(배타 쓰기) 상호 배제 게이트.
/// 양쪽 모두 non-blocking `try_read` / `try_write` 만 사용해 교착 위험 없이 즉시 차단한다.
static FINANCE_GATE: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

/// 금융 작업(결제 승인 · 송금 · 금고 · 계정 회수) 진입 시 공유 읽기 가드를 획득한다.
/// 업데이트 설치·재시작이 배타 잠금을 잡고 있으면 즉시 거절한다.
pub(crate) fn try_enter_finance() -> Result<tokio::sync::RwLockReadGuard<'static, ()>, String> {
    FINANCE_GATE.try_read().map_err(|_| {
        crate::i18n::ts!(
            "업데이트를 설치하고 재시작하는 중이라 금융 작업을 시작할 수 없습니다.",
            "Cannot start a financial operation while an update is installing and restarting."
        )
        .into()
    })
}

#[derive(Serialize, Clone, Debug)]
pub(crate) struct UpdateInfo {
    pub(crate) available: bool,
    pub(crate) current_version: String,
    pub(crate) version: Option<String>,
    pub(crate) notes: Option<String>,
    pub(crate) date: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
struct UpdateProgress {
    downloaded: u64,
    total: Option<u64>,
}

fn pending_req_msg() -> String {
    crate::i18n::ts!(
        "승인을 기다리는 결제 요청이 있어 업데이트를 보류했습니다. 먼저 결제를 처리해 주십시오.",
        "Update paused while a payment request is waiting for approval. Handle the payment first."
    )
    .into()
}

fn busy_finance_msg() -> String {
    crate::i18n::ts!(
        "결제·송금·금고·계정 회수 작업이 진행 중이라 업데이트를 보류했습니다. 끝난 뒤 다시 시도해 주십시오.",
        "Update paused while a payment, transfer, vault, or reclaim operation is in progress. Try again once it finishes."
    )
    .into()
}

fn check_safe_to_install() -> Result<(), String> {
    if crate::ipc::live_request().is_some() {
        return Err(pending_req_msg());
    }
    if FINANCE_GATE.try_write().is_err() {
        return Err(busy_finance_msg());
    }
    Ok(())
}

fn clean_updater_err(e: impl std::fmt::Display) -> String {
    let raw = crate::settings::redact_urls(&e.to_string());
    crate::i18n::tf!(
        "업데이트 확인·설치 중 오류가 발생했습니다 ({raw})",
        "Update check or install failed ({raw})"
    )
}

/// GitHub Releases `latest.json` 에서 새 버전이 있는지 확인한다(설치·재시작 안 함).
#[tauri::command]
pub(crate) async fn check_for_update(app: tauri::AppHandle) -> Result<UpdateInfo, String> {
    let current_version = app.package_info().version.to_string();
    let updater = app.updater().map_err(clean_updater_err)?;
    let found = tokio::time::timeout(std::time::Duration::from_secs(30), updater.check())
        .await
        .map_err(|_| {
            crate::i18n::ts!(
                "업데이트 서버 응답 시간이 초과되었습니다. 잠시 후 다시 시도해 주십시오.",
                "Update check timed out. Please try again later."
            )
            .to_string()
        })?
        .map_err(clean_updater_err)?;
    let state = app.state::<UpdaterState>();
    let mut slot = state.0.lock().await;
    if let Some(upd) = found {
        let info = UpdateInfo {
            available: true,
            current_version,
            version: Some(upd.version.clone()),
            notes: upd.body.clone(),
            date: upd.date.map(|d| d.to_string()),
        };
        *slot = Some(upd);
        Ok(info)
    } else {
        *slot = None;
        Ok(UpdateInfo {
            available: false,
            current_version,
            version: None,
            notes: None,
            date: None,
        })
    }
}

struct InstallGuard;
impl Drop for InstallGuard {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::SeqCst);
    }
}

/// 확인된 업데이트를 다운로드·Ed25519 검증한 뒤 금융 작업 배타 잠금을 쥔 채 설치하고 재시작한다.
#[tauri::command]
pub(crate) async fn install_update(
    app: tauri::AppHandle,
    expected_version: Option<String>,
) -> Result<(), String> {
    check_safe_to_install()?;
    if INSTALLING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(crate::i18n::ts!(
            "이미 업데이트를 설치하는 중입니다.",
            "An update installation is already in progress."
        )
        .into());
    }
    let _guard = InstallGuard;

    let state = app.state::<UpdaterState>();
    let pending = { state.0.lock().await.take() };
    let update = match pending {
        Some(u) => u,
        None => {
            let updater = app.updater().map_err(clean_updater_err)?;
            tokio::time::timeout(std::time::Duration::from_secs(30), updater.check())
                .await
                .map_err(|_| {
                    crate::i18n::ts!(
                        "업데이트 서버 응답 시간이 초과되었습니다. 잠시 후 다시 시도해 주십시오.",
                        "Update check timed out. Please try again later."
                    )
                    .to_string()
                })?
                .map_err(clean_updater_err)?
                .ok_or_else(|| {
                    crate::i18n::ts!(
                        "설치할 새 버전이 없습니다. 이미 최신 버전입니다.",
                        "No update available. You are already on the latest version."
                    )
                    .to_string()
                })?
        }
    };
    if let Some(exp) = expected_version.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if update.version != exp {
            let found_ver = update.version.clone();
            *state.0.lock().await = Some(update);
            return Err(crate::i18n::tf!(
                "새 버전(v{found_ver})이 출시되어 화면의 v{exp} 와 달라졌습니다. 업데이트를 다시 확인한 뒤 설치해 주십시오.",
                "A newer release (v{found_ver}) is available instead of v{exp}. Re-check updates before installing."
            ));
        }
    }

    check_safe_to_install()?;

    let app_for_progress = app.clone();
    let mut downloaded: u64 = 0;
    let bytes = tokio::time::timeout(
        std::time::Duration::from_secs(300),
        update.download(
            move |chunk_len, total| {
                downloaded = downloaded.saturating_add(chunk_len as u64);
                let _ = app_for_progress.emit(
                    "updater-progress",
                    UpdateProgress { downloaded, total },
                );
            },
            || {},
        ),
    )
    .await
    .map_err(|_| {
        crate::i18n::ts!(
            "업데이트 다운로드 시간이 초과되었습니다. 네트워크 상태를 확인한 뒤 다시 시도해 주십시오.",
            "Update download timed out. Check your connection and try again."
        )
        .to_string()
    })?
    .map_err(clean_updater_err)?;

    // 다운로드 완료 직후 배타 잠금을 획득해 설치·재시작까지 유지한다(TOCTOU 차단).
    let _exclusive = match FINANCE_GATE.try_write() {
        Ok(g) => g,
        Err(_) => {
            *state.0.lock().await = Some(update);
            return Err(busy_finance_msg());
        }
    };
    if crate::ipc::live_request().is_some() {
        drop(_exclusive);
        *state.0.lock().await = Some(update);
        return Err(pending_req_msg());
    }

    update.install(bytes).map_err(clean_updater_err)?;
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finance_gate_blocks_update_and_update_blocks_finance() {
        let fin = try_enter_finance().expect("idle finance gate admits read");
        assert!(FINANCE_GATE.try_write().is_err(), "active finance op must block updater");
        drop(fin);

        let excl = FINANCE_GATE.try_write().expect("idle gate admits exclusive install");
        assert!(try_enter_finance().is_err(), "exclusive install must block new finance ops");
        drop(excl);

        assert!(try_enter_finance().is_ok());
    }
}
