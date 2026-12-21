use crate::config::{SharedConfig, read_config};
use crate::i18n::Language;
use crate::notification::NotificationManager;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{error, info, warn};

const REPO_OWNER: &str = "jorjanion";
const REPO_NAME: &str = "DropBridge";
const USER_AGENT: &str = concat!("DropBridge-Updater/", env!("CARGO_PKG_VERSION"));
const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/jorjanion/DropBridge/releases/download/";
const SHA256SUMS_ASSET_NAME: &str = "SHA256SUMS.txt";
const IDLE_RESTART_SECS: u64 = 300; // 5 minutes

static LAST_ACTIVITY_EPOCH_SECS: AtomicU64 = AtomicU64::new(0);
static UPDATE_PENDING_RESTART: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Deserialize)]
pub struct GitHubRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub html_url: String,
    pub body: Option<String>,
    pub assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

pub struct AutoUpdater;

impl AutoUpdater {
    fn now_epoch_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    /// Records user or network activity to defer auto-restart while active
    pub fn record_activity() {
        LAST_ACTIVITY_EPOCH_SECS.store(Self::now_epoch_secs(), Ordering::SeqCst);
    }

    /// Returns true if no activity has been recorded in the last `idle_secs` seconds
    pub fn is_idle_for(idle_secs: u64) -> bool {
        let last = LAST_ACTIVITY_EPOCH_SECS.load(Ordering::SeqCst);
        if last == 0 {
            return true;
        }
        Self::now_epoch_secs().saturating_sub(last) >= idle_secs
    }

    /// Compares two version strings (handles optional 'v' prefix)
    pub fn is_newer(current: &str, remote: &str) -> bool {
        let clean_cur = current.trim_start_matches('v');
        let clean_rem = remote.trim_start_matches('v');

        match (Version::parse(clean_cur), Version::parse(clean_rem)) {
            (Ok(cur), Ok(rem)) => rem > cur,
            _ => false,
        }
    }

    /// Cleans up any leftover .old.exe or .new files from previous updates
    pub fn cleanup_old_binaries() {
        if let Ok(exe_path) = std::env::current_exe()
            && let Some(parent) = exe_path.parent()
        {
            let stem = exe_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("drop-bridge");
            let old_bin = parent.join(format!("{}.old.exe", stem));
            if old_bin.exists() {
                let _ = std::fs::remove_file(old_bin);
                info!("Cleaned up old binary file from previous update");
            }
            let new_bin_exe = parent.join(format!("{}.new.exe", stem));
            if new_bin_exe.exists() {
                let _ = std::fs::remove_file(new_bin_exe);
            }
            let new_bin = parent.join(format!("{}.new", stem));
            if new_bin.exists() {
                let _ = std::fs::remove_file(new_bin);
            }
        }
    }

    /// Returns true only for HTTPS download URLs pointing to this repository's GitHub Releases
    pub fn is_allowed_download_url(url: &str) -> bool {
        url.starts_with(ALLOWED_DOWNLOAD_PREFIX)
            && url.len() > ALLOWED_DOWNLOAD_PREFIX.len()
            && !url.contains("..")
            && !url.chars().any(char::is_whitespace)
    }

