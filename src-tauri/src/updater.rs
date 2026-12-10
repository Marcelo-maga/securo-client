//! In-app update checks.
//!
//! Desktop uses the signed Tauri updater (`latest.json` published with each GitHub release).
//! Android cannot replace its own APK, so it looks up the latest GitHub release and hands the
//! matching APK download to the system browser.
//!
//! The webview never supplies a URL: everything that gets downloaded or opened is resolved here.

use serde::Serialize;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use crate::errors::{AppError, ErrorCode};

const MAX_NOTES_CHARS: usize = 600;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub current_version: String,
    /// `Some` only when a newer, installable version exists.
    pub version: Option<String>,
    pub notes: Option<String>,
}

impl UpdateStatus {
    fn new(update: Option<(String, Option<String>)>) -> Self {
        let (version, notes) = match update {
            Some((version, notes)) => (Some(version), notes),
            None => (None, None),
        };
        Self {
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            version,
            notes,
        }
    }
}

#[cfg(desktop)]
mod platform {
    use super::*;
    use tauri_plugin_updater::{Update, UpdaterExt};

    async fn find_update(app: &tauri::AppHandle) -> Result<Option<Update>, AppError> {
        let failed = |err: tauri_plugin_updater::Error| {
            AppError::with_details(ErrorCode::UpdateCheckFailed, err.to_string())
        };
        app.updater().map_err(failed)?.check().await.map_err(failed)
    }

    pub async fn check(app: &tauri::AppHandle) -> Result<UpdateStatus, AppError> {
        Ok(UpdateStatus::new(
            find_update(app)
                .await?
                .map(|update| (update.version, update.body)),
        ))
    }

    pub async fn install(app: &tauri::AppHandle) -> Result<(), AppError> {
        let Some(update) = find_update(app).await? else {
            return Ok(());
        };
        update
            .download_and_install(|_, _| {}, || {})
            .await
            .map_err(|err| {
                AppError::with_details(ErrorCode::UpdateInstallFailed, err.to_string())
            })?;
        app.restart();
    }
}

#[cfg(mobile)]
mod platform {
    use super::*;
    use crate::release_feed;
    use tauri_plugin_opener::OpenerExt;

    pub async fn check(_app: &tauri::AppHandle) -> Result<UpdateStatus, AppError> {
        Ok(UpdateStatus::new(
            release_feed::find_apk_update(env!("CARGO_PKG_VERSION"), std::env::consts::ARCH)
                .await?
                .map(|update| (update.version, update.notes)),
        ))
    }

    pub async fn install(app: &tauri::AppHandle) -> Result<(), AppError> {
        let update =
            release_feed::find_apk_update(env!("CARGO_PKG_VERSION"), std::env::consts::ARCH)
                .await?;
        let Some(update) = update else {
            return Ok(());
        };
        app.opener()
            .open_url(update.download_url, None::<&str>)
            .map_err(|err| AppError::with_details(ErrorCode::UpdateInstallFailed, err.to_string()))
    }
}

#[tauri::command]
pub async fn check_for_update(app: tauri::AppHandle) -> Result<UpdateStatus, AppError> {
    platform::check(&app).await
}

#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<(), AppError> {
    platform::install(&app).await
}

pub struct PromptCopy {
    pub title: &'static str,
    pub message: String,
    pub confirm: &'static str,
    pub dismiss: &'static str,
    pub failure: &'static str,
}

pub fn prompt_copy(locale: &str, version: &str, notes: Option<&str>) -> PromptCopy {
    let portuguese = locale.to_ascii_lowercase().starts_with("pt");
    let mut message = if portuguese {
        format!("O Securo {version} está disponível. Atualizar agora?")
    } else {
        format!("Securo {version} is available. Update now?")
    };
    if let Some(notes) = notes.map(str::trim).filter(|notes| !notes.is_empty()) {
        message.push_str("\n\n");
        message.extend(notes.chars().take(MAX_NOTES_CHARS));
        if notes.chars().count() > MAX_NOTES_CHARS {
            message.push('…');
        }
    }

    if portuguese {
        PromptCopy {
            title: "Atualização disponível",
            message,
            confirm: "Atualizar",
            dismiss: "Depois",
            failure: "Não foi possível instalar a atualização.",
        }
    } else {
        PromptCopy {
            title: "Update available",
            message,
            confirm: "Update",
            dismiss: "Later",
            failure: "The update could not be installed.",
        }
    }
}

/// Checks once in the background and offers the update through a native dialog.
/// Failures are silent: being offline must never get in the way of opening the app.
pub fn spawn_startup_check(app: tauri::AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let Ok(status) = platform::check(&app).await else {
            return;
        };
        let Some(version) = status.version else {
            return;
        };
        let locale = sys_locale::get_locale().unwrap_or_default();
        let copy = prompt_copy(&locale, &version, status.notes.as_deref());
        let failure = copy.failure;
        let handle = app.clone();
        app.dialog()
            .message(copy.message)
            .title(copy.title)
            .buttons(MessageDialogButtons::OkCancelCustom(
                copy.confirm.to_string(),
                copy.dismiss.to_string(),
            ))
            .show(move |accepted| {
                if !accepted {
                    return;
                }
                tauri::async_runtime::spawn(async move {
                    if platform::install(&handle).await.is_err() {
                        handle.dialog().message(failure).show(|_| {});
                    }
                });
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prompt_copy_follows_system_locale() {
        assert_eq!(prompt_copy("pt-BR", "1.2.3", None).confirm, "Atualizar");
        assert_eq!(prompt_copy("en-US", "1.2.3", None).confirm, "Update");
        assert_eq!(prompt_copy("", "1.2.3", None).confirm, "Update");
    }

    #[test]
    fn test_prompt_copy_truncates_long_release_notes() {
        let notes = "á".repeat(MAX_NOTES_CHARS + 50);
        let copy = prompt_copy("en-US", "1.2.3", Some(&notes));
        assert!(copy.message.ends_with('…'));
        assert!(copy.message.chars().count() < MAX_NOTES_CHARS + 100);
    }
}
