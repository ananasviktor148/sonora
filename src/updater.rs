//! Automatic update checker and installer for Sonora Hi-Res Audio Player.
//!
//! Queries GitHub Releases (`ananasviktor148/sonora`) on a background thread,
//! compares semantic versions against `CURRENT_VERSION`, streams the Windows
//! Inno Setup installer to `%APPDATA%\HiResAudioPlayer\updates\` with live
//! progress, verifies trusted GitHub HTTPS origins, SHA-256 digests, minisign
//! signatures, and PE headers, and launches a silent in-place upgrade that
//! automatically restarts Sonora.

#[cfg(not(target_os = "android"))]
use crate::update_trust::{
    sidecar_path, verify_staged_update_artifact, verify_update_artifact_with_embedded_key,
    MAX_SIDECAR_BYTES,
};
use serde::Deserialize;
use std::cmp::Ordering;
#[cfg(not(target_os = "android"))]
use std::fs;
#[cfg(not(target_os = "android"))]
use std::io::{Read, Write};
use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::sync::{Arc, Mutex};
#[cfg(not(target_os = "android"))]
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CURRENT_RELEASE_TITLE: &str =
    "Sonora v1.2.5 — Signed Updates, Plugin Security & Desktop UI Readability";
pub const CURRENT_RELEASE_NOTES: &str = r###"## Security & Safer Updates
- **Cryptographically Signed Updates (Windows & Android)**: Every installer and APK download is verified fail-closed against a published SHA-256 digest and Ed25519 minisign signature before staging and again before installation.
- **Safer Auto-Download Default**: Background auto-download is now off by default on both Desktop and Android (update checks remain on, and you can opt back in anytime inside Software Updates).
- **Plugin Protections**: Native plugin libraries and now-playing file writes are confined strictly inside each plugin folder (blocking `..`, absolute paths, and symlink/dangling-symlink escapes), webhooks require HTTPS, and plugins requesting native code, commands, or webhooks require explicit confirmation (re-prompting if capabilities change).

## Windows Desktop UI Overhaul
- **12 px Minimum Font & Calmer Hierarchy**: Raised all small 8–11 px text labels to a 12 px minimum floor with cleaner proportional typography on controls and plain-English labels.
- **Collapsible Library & Full-Width Settings Tabs**: Added a `Library` toggle to hide/show the left sidebar anytime, and automatically hide the right Lyrics sidebar on settings tabs (`Upsampler`, `Multi-Channel`, `EQ`, `Plugins`) so controls never squeeze or wrap.
- **Larger Now Playing Art & Overhauled EQ**: Enlarged Now Playing album artwork to 224 px, tightened the spectrum well and made Signal Chain details collapsible, replaced tiny vertical EQ sliders with custom tactile 30×14 px hardware faders (double-click to reset), and added a calibrated dB & frequency grid to the EQ response curve.
"###;
pub const GITHUB_REPO: &str = "ananasviktor148/sonora";
pub const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/ananasviktor148/sonora/releases/latest";
pub const GITHUB_RELEASES_PAGE: &str = "https://github.com/ananasviktor148/sonora/releases";
/// Minimum interval (6 hours) between automatic startup checks.
pub const AUTO_CHECK_INTERVAL_SECS: u64 = 6 * 3600;

