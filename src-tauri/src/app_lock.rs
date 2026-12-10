//! Biometric app lock (Windows Hello on Windows, BiometricPrompt on Android).
//!
//! The lock state lives here, not in the webview: while locked, `proxy_api_request` refuses to
//! talk to the server, whichever page the webview happens to be showing.
//!
//! This protects against someone picking up an unlocked device. It does not encrypt the session
//! stored by the webview.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::Manager;
use tauri_plugin_store::StoreExt;

use crate::commands::{STORE_FILE, ensure_config_context};
use crate::errors::{AppError, ErrorCode};

const APP_LOCK_KEY: &str = "app_lock";

#[derive(Default)]
pub struct LockState {
    locked: AtomicBool,
}

impl LockState {
    pub fn is_locked(&self) -> bool {
        self.locked.load(Ordering::SeqCst)
    }

    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }

    /// Locks only when the user opted in.
    pub fn lock_if_enabled(&self, enabled: bool) {
        if enabled {
            self.set_locked(true);
        }
    }

    pub fn ensure_unlocked(&self) -> Result<(), AppError> {
        if self.is_locked() {
            Err(AppError::new(ErrorCode::AppLocked))
        } else {
            Ok(())
        }
    }
}

#[derive(Serialize)]
pub struct AppLockStatus {
    pub supported: bool,
    pub enabled: bool,
    pub locked: bool,
}

pub fn is_enabled(app: &tauri::AppHandle) -> bool {
    app.store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(APP_LOCK_KEY))
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

#[cfg(any(windows, mobile))]
fn prompt_reason() -> &'static str {
    let locale = sys_locale::get_locale().unwrap_or_default();
    if locale.to_ascii_lowercase().starts_with("pt") {
        "Desbloquear o Securo"
    } else {
        "Unlock Securo"
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    };
    use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
    use windows::core::{HSTRING, factory};

    pub fn is_supported(_app: &tauri::AppHandle) -> bool {
        UserConsentVerifier::CheckAvailabilityAsync()
            .and_then(|operation| operation.join())
            .is_ok_and(|availability| availability == UserConsentVerifierAvailability::Available)
    }

    pub fn authenticate(window: &tauri::WebviewWindow) -> Result<(), AppError> {
        let failed = |err: String| AppError::with_details(ErrorCode::AuthenticationFailed, err);
        let hwnd = window.hwnd().map_err(|err| failed(err.to_string()))?;
        // The interop entry point parents the Windows Hello dialog to our window,
        // otherwise it can open behind the app.
        let interop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()
            .map_err(|err| failed(err.to_string()))?;
        let operation: windows_future::IAsyncOperation<UserConsentVerificationResult> = unsafe {
            interop.RequestVerificationForWindowAsync(hwnd, &HSTRING::from(prompt_reason()))
        }
        .map_err(|err| failed(err.to_string()))?;
        match operation.join() {
            Ok(UserConsentVerificationResult::Verified) => Ok(()),
            Ok(other) => Err(failed(format!("Windows Hello result: {}", other.0))),
            Err(err) => Err(failed(err.to_string())),
        }
    }
}

#[cfg(mobile)]
mod platform {
    use super::*;
    use tauri_plugin_biometric::{AuthOptions, BiometricExt};

    pub fn is_supported(app: &tauri::AppHandle) -> bool {
        app.biometric()
            .status()
            .is_ok_and(|status| status.is_available)
    }

    pub fn authenticate(window: &tauri::WebviewWindow) -> Result<(), AppError> {
        window
            .app_handle()
            .biometric()
            .authenticate(
                prompt_reason().to_string(),
                AuthOptions {
                    // PIN / pattern fallback so a failing sensor never locks the user out.
                    allow_device_credential: true,
                    title: Some("Securo".to_string()),
                    ..Default::default()
                },
            )
            .map_err(|err| AppError::with_details(ErrorCode::AuthenticationFailed, err.to_string()))
    }
}

#[cfg(not(any(windows, mobile)))]
mod platform {
    use super::*;

    pub fn is_supported(_app: &tauri::AppHandle) -> bool {
        false
    }

    pub fn authenticate(_window: &tauri::WebviewWindow) -> Result<(), AppError> {
        Err(AppError::new(ErrorCode::AuthenticationFailed))
    }
}

/// The OS prompt blocks until the user answers, so it runs off the async runtime.
async fn authenticate(window: tauri::WebviewWindow) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || platform::authenticate(&window))
        .await
        .map_err(|err| AppError::with_details(ErrorCode::AuthenticationFailed, err.to_string()))?
}

#[tauri::command]
pub async fn get_app_lock_status(app: tauri::AppHandle) -> Result<AppLockStatus, AppError> {
    let enabled = is_enabled(&app);
    let locked = app.state::<LockState>().is_locked();
    let handle = app.clone();
    let supported = tauri::async_runtime::spawn_blocking(move || platform::is_supported(&handle))
        .await
        .unwrap_or(false);
    Ok(AppLockStatus {
        supported,
        enabled,
        locked,
    })
}

#[tauri::command]
pub async fn unlock_app(
    app: tauri::AppHandle,
    webview: tauri::WebviewWindow,
) -> Result<(), AppError> {
    authenticate(webview).await?;
    app.state::<LockState>().set_locked(false);
    Ok(())
}

#[tauri::command]
pub fn lock_app(app: tauri::AppHandle) {
    let enabled = is_enabled(&app);
    app.state::<LockState>().lock_if_enabled(enabled);
}

/// Turning the lock on proves authentication works on this device; turning it off proves the
/// person asking is allowed to.
#[tauri::command]
pub async fn set_app_lock(
    app: tauri::AppHandle,
    webview: tauri::WebviewWindow,
    enabled: bool,
) -> Result<bool, AppError> {
    ensure_config_context(&app, &webview)?;
    authenticate(webview).await?;

    let store = app
        .store(STORE_FILE)
        .map_err(|_| AppError::new(ErrorCode::ConfigOpenFailed))?;
    store.set(APP_LOCK_KEY, enabled);
    store
        .save()
        .map_err(|_| AppError::new(ErrorCode::ConfigSaveFailed))?;
    app.state::<LockState>().set_locked(false);
    Ok(enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lock_only_applies_when_enabled() {
        let state = LockState::default();
        state.lock_if_enabled(false);
        assert!(state.ensure_unlocked().is_ok());

        state.lock_if_enabled(true);
        assert_eq!(
            state.ensure_unlocked().unwrap_err().code,
            ErrorCode::AppLocked
        );

        state.set_locked(false);
        assert!(state.ensure_unlocked().is_ok());
    }
}
