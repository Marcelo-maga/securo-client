//! Latest-release lookup used by the Android update check.

use std::time::Duration;

use serde::Deserialize;
use tauri_plugin_http::reqwest::Client;

use crate::errors::{AppError, ErrorCode};

const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/Marcelo-maga/securo-client/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/Marcelo-maga/securo-client/releases/download/";

#[derive(Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub body: Option<String>,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ApkUpdate {
    pub version: String,
    pub notes: Option<String>,
    pub download_url: String,
}

fn android_abi(arch: &str) -> Option<&'static str> {
    match arch {
        "aarch64" => Some("arm64-v8a"),
        "arm" => Some("armeabi-v7a"),
        "x86_64" => Some("x86_64"),
        _ => None,
    }
}

/// Returns the update only when the release is newer and already carries an APK for this CPU.
/// A freshly published release has no assets until the build workflow finishes.
pub fn select_apk_update(release: Release, current_version: &str, arch: &str) -> Option<ApkUpdate> {
    let tag = release.tag_name.strip_prefix('v')?;
    let latest = semver::Version::parse(tag).ok()?;
    let current = semver::Version::parse(current_version).ok()?;
    if latest <= current {
        return None;
    }

    let expected = format!("securo-v{tag}-{}-release.apk", android_abi(arch)?);
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == expected)?;
    if !asset.browser_download_url.starts_with(DOWNLOAD_PREFIX) {
        return None;
    }

    Some(ApkUpdate {
        version: latest.to_string(),
        notes: release.body,
        download_url: asset.browser_download_url,
    })
}

#[cfg_attr(not(mobile), allow(dead_code))]
pub async fn find_apk_update(
    current_version: &str,
    arch: &str,
) -> Result<Option<ApkUpdate>, AppError> {
    let failed = |err: String| AppError::with_details(ErrorCode::UpdateCheckFailed, err);
    let response = Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("SecuroClient/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|err| failed(err.to_string()))?
        .get(LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|err| failed(err.to_string()))?;
    let body = response
        .bytes()
        .await
        .map_err(|err| failed(err.to_string()))?;
    let release: Release = serde_json::from_slice(&body).map_err(|err| failed(err.to_string()))?;

    Ok(select_apk_update(release, current_version, arch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, asset: &str, url: &str) -> Release {
        Release {
            tag_name: tag.to_string(),
            body: Some("notes".to_string()),
            assets: vec![ReleaseAsset {
                name: asset.to_string(),
                browser_download_url: url.to_string(),
            }],
        }
    }

    fn apk(tag: &str, abi: &str) -> Release {
        let name = format!("securo-{tag}-{abi}-release.apk");
        let url = format!("{DOWNLOAD_PREFIX}{tag}/{name}");
        release(tag, &name, &url)
    }

    #[test]
    fn test_newer_release_with_matching_abi_is_offered() {
        let update = select_apk_update(apk("v0.10.0", "arm64-v8a"), "0.9.0", "aarch64").unwrap();
        assert_eq!(update.version, "0.10.0");
        assert!(update.download_url.ends_with("arm64-v8a-release.apk"));
    }

    #[test]
    fn test_same_or_older_release_is_ignored() {
        assert!(select_apk_update(apk("v0.9.0", "arm64-v8a"), "0.9.0", "aarch64").is_none());
        assert!(select_apk_update(apk("v0.8.0", "arm64-v8a"), "0.9.0", "aarch64").is_none());
    }

    #[test]
    fn test_release_without_apk_for_this_cpu_is_ignored() {
        assert!(select_apk_update(apk("v1.0.0", "x86_64"), "0.9.0", "aarch64").is_none());
        assert!(select_apk_update(apk("v1.0.0", "x86_64"), "0.9.0", "riscv64").is_none());
    }

    #[test]
    fn test_non_semver_tag_is_ignored() {
        assert!(select_apk_update(apk("manual-12", "arm64-v8a"), "0.9.0", "aarch64").is_none());
    }

    #[test]
    fn test_download_outside_project_releases_is_rejected() {
        let foreign = release(
            "v1.0.0",
            "securo-v1.0.0-arm64-v8a-release.apk",
            "https://example.com/securo-v1.0.0-arm64-v8a-release.apk",
        );
        assert!(select_apk_update(foreign, "0.9.0", "aarch64").is_none());
    }
}