/// Parsed semantic version (`major.minor.patch[-pre]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().trim_start_matches(['v', 'V']);
        if trimmed.is_empty() {
            return None;
        }
        // Strip build metadata (+...)
        let without_build = trimmed.split('+').next()?;
        let (core, pre) = match without_build.split_once('-') {
            Some((c, p)) if !p.is_empty() => (c, Some(p.to_string())),
            _ => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
        let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater, // 1.0.0 > 1.0.0-rc.1
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Returns `true` if `candidate` is strictly newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (SemVer::parse(current), SemVer::parse(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Returns `true` when Sonora just upgraded from a previous version and should display
/// the in-app What's New / Patch Notes modal on startup.
pub fn should_show_post_update_notes(
    config_existed: bool,
    last_seen: Option<&str>,
    current: &str,
) -> bool {
    if std::env::var_os("SONORA_DISABLE_AUTO_UPDATE").is_some() {
        return false;
    }
    match last_seen.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(prev) => prev != current.trim(),
        None => config_existed,
    }
}

/// Validates that an update download URL uses HTTPS and belongs to GitHub's release domains.
pub fn is_trusted_download_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        host.as_str(),
        "github.com"
            | "api.github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    )
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubReleaseApi {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAssetApi>,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubAssetApi {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Metadata for a discovered GitHub release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Clean version string without leading `v` (e.g. `"1.1.0"`).
    pub version: String,
    /// Original tag name (e.g. `"v1.1.0"`).
    pub tag_name: String,
    /// Release display title.
    pub title: String,
    /// Markdown release notes body.
    pub notes: String,
    /// Public GitHub Release HTML page URL.
    pub html_url: String,
    /// Published ISO date (`YYYY-MM-DD`).
    pub published_date: String,
    /// Preferred Windows installer asset name (e.g. `"Sonora-Setup-1.1.0-x64.exe"`).
    pub asset_name: Option<String>,
    /// Direct HTTPS download URL for the Windows installer asset.
    pub download_url: Option<String>,
    /// Expected installer size in bytes.
    pub asset_size: Option<u64>,
    /// Direct HTTPS download URL for the published SHA-256 sidecar (`<asset>.sha256`).
    pub sha256_url: Option<String>,
    /// Direct HTTPS download URL for the detached minisign signature (`<asset>.minisig`).
    pub minisig_url: Option<String>,
}

fn find_sidecar_asset<'a>(
    assets: &'a [GitHubAssetApi],
    asset_name: &str,
    suffix: &str,
) -> Option<&'a GitHubAssetApi> {
    let want = format!("{}{}", asset_name, suffix);
    assets.iter().find(|a| {
        a.name.eq_ignore_ascii_case(&want) && is_trusted_download_url(&a.browser_download_url)
    })
}

/// Parse GitHub `/releases/latest` JSON and select the best desktop installer asset.
pub fn parse_github_release_json(json_str: &str) -> Result<ReleaseInfo, String> {
    let api: GitHubReleaseApi =
        serde_json::from_str(json_str).map_err(|e| format!("Invalid release JSON: {}", e))?;
    if api.draft || api.prerelease {
        return Err("Latest release is a draft or prerelease".to_string());
    }
    let clean_version = api
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    if SemVer::parse(&clean_version).is_none() {
        return Err(format!("Unrecognized release tag '{}'", api.tag_name));
    }

    // Prefer Windows Inno Setup installer (`Sonora-Setup-*.exe`), then any `.exe`.
    let preferred_asset = api
        .assets
        .iter()
        .find(|a| {
            let l = a.name.to_ascii_lowercase();
            l.ends_with(".exe") && (l.contains("setup") || l.contains("installer"))
        })
        .or_else(|| {
            api.assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        })
        .filter(|a| is_trusted_download_url(&a.browser_download_url));

    let html_url = api
        .html_url
        .filter(|u| is_trusted_download_url(u))
        .unwrap_or_else(|| GITHUB_RELEASES_PAGE.to_string());

    let published_date = api
        .published_at
        .as_deref()
        .and_then(|s| s.get(..10))
        .unwrap_or("")
        .to_string();

    let title = api
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Sonora {}", api.tag_name));

    let notes = api
        .body
        .unwrap_or_default()
        .replace("\r\n", "\n")
        .trim()
        .to_string();

    Ok(ReleaseInfo {
        version: clean_version,
        tag_name: api.tag_name,
        title,
        notes,
        html_url,
        published_date,
        asset_name: preferred_asset.map(|a| a.name.clone()),
        download_url: preferred_asset.map(|a| a.browser_download_url.clone()),
        asset_size: preferred_asset.and_then(|a| (a.size > 0).then_some(a.size)),
        sha256_url: preferred_asset.and_then(|a| {
            find_sidecar_asset(&api.assets, &a.name, ".sha256")
                .map(|s| s.browser_download_url.clone())
        }),
        minisig_url: preferred_asset.and_then(|a| {
            find_sidecar_asset(&api.assets, &a.name, ".minisig")
                .map(|s| s.browser_download_url.clone())
        }),
    })
}

/// Live state machine for the background update checker & downloader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate {
        latest_version: String,
        checked_at_unix: u64,
    },
    Available(ReleaseInfo),
    Downloading {
        release: ReleaseInfo,
        downloaded: u64,
        total: Option<u64>,
    },
    ReadyToInstall {
        release: ReleaseInfo,
        installer_path: PathBuf,
    },
    Installing {
        version: String,
    },
    Error(String),
}