    /// Parses a SHA256SUMS.txt payload and returns the lowercase hex digest for `asset_name`
    pub fn parse_sha256sums(content: &str, asset_name: &str) -> Option<String> {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((hash, rest)) = trimmed.split_once(char::is_whitespace) else {
                continue;
            };
            let hash = hash.trim().to_ascii_lowercase();
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let name = rest.trim_start();
            let name = name.strip_prefix('*').unwrap_or(name);
            let name = name.strip_prefix("./").unwrap_or(name);
            if name == asset_name {
                return Some(hash);
            }
        }
        None
    }

    /// Verifies that `bytes` matches the expected SHA-256 hex digest using constant-time comparison
    pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
        let expected = expected_hex.trim().to_ascii_lowercase();
        if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Invalid SHA-256 digest format in SHA256SUMS.txt".to_string());
        }
        let actual = hex::encode(Sha256::digest(bytes));
        if crate::auth::constant_time_eq(&actual, &expected) {
            Ok(())
        } else {
            Err(format!(
                "SHA-256 checksum mismatch (expected {}, got {})",
                expected, actual
            ))
        }
    }

    /// Queries the latest GitHub release via GitHub API
    pub async fn fetch_latest_release() -> Result<GitHubRelease, String> {
        let url = format!(
            "https://api.github.com/repos/{}/{}/releases/latest",
            REPO_OWNER, REPO_NAME
        );

        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| format!("Failed to build HTTP client: {}", e))?;

        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Failed to query GitHub releases API: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("GitHub releases API returned HTTP {}", resp.status()));
        }

        resp.json::<GitHubRelease>()
            .await
            .map_err(|e| format!("Failed to parse GitHub release JSON: {}", e))
    }

    /// Checks for updates and performs hot-swap replacement if a newer version exists
    pub async fn check_and_update(notify_if_latest: bool, lang: Language) {
        if UPDATE_PENDING_RESTART.load(Ordering::SeqCst) {
            info!("Update already applied and waiting for idle restart; skipping check.");
            return;
        }

        let strings = crate::i18n::t(lang);
        info!("Checking for updates on GitHub...");
        let current_version = env!("CARGO_PKG_VERSION");

        let release = match Self::fetch_latest_release().await {
            Ok(r) => r,
            Err(e) => {
                warn!("Update check failed: {}", e);
                if notify_if_latest {
                    NotificationManager::notify_message(
                        strings.ui_title,
                        strings.update_offline,
                    );
                }
                return;
            }
        };

        if !Self::is_newer(current_version, &release.tag_name) {
            info!("Drop Bridge is up to date (version {})", current_version);
            if notify_if_latest {
                NotificationManager::notify_message(
                    strings.ui_title,
                    &format!("{} ({})", strings.update_latest_prefix, current_version),
                );
            }
            return;
        }

        info!(
            "Newer version found: {} (current: {})",
            release.tag_name, current_version
        );

        // Find matching binary asset for current OS and architecture
        #[cfg(all(windows, target_arch = "x86_64"))]
        let target_asset = release
            .assets
            .iter()
            .find(|a| {
                a.name.ends_with(".exe") && (a.name.contains("x64") || a.name.contains("x86_64"))
            })
            .or_else(|| release.assets.iter().find(|a| a.name.ends_with(".exe")));

        #[cfg(all(windows, target_arch = "aarch64"))]
        let target_asset = release
            .assets
            .iter()
            .find(|a| {
                a.name.ends_with(".exe") && (a.name.contains("arm64") || a.name.contains("aarch64"))
            })
            .or_else(|| release.assets.iter().find(|a| a.name.ends_with(".exe")));

        #[cfg(not(windows))]
        let is_appimage = std::env::var("APPIMAGE").is_ok();
        #[cfg(not(windows))]
        let target_asset = if is_appimage {
            release
                .assets
                .iter()
                .find(|a| a.name.ends_with(".AppImage"))
                .or_else(|| release.assets.iter().find(|a| a.name.contains("linux")))
        } else {
            release
                .assets
                .iter()
                .find(|a| a.name.contains("linux") && a.name.ends_with(".tar.gz"))
                .or_else(|| release.assets.iter().find(|a| a.name.contains("linux") || !a.name.contains("windows")))
        };

        if let Some(asset) = target_asset {
            info!("Found downloadable asset: {}", asset.name);
            let Some(checksums_asset) = release
                .assets
                .iter()
                .find(|a| a.name == SHA256SUMS_ASSET_NAME)
            else {
                error!(
                    "Release {} is missing {}; aborting update for security",
                    release.tag_name, SHA256SUMS_ASSET_NAME
                );
                return;
            };

            match Self::download_and_apply(
                &asset.name,
                &asset.browser_download_url,
                &checksums_asset.browser_download_url,
            )
            .await
            {
                Ok(_) => {
                    UPDATE_PENDING_RESTART.store(true, Ordering::SeqCst);
                    info!(
                        "Drop Bridge was silently updated to {} via GitHub",
                        release.tag_name
                    );
                    let msg = strings
                        .update_silent_done_fmt
                        .replace("{}", &release.tag_name);
                    NotificationManager::notify_message(strings.ui_title, &msg);

                    tokio::spawn(async move {
                        Self::restart_when_idle().await;
                    });
                }
                Err(e) => {
                    error!("Failed to apply update: {}", e);
                }
            }
        }
    }

    #[cfg(not(windows))]
    fn extract_binary_from_tar_gz(archive_bytes: &[u8], binary_name: &str) -> Result<Vec<u8>, String> {
        use flate2::read::GzDecoder;
        use std::io::Read;

        let decoder = GzDecoder::new(archive_bytes);
        let mut archive = tar::Archive::new(decoder);
        let entries = archive
            .entries()
            .map_err(|e| format!("Failed to read tar.gz archive entries: {}", e))?;

        for entry_res in entries {
            let mut entry =
                entry_res.map_err(|e| format!("Failed to read tar.gz archive entry: {}", e))?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let path = entry
                .path()
                .map_err(|e| format!("Failed to read archive entry path: {}", e))?;
            let matches = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == binary_name);
            if matches {
                let mut binary_bytes = Vec::new();
                entry
                    .read_to_end(&mut binary_bytes)
                    .map_err(|e| format!("Failed to extract {} from archive: {}", binary_name, e))?;
                if binary_bytes.is_empty() {
                    return Err(format!(
                        "Extracted {} binary from archive was empty",
                        binary_name
                    ));
                }
                return Ok(binary_bytes);
            }
        }

        Err(format!(
            "Binary '{}' not found in downloaded tar.gz archive",
            binary_name
        ))
    }

    /// Downloads, verifies SHA-256 checksum, and replaces the executable in-place
    async fn download_and_apply(
        asset_name: &str,
        download_url: &str,
        checksums_url: &str,
    ) -> Result<(), String> {
        if !Self::is_allowed_download_url(download_url) {
            return Err(format!("Blocked disallowed asset download URL: {}", download_url));
        }
        if !Self::is_allowed_download_url(checksums_url) {
            return Err(format!(
                "Blocked disallowed checksums download URL: {}",
                checksums_url
            ));
        }

        #[cfg(windows)]
        let current_exe = std::env::current_exe()
            .map_err(|e| format!("Failed to get current executable path: {}", e))?;

        #[cfg(not(windows))]
        let current_exe = if let Ok(appimage) = std::env::var("APPIMAGE") {
            if !appimage.is_empty() {
                std::path::PathBuf::from(appimage)
            } else {
                std::env::current_exe()
                    .map_err(|e| format!("Failed to get current executable path: {}", e))?
            }
        } else {
            std::env::current_exe()
                .map_err(|e| format!("Failed to get current executable path: {}", e))?
        };

        let parent_dir = current_exe
            .parent()
            .ok_or_else(|| "Failed to get exe directory".to_string())?;

        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .build()
            .map_err(|e| e.to_string())?;

        let checksums_resp = client
            .get(checksums_url)
            .send()
            .await
            .map_err(|e| format!("Failed to download {}: {}", SHA256SUMS_ASSET_NAME, e))?;

        if !checksums_resp.status().is_success() {
            return Err(format!(
                "{} download returned HTTP {}",
                SHA256SUMS_ASSET_NAME,
                checksums_resp.status()
            ));
        }

        let checksums_text = checksums_resp
            .text()
            .await
            .map_err(|e| format!("Failed to read {}: {}", SHA256SUMS_ASSET_NAME, e))?;

        let expected_sha256 = Self::parse_sha256sums(&checksums_text, asset_name).ok_or_else(|| {
            format!(
                "{} does not contain a checksum entry for {}",
                SHA256SUMS_ASSET_NAME, asset_name
            )
        })?;

        let resp = client
            .get(download_url)
            .send()
            .await
            .map_err(|e| format!("Failed to download update payload: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("Update download returned HTTP {}", resp.status()));
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Failed to read update stream: {}", e))?;

        if bytes.is_empty() {
            return Err("Downloaded update payload was empty".to_string());
        }

        Self::verify_sha256(&bytes, &expected_sha256)?;

        #[cfg(not(windows))]
        let payload_bytes: Vec<u8> = if asset_name.ends_with(".tar.gz") {
            Self::extract_binary_from_tar_gz(&bytes, "drop-bridge")?
        } else {
            bytes.to_vec()
        };

        #[cfg(windows)]
        let payload_bytes: &[u8] = &bytes;

        let ext = current_exe
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let new_temp_name = if ext.is_empty() {
            "drop-bridge.new".to_string()
        } else {
            format!("drop-bridge.new.{}", ext)
        };
        let new_exe_temp = parent_dir.join(new_temp_name);
        std::fs::write(&new_exe_temp, payload_bytes)
            .map_err(|e| format!("Failed to write downloaded update file: {}", e))?;

        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&new_exe_temp, std::fs::Permissions::from_mode(0o755));
        }

        // Perform safe in-place replacement
        Self::swap_executables(&current_exe, &new_exe_temp)
    }

    /// Swaps current running executable with the new one
    fn swap_executables(current: &Path, new: &Path) -> Result<(), String> {
        #[cfg(windows)]
        {
            let old_exe = current.with_extension("old.exe");
            if old_exe.exists() {
                let _ = std::fs::remove_file(&old_exe);
            }

            // In Windows, a running exe can be renamed
            std::fs::rename(current, &old_exe)
                .map_err(|e| format!("Failed to rename running exe to .old.exe: {}", e))?;

            // Rename new exe to the active exe name
            if let Err(e) = std::fs::rename(new, current) {
                // Rollback on failure
                let _ = std::fs::rename(&old_exe, current);
                return Err(format!("Failed to install new exe, rolled back: {}", e));
            }

            info!("Executable hot-swap completed successfully!");
            Ok(())
        }

        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(new, std::fs::Permissions::from_mode(0o755));
            std::fs::rename(new, current)
                .map_err(|e| format!("Failed to replace binary: {}", e))?;
            info!("Binary replacement completed successfully!");
            Ok(())
        }
    }

    /// Waits until the app has been idle for IDLE_RESTART_SECS, then restarts into the updated binary
    async fn restart_when_idle() {
        while !Self::is_idle_for(IDLE_RESTART_SECS) {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }

        info!("App has been idle for {}s. Restarting into updated binary...", IDLE_RESTART_SECS);
        crate::release_single_instance_lock();
        if let Err(e) = Self::spawn_updated_process() {
            error!("Failed to launch updated binary for restart: {}", e);
            return;
        }

        crate::ui::win_ui::close_window();
        std::process::exit(0);
    }

    /// Launches the updated executable minimized to the system tray
    fn spawn_updated_process() -> Result<(), String> {
        let exe_path = crate::autostart::AutostartManager::current_exe_path()?;
        let mut cmd = std::process::Command::new(&exe_path);
        cmd.arg("--minimized");
        cmd.spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to spawn {}: {}", exe_path.display(), e))
    }

    /// Spawns periodic silent background update check loop
    pub fn spawn_background_checker(config: SharedConfig) {
        tokio::spawn(async move {
            // Initial silent check 5 seconds after startup
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            {
                let (auto_update, lang) = {
                    let conf = read_config(&config);
                    (conf.auto_update, conf.language)
                };
                if auto_update {
                    info!("Running initial silent update check...");
                    Self::check_and_update(false, lang).await;
                }
            }

            // Periodic silent check every 1 hour
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600));
            loop {
                interval.tick().await;
                let (auto_update, lang) = {
                    let conf = read_config(&config);
                    (conf.auto_update, conf.language)
                };
                if auto_update {
                    info!("Running periodic silent background update check...");
                    Self::check_and_update(false, lang).await;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_comparison() {
        assert!(AutoUpdater::is_newer("0.1.0", "0.2.0"));
        assert!(AutoUpdater::is_newer("v0.1.0", "v0.1.1"));
        assert!(AutoUpdater::is_newer("0.1.0", "v1.0.0"));
        assert!(!AutoUpdater::is_newer("0.2.0", "0.1.0"));
        assert!(!AutoUpdater::is_newer("1.0.0", "1.0.0"));
        assert!(!AutoUpdater::is_newer("v1.0.0", "1.0.0"));
    }

    #[test]
    fn test_activity_tracking_and_idle_check() {
        AutoUpdater::record_activity();
        assert!(!AutoUpdater::is_idle_for(300));
        assert!(AutoUpdater::is_idle_for(0));
    }

    #[test]
    fn test_is_allowed_download_url() {
        assert!(AutoUpdater::is_allowed_download_url(
            "https://github.com/jorjanion/DropBridge/releases/download/v1.6.0/drop-bridge-windows-x64.exe"
        ));
        assert!(AutoUpdater::is_allowed_download_url(
            "https://github.com/jorjanion/DropBridge/releases/download/v1.6.0/SHA256SUMS.txt"
        ));
        assert!(!AutoUpdater::is_allowed_download_url(
            "https://github.com/jorjanion/DropBridge/releases/download/"
        ));
        assert!(!AutoUpdater::is_allowed_download_url(
            "http://github.com/jorjanion/DropBridge/releases/download/v1.6.0/drop-bridge.exe"
        ));
        assert!(!AutoUpdater::is_allowed_download_url(
            "https://evil.example.com/jorjanion/DropBridge/releases/download/v1.6.0/drop-bridge.exe"
        ));
        assert!(!AutoUpdater::is_allowed_download_url(
            "https://github.com/other/DropBridge/releases/download/v1.6.0/drop-bridge.exe"
        ));
        assert!(!AutoUpdater::is_allowed_download_url(
            "https://github.com/jorjanion/DropBridge/releases/download/v1.6.0/../evil.exe"
        ));
    }

    #[test]
    fn test_parse_sha256sums() {
        let hash_win = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let hash_lin = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";
        let content = format!(
            "# comment line\n\n{hash_win}  drop-bridge-windows-x64.exe\n{hash_lin} *drop-bridge-linux-x64.tar.gz\n"
        );

        assert_eq!(
            AutoUpdater::parse_sha256sums(&content, "drop-bridge-windows-x64.exe"),
            Some(hash_win.to_string())
        );
        assert_eq!(
            AutoUpdater::parse_sha256sums(&content, "drop-bridge-linux-x64.tar.gz"),
            Some(hash_lin.to_ascii_lowercase())
        );
        assert_eq!(
            AutoUpdater::parse_sha256sums(&content, "missing.bin"),
            None
        );
        assert_eq!(
            AutoUpdater::parse_sha256sums("not-a-hash  drop-bridge-windows-x64.exe", "drop-bridge-windows-x64.exe"),
            None
        );
    }

    #[test]
    fn test_verify_sha256() {
        let data = b"hello dropbridge";
        let expected = hex::encode(Sha256::digest(data));
        assert!(AutoUpdater::verify_sha256(data, &expected).is_ok());
        assert!(AutoUpdater::verify_sha256(data, &expected.to_ascii_uppercase()).is_ok());
        assert!(AutoUpdater::verify_sha256(b"tampered", &expected).is_err());
        assert!(AutoUpdater::verify_sha256(data, "short").is_err());
    }
}