impl UpdateState {
    pub fn release(&self) -> Option<&ReleaseInfo> {
        match self {
            Self::Available(r)
            | Self::Downloading { release: r, .. }
            | Self::ReadyToInstall { release: r, .. } => Some(r),
            _ => None,
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading { .. } | Self::Installing { .. }
        )
    }
}

/// Current Unix timestamp in seconds.
#[cfg(not(target_os = "android"))]
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(not(target_os = "android"))]
fn sanitize_filename(name: &str) -> String {
    let base = std::path::Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Sonora-Setup.exe");
    base.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(not(target_os = "android"))]
fn has_valid_pe_header(path: &std::path::Path) -> bool {
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic).is_ok() && magic == *b"MZ"
}

/// Non-blocking desktop update manager backed by GitHub Releases.
#[cfg(not(target_os = "android"))]
pub struct UpdateManager {
    state: Arc<Mutex<UpdateState>>,
    updates_dir: PathBuf,
}

#[cfg(not(target_os = "android"))]
impl UpdateManager {
    pub fn new(updates_dir: PathBuf) -> Self {
        Self {
            state: Arc::new(Mutex::new(UpdateState::Idle)),
            updates_dir,
        }
    }

    pub fn snapshot(&self) -> UpdateState {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or(UpdateState::Idle)
    }

    /// Returns true if an automatic startup check is allowed and due.
    pub fn should_auto_check(enabled: bool, last_checked_unix: u64) -> bool {
        if !enabled {
            return false;
        }
        if std::env::var_os("SONORA_DISABLE_AUTO_UPDATE").is_some() {
            return false;
        }
        let now = now_unix_secs();
        now.saturating_sub(last_checked_unix) >= AUTO_CHECK_INTERVAL_SECS
    }

    /// Spawn a background thread to check GitHub Releases for a newer version.
    ///
    /// When `auto_download` is true and a non-skipped newer version has a Windows installer
    /// asset, the worker immediately streams the installer into `updates_dir` so the user
    /// can click "Install & Restart" with zero wait.
    pub fn check_for_updates(
        &self,
        manual: bool,
        auto_download: bool,
        skipped_version: Option<String>,
    ) {
        {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            if st.is_busy() {
                return;
            }
            *st = UpdateState::Checking;
        }

        let state_arc = Arc::clone(&self.state);
        let updates_dir = self.updates_dir.clone();

        std::thread::Builder::new()
            .name("sonora-updater".into())
            .spawn(move || {
                match fetch_latest_release() {
                    Ok(release) => {
                        let checked_at = now_unix_secs();
                        if !is_newer_version(CURRENT_VERSION, &release.version) {
                            if let Ok(mut st) = state_arc.lock() {
                                *st = UpdateState::UpToDate {
                                    latest_version: release.version,
                                    checked_at_unix: checked_at,
                                };
                            }
                            return;
                        }

                        // If already downloaded & valid in updates_dir, jump straight to ReadyToInstall
                        if let Some(ref asset_name) = release.asset_name {
                            let staged = updates_dir.join(sanitize_filename(asset_name));
                            let size_ok = release
                                .asset_size
                                .map(|exp| {
                                    fs::metadata(&staged)
                                        .map(|m| m.len() == exp)
                                        .unwrap_or(false)
                                })
                                .unwrap_or_else(|| {
                                    fs::metadata(&staged)
                                        .map(|m| m.len() > 65_536)
                                        .unwrap_or(false)
                                });
                            if staged.exists()
                                && size_ok
                                && has_valid_pe_header(&staged)
                                && verify_staged_update_artifact(&staged).is_ok()
                            {
                                if let Ok(mut st) = state_arc.lock() {
                                    *st = UpdateState::ReadyToInstall {
                                        release,
                                        installer_path: staged,
                                    };
                                }
                                return;
                            }
                        }

                        let is_skipped =
                            !manual && skipped_version.as_deref() == Some(release.version.as_str());

                        if !is_skipped
                            && auto_download
                            && cfg!(target_os = "windows")
                            && release.download_url.is_some()
                        {
                            download_release_blocking(&state_arc, &updates_dir, release);
                        } else if let Ok(mut st) = state_arc.lock() {
                            *st = UpdateState::Available(release);
                        }
                    }
                    Err(err) => {
                        log::warn!("Sonora update check failed: {}", err);
                        if let Ok(mut st) = state_arc.lock() {
                            if manual {
                                *st = UpdateState::Error(err);
                            } else {
                                // Stay quiet on startup if offline or rate-limited
                                *st = UpdateState::Idle;
                            }
                        }
                    }
                }
            })
            .ok();
    }

    /// Manually start downloading the currently discovered release installer in the background.
    pub fn start_download(&self, release: ReleaseInfo) {
        {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            if st.is_busy() {
                return;
            }
            let total = release.asset_size;
            *st = UpdateState::Downloading {
                release: release.clone(),
                downloaded: 0,
                total,
            };
        }

        let state_arc = Arc::clone(&self.state);
        let updates_dir = self.updates_dir.clone();

        std::thread::Builder::new()
            .name("sonora-update-dl".into())
            .spawn(move || {
                download_release_blocking(&state_arc, &updates_dir, release);
            })
            .ok();
    }

    /// Launch the downloaded Windows Inno Setup installer in silent auto-restart mode.
    /// Returns `Ok(())` when the installer process has spawned and Sonora should exit cleanly.
    pub fn launch_installer(
        &self,
        installer_path: &std::path::Path,
        version: &str,
    ) -> Result<(), String> {
        if !installer_path.exists() {
            return Err("Downloaded installer file is missing. Please download again.".to_string());
        }
        #[cfg(target_os = "windows")]
        {
            if !has_valid_pe_header(installer_path) {
                return Err("Downloaded file is not a valid Windows executable.".to_string());
            }
            verify_staged_update_artifact(installer_path)?;
            if let Ok(mut st) = self.state.lock() {
                *st = UpdateState::Installing {
                    version: version.to_string(),
                };
            }
            std::process::Command::new(installer_path)
                .args([
                    "/SILENT",
                    "/SUPPRESSMSGBOXES",
                    "/NORESTART",
                    "/CLOSEAPPLICATIONS",
                    "/RESTARTAPPLICATIONS",
                ])
                .spawn()
                .map_err(|e| format!("Failed to start installer: {}", e))?;
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = version;
            Err("In-place installer launch is supported on Windows; open the GitHub Release page instead.".to_string())
        }
    }
}

#[cfg(not(target_os = "android"))]
fn build_http_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(format!("Sonora-HiRes-Player/{}", CURRENT_VERSION))
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))
}

#[cfg(not(target_os = "android"))]
fn fetch_latest_release() -> Result<ReleaseInfo, String> {
    let client = build_http_client(15)?;
    let resp = client
        .get(GITHUB_RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Could not reach GitHub: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub API returned HTTP {}",
            resp.status().as_u16()
        ));
    }
    let body = resp
        .text()
        .map_err(|e| format!("Failed to read release response: {}", e))?;
    parse_github_release_json(&body)
}

#[cfg(not(target_os = "android"))]
fn download_release_blocking(
    state_arc: &Arc<Mutex<UpdateState>>,
    updates_dir: &std::path::Path,
    release: ReleaseInfo,
) {
    let Some(url) = release.download_url.clone() else {
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Available(release);
        }
        return;
    };
    if !is_trusted_download_url(&url) {
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error("Refused untrusted update download URL.".to_string());
        }
        return;
    }

    // Fail fast before downloading the multi-MB installer if required trust metadata or key is missing
    if let Err(e) = crate::update_trust::production_public_key() {
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error(e);
        }
        return;
    }
    if release.sha256_url.is_none() {
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error(
                "Release is missing the SHA-256 digest file; refusing to download.".to_string(),
            );
        }
        return;
    }
    if release.minisig_url.is_none() {
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error(
                "Release is missing the minisign signature file; refusing to download.".to_string(),
            );
        }
        return;
    }

    if let Err(e) = fs::create_dir_all(updates_dir) {
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error(format!("Could not create updates folder: {}", e));
        }
        return;
    }

    let filename = sanitize_filename(
        release
            .asset_name
            .as_deref()
            .unwrap_or("Sonora-Setup-latest-x64.exe"),
    );
    let final_path = updates_dir.join(&filename);
    let part_path = updates_dir.join(format!("{}.part", filename));

    // Clean up older staged installers so %APPDATA%\HiResAudioPlayer\updates stays tidy
    if let Ok(entries) = fs::read_dir(updates_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let keep_sha = sidecar_path(&final_path, ".sha256");
            let keep_sig = sidecar_path(&final_path, ".minisig");
            if p != final_path && p != keep_sha && p != keep_sig {
                let _ = fs::remove_file(p);
            }
        }
    }

    let client = match build_http_client(300) {
        Ok(c) => c,
        Err(e) => {
            if let Ok(mut st) = state_arc.lock() {
                *st = UpdateState::Error(e);
            }
            return;
        }
    };

    let mut resp = match client.get(&url).send() {
        Ok(r) => r,
        Err(e) => {
            if let Ok(mut st) = state_arc.lock() {
                *st = UpdateState::Error(format!("Download failed: {}", e));
            }
            return;
        }
    };

    if !resp.status().is_success() {
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error(format!(
                "Download server returned HTTP {}",
                resp.status().as_u16()
            ));
        }
        return;
    }

    // Verify final redirected URL is also on a trusted GitHub host
    if !is_trusted_download_url(resp.url().as_str()) {
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error("Update download redirected to untrusted host.".to_string());
        }
        return;
    }

    let total = resp.content_length().or(release.asset_size);
    if let Ok(mut st) = state_arc.lock() {
        *st = UpdateState::Downloading {
            release: release.clone(),
            downloaded: 0,
            total,
        };
    }

    let mut file = match fs::File::create(&part_path) {
        Ok(f) => f,
        Err(e) => {
            if let Ok(mut st) = state_arc.lock() {
                *st = UpdateState::Error(format!("Could not write installer file: {}", e));
            }
            return;
        }
    };

    let mut buf = [0u8; 32_768];
    let mut downloaded = 0u64;
    let mut last_report = 0u64;
    loop {
        match resp.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(e) = file.write_all(&buf[..n]) {
                    let _ = fs::remove_file(&part_path);
                    if let Ok(mut st) = state_arc.lock() {
                        *st = UpdateState::Error(format!("Write error: {}", e));
                    }
                    return;
                }
                downloaded += n as u64;
                if downloaded.saturating_sub(last_report) >= 65_536 {
                    last_report = downloaded;
                    if let Ok(mut st) = state_arc.lock() {
                        *st = UpdateState::Downloading {
                            release: release.clone(),
                            downloaded,
                            total,
                        };
                    }
                }
            }
            Err(e) => {
                let _ = fs::remove_file(&part_path);
                if let Ok(mut st) = state_arc.lock() {
                    *st = UpdateState::Error(format!("Network read error: {}", e));
                }
                return;
            }
        }
    }

    if let Err(e) = file.flush() {
        let _ = fs::remove_file(&part_path);
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error(format!("Flush error: {}", e));
        }
        return;
    }
    drop(file);

    if downloaded < 65_536
        || (filename.to_ascii_lowercase().ends_with(".exe") && !has_valid_pe_header(&part_path))
    {
        let _ = fs::remove_file(&part_path);
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error("Downloaded installer failed integrity check.".to_string());
        }
        return;
    }

    if let Err(e) =
        download_and_verify_sidecars(&client, &release, &part_path, updates_dir, &filename)
    {
        let _ = fs::remove_file(&part_path);
        let _ = fs::remove_file(sidecar_path(&updates_dir.join(&filename), ".sha256"));
        let _ = fs::remove_file(sidecar_path(&updates_dir.join(&filename), ".minisig"));
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error(e);
        }
        return;
    }

    let _ = fs::remove_file(&final_path);
    if let Err(e) = fs::rename(&part_path, &final_path) {
        let _ = fs::remove_file(&part_path);
        if let Ok(mut st) = state_arc.lock() {
            *st = UpdateState::Error(format!("Could not finalize installer: {}", e));
        }
        return;
    }

    if let Ok(mut st) = state_arc.lock() {
        *st = UpdateState::ReadyToInstall {
            release,
            installer_path: final_path,
        };
    }
}

#[cfg(not(target_os = "android"))]
fn download_and_verify_sidecars(
    client: &reqwest::blocking::Client,
    release: &ReleaseInfo,
    artifact_path: &PathBuf,
    updates_dir: &std::path::Path,
    filename: &str,
) -> Result<(), String> {
    let sha_url = release.sha256_url.as_deref().ok_or_else(|| {
        "Release is missing the SHA-256 digest file; refusing to install.".to_string()
    })?;
    let sig_url = release.minisig_url.as_deref().ok_or_else(|| {
        "Release is missing the minisign signature file; refusing to install.".to_string()
    })?;

    let sha_text = download_trusted_sidecar(client, sha_url)?;
    let sig_text = download_trusted_sidecar(client, sig_url)?;
    verify_update_artifact_with_embedded_key(artifact_path, &sha_text, &sig_text)?;

    let final_artifact = updates_dir.join(filename);
    fs::write(
        sidecar_path(&final_artifact, ".sha256"),
        sha_text.as_bytes(),
    )
    .map_err(|e| format!("Could not store SHA-256 digest: {}", e))?;
    fs::write(
        sidecar_path(&final_artifact, ".minisig"),
        sig_text.as_bytes(),
    )
    .map_err(|e| format!("Could not store minisign signature: {}", e))?;
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn download_trusted_sidecar(
    client: &reqwest::blocking::Client,
    url: &str,
) -> Result<String, String> {
    if !is_trusted_download_url(url) {
        return Err("Refused untrusted update sidecar URL.".to_string());
    }
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Could not download update sidecar: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Update sidecar server returned HTTP {}",
            resp.status().as_u16()
        ));
    }
    if !is_trusted_download_url(resp.url().as_str()) {
        return Err("Update sidecar redirected to untrusted host.".to_string());
    }
    let mut bytes = Vec::new();
    let limit = (MAX_SIDECAR_BYTES + 1) as u64;
    resp.take(limit)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Could not read update sidecar: {}", e))?;
    if bytes.len() > MAX_SIDECAR_BYTES {
        return Err("Update sidecar file is too large.".to_string());
    }
    String::from_utf8(bytes).map_err(|_| "Update sidecar is not valid UTF-8.".to_string())
}

/// Open a URL in the system default web browser.
#[cfg(not(target_os = "android"))]
pub fn open_url_in_browser(url: &str) {
    if !is_trusted_download_url(url) {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

/// Format byte count cleanly (e.g. `"5.8 MB"`).
pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;

    #[test]
    fn semver_parsing_and_ordering_work() {
        assert!(is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("1.0.0", "v1.1.0"));
        assert!(is_newer_version("1.2.0", "1.10.0"));
        assert!(is_newer_version("1.1.0-rc.1", "1.1.0"));
        assert!(!is_newer_version("1.0.0", "v1.0.0"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
        assert!(!is_newer_version("1.0.0", "1.0.0-beta.1"));
        assert!(!is_newer_version("1.0.0", "not-a-version"));
    }

    #[test]
    fn trusted_download_url_enforces_https_and_github_hosts() {
        assert!(is_trusted_download_url(
            "https://github.com/ananasviktor148/sonora/releases/download/v1.1.0/Sonora-Setup-1.1.0-x64.exe"
        ));
        assert!(is_trusted_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset-123/foo.exe"
        ));
        assert!(!is_trusted_download_url(
            "http://github.com/ananasviktor148/sonora/releases/download/v1.1.0/Sonora-Setup-1.1.0-x64.exe"
        ));
        assert!(!is_trusted_download_url(
            "https://evil.example.com/Sonora-Setup-1.1.0-x64.exe"
        ));
    }

    #[test]
    fn parses_github_release_and_prefers_windows_setup_installer() {
        let sample = r###"{
            "tag_name": "v1.2.0",
            "name": "Sonora v1.2.0 — Atelier R1",
            "body": "## Highlights\r\n- Atelier R1 Light & Dark\r\n- Peace Parametric EQ",
            "html_url": "https://github.com/ananasviktor148/sonora/releases/tag/v1.2.0",
            "published_at": "2026-12-12T18:00:00Z",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "Sonora-1.2.0-arm64.apk",
                    "browser_download_url": "https://github.com/ananasviktor148/sonora/releases/download/v1.2.0/Sonora-1.2.0-arm64.apk",
                    "size": 12000000
                },
                {
                    "name": "Sonora-Setup-1.2.0-x64.exe",
                    "browser_download_url": "https://github.com/ananasviktor148/sonora/releases/download/v1.2.0/Sonora-Setup-1.2.0-x64.exe",
                    "size": 6123456
                }
            ]
        }"###;

        let rel = parse_github_release_json(sample).expect("release should parse");
        assert_eq!(rel.version, "1.2.0");
        assert_eq!(rel.published_date, "2026-12-12");
        assert_eq!(
            rel.asset_name.as_deref(),
            Some("Sonora-Setup-1.2.0-x64.exe")
        );
        assert_eq!(rel.asset_size, Some(6_123_456));
        assert!(rel.sha256_url.is_none());
        assert!(rel.minisig_url.is_none());
        assert!(rel.notes.contains("Atelier R1"));
        assert!(is_newer_version("1.0.0", &rel.version));
    }

    #[test]
    fn parses_github_release_digest_and_minisig_sidecars() {
        let sample = r###"{
            "tag_name": "v1.2.0",
            "name": "Sonora v1.2.0",
            "body": "notes",
            "html_url": "https://github.com/ananasviktor148/sonora/releases/tag/v1.2.0",
            "published_at": "2026-12-12T18:00:00Z",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "Sonora-Setup-1.2.0-x64.exe",
                    "browser_download_url": "https://github.com/ananasviktor148/sonora/releases/download/v1.2.0/Sonora-Setup-1.2.0-x64.exe",
                    "size": 6123456
                },
                {
                    "name": "Sonora-Setup-1.2.0-x64.exe.sha256",
                    "browser_download_url": "https://github.com/ananasviktor148/sonora/releases/download/v1.2.0/Sonora-Setup-1.2.0-x64.exe.sha256",
                    "size": 90
                },
                {
                    "name": "Sonora-Setup-1.2.0-x64.exe.minisig",
                    "browser_download_url": "https://github.com/ananasviktor148/sonora/releases/download/v1.2.0/Sonora-Setup-1.2.0-x64.exe.minisig",
                    "size": 320
                }
            ]
        }"###;
        let rel = parse_github_release_json(sample).expect("release should parse");
        assert_eq!(
            rel.sha256_url.as_deref(),
            Some("https://github.com/ananasviktor148/sonora/releases/download/v1.2.0/Sonora-Setup-1.2.0-x64.exe.sha256")
        );
        assert_eq!(
            rel.minisig_url.as_deref(),
            Some("https://github.com/ananasviktor148/sonora/releases/download/v1.2.0/Sonora-Setup-1.2.0-x64.exe.minisig")
        );
    }

    #[test]
    fn auto_update_config_defaults_and_backward_compat() {
        let legacy: AppConfig = serde_json::from_str("{}").expect("legacy config parses");
        assert!(legacy.auto_update.enabled);
        assert!(!legacy.auto_update.auto_download);
        assert!(legacy.auto_update.skipped_version.is_none());
        assert_eq!(legacy.auto_update.last_checked_unix, 0);
        assert!(legacy.auto_update.last_seen_version.is_none());
        assert!(legacy.auto_update.pending_patch_notes_body.is_none());
    }

    #[test]
    fn post_update_patch_notes_triggers_only_after_upgrade() {
        // Fresh install (no previous config on disk): do not pop patch notes
        assert!(!should_show_post_update_notes(false, None, "1.2.0"));
        // Upgrading from v1.1.0 (existing config, no last_seen_version yet): show patch notes
        assert!(should_show_post_update_notes(true, None, "1.2.0"));
        // Already seen v1.2.0: do not show again
        assert!(!should_show_post_update_notes(true, Some("1.2.0"), "1.2.0"));
        // Upgraded from v1.2.0 -> v1.3.0: show patch notes
        assert!(should_show_post_update_notes(true, Some("1.2.0"), "1.3.0"));
    }
}
