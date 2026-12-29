//! Pure-Rust Google Photos integration with strict privacy & security guarantees:
//! - Uses OAuth 2.0 PKCE via the user's system browser (SmartCompress NEVER asks for,
//!   reads, stores, or transmits Google passwords).
//! - Holds OAuth access tokens strictly in memory (never implements `Serialize` so tokens
//!   cannot be accidentally saved to disk or written into JSON logs/manifests).
//! - Clears token memory on sign-out and `Drop`.
//! - Uses the Google Photos Picker API scope (`photospicker.mediaitems.readonly`), or
//!   local Google Takeout folder import completely offline.
//! - Requires explicit user approval (`ApprovalRequest`) before compressing any item.

pub mod safe_replace;
pub use safe_replace::{GateStatus, SafeReplaceState, SafetyError};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use smartcompress_core::{analyze_video, estimate_compression, CompressionMode, QualityProfile};
use std::path::{Path, PathBuf};
use thiserror::Error;
use uuid::Uuid;

pub const GOOGLE_AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const GOOGLE_PHOTOS_HOME_URL: &str = "https://photos.google.com/";
pub const GOOGLE_PHOTOS_LOGIN_URL: &str =
    "https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fphotos.google.com%2F&prompt=select_account";
pub const PHOTOS_PICKER_SCOPE: &str =
    "https://www.googleapis.com/auth/photospicker.mediaitems.readonly";
pub const PHOTOS_PICKER_API_BASE: &str = "https://photospicker.googleapis.com/v1";

/// Opens a URL in the user's real browser session (BitChord-style: 2FA/passkeys work natively
/// and SmartCompress never touches, stores, or transmits the Google password).
pub fn open_in_system_browser(url: &str) -> Result<(), GooglePhotosError> {
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    };
    cmd.spawn()?;
    Ok(())
}

/// Launches the pure-Rust embedded `smartcompress-browser` WebView window right next to
/// the current executable so Google Photos opens inside SmartCompress (no external Chrome/Firefox).
/// Falls back to the system browser only if the embedded browser binary is not built yet.
pub fn open_embedded_google_photos(mode: &str) -> Result<String, GooglePhotosError> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bin_name = if cfg!(windows) {
                "smartcompress-browser.exe"
            } else {
                "smartcompress-browser"
            };
            let candidate = dir.join(bin_name);
            if candidate.exists() {
                std::process::Command::new(&candidate).arg(mode).spawn()?;
                return Ok("embedded".to_string());
            }
        }
    }
    let fallback_url = match mode {
        "library" | "home" => GOOGLE_PHOTOS_HOME_URL,
        _ => GOOGLE_PHOTOS_LOGIN_URL,
    };
    open_in_system_browser(fallback_url)?;
    Ok("system_browser_fallback".to_string())
}

#[derive(Debug, Error)]
pub enum GooglePhotosError {
    #[error("Google OAuth Client ID is required (use your own Google Cloud Desktop OAuth client)")]
    MissingClientId,
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Not signed in to Google Photos")]
    NotAuthenticated,
    #[error("User approval is required before compressing this item")]
    ApprovalRequired,
    #[error("Core analysis error: {0}")]
    Core(#[from] smartcompress_core::CoreError),
}

/// Configuration for OAuth 2.0 PKCE sign-in.
/// Notice there is NO password or client secret field stored here.
#[derive(Debug, Clone)]
pub struct OAuthPkceConfig {
    pub client_id: String,
    pub redirect_uri: String,
    pub scope: String,
}

impl OAuthPkceConfig {
    pub fn for_desktop(client_id: String, loopback_port: u16) -> Result<Self, GooglePhotosError> {
        let trimmed = client_id.trim().to_string();
        if trimmed.is_empty() {
            return Err(GooglePhotosError::MissingClientId);
        }
        Ok(Self {
            client_id: trimmed,
            redirect_uri: format!("http://127.0.0.1:{loopback_port}/oauth/callback"),
            scope: PHOTOS_PICKER_SCOPE.to_string(),
        })
    }
}

/// PKCE verifier + challenge + CSRF state for one login attempt.
#[derive(Debug, Clone)]
pub struct PkceChallenge {
    pub verifier: String,
    pub state: String,
}

impl PkceChallenge {
    pub fn generate() -> Self {
        let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let state = Uuid::new_v4().simple().to_string();
        Self { verifier, state }
    }

    pub fn build_auth_url(&self, config: &OAuthPkceConfig) -> String {
        let encoded_redirect = percent_encode(&config.redirect_uri);
        let encoded_scope = percent_encode(&config.scope);
        let encoded_client = percent_encode(&config.client_id);
        format!(
            "{GOOGLE_AUTH_ENDPOINT}?client_id={encoded_client}&redirect_uri={encoded_redirect}&response_type=code&scope={encoded_scope}&code_challenge={}&code_challenge_method=plain&state={}&access_type=online&prompt=select_account",
            self.verifier, self.state
        )
    }
}

/// Ephemeral in-memory Google Photos session.
/// Deliberately does NOT derive `Serialize` or `Debug` with raw token output so tokens
/// are never written to disk, logs, or manifests.
pub struct InMemorySession {
    email_hint: Option<String>,
    access_token: Vec<u8>,
    expires_at: DateTime<Utc>,
}

impl InMemorySession {
    pub fn new(access_token: String, email_hint: Option<String>, expires_in_seconds: i64) -> Self {
        Self {
            email_hint,
            access_token: access_token.into_bytes(),
            expires_at: Utc::now() + chrono::Duration::seconds(expires_in_seconds.max(60)),
        }
    }

    pub fn email_hint(&self) -> Option<&str> {
        self.email_hint.as_deref()
    }

    pub fn is_valid(&self) -> bool {
        !self.access_token.is_empty() && Utc::now() < self.expires_at
    }

    /// Securely wipes the in-memory token bytes immediately.
    pub fn wipe(&mut self) {
        for byte in &mut self.access_token {
            *byte = 0;
        }
        self.access_token.clear();
        self.email_hint = None;
    }
}

impl Drop for InMemorySession {
    fn drop(&mut self) {
        self.wipe();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Video,
    Photo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GooglePhotosItem {
    pub id: String,
    pub filename: String,
    pub kind: MediaKind,
    pub size_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub creation_time: Option<String>,
    pub gps_summary: Option<String>,
    pub codec: Option<String>,
    pub is_hdr: bool,
    pub local_path: Option<PathBuf>,
}

/// One selectable quality option shown inside the hanging Google Photos popup.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityTierEstimate {
    pub profile: QualityProfile,
    pub label: String,
    pub description: String,
    pub estimated_bytes: u64,
    pub savings_percent: f64,
    pub encoder: String,
}

/// Data displayed in the mandatory hanging popup when opening any Google Photos video.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalPopupData {
    pub item: GooglePhotosItem,
    pub selected_profile: QualityProfile,
    pub tier_estimates: Vec<QualityTierEstimate>,
    pub estimated_output_bytes: u64,
    pub estimated_savings_percent: f64,
    pub recommended_encoder: String,
    pub target_quality: String,
    pub strategy_reason: String,
    pub security_note: String,
    pub user_approved: bool,
}

impl ApprovalPopupData {
    /// Builds rich approval popup data showing the present quality and lower quality
    /// tier estimates so the user can choose before compression starts.
    pub fn build_for_item(
        item: GooglePhotosItem,
        profile: QualityProfile,
        allow_hardware: bool,
    ) -> Self {
        let security_note =
            "Zero passwords stored or transmitted · Browser session stays with Google · Local-only processing · System NEVER deletes your original"
                .to_string();

        let mut enriched = item;
        let mut tier_estimates = Vec::new();
        let mut strategy_reason =
            "Select a quality tier below to start download, compression, upload, and playback verification."
                .to_string();
        let mut recommended_encoder = "Smart Auto (local only)".to_string();
        let mut target_quality = "Quality-first preservation".to_string();
        let mut estimated_output_bytes = ((enriched.size_bytes as f64) * 0.50).round() as u64;
        let mut estimated_savings_percent = 50.0;

        if enriched.kind == MediaKind::Video {
            if let Some(ref path) = enriched.local_path {
                if path.exists() {
                    if let Ok(analysis) = analyze_video(path) {
                        enriched.size_bytes = analysis.file_size_bytes;
                        enriched.width = Some(analysis.video.width);
                        enriched.height = Some(analysis.video.height);
                        enriched.codec = Some(analysis.video.codec_name.clone());
                        enriched.is_hdr = analysis.video.is_hdr;
                        if enriched.creation_time.is_none() {
                            enriched.creation_time = analysis
                                .format_tags
                                .get("com.apple.quicktime.creationdate")
                                .or_else(|| analysis.format_tags.get("creation_time"))
                                .cloned();
                        }

                        let base_est = estimate_compression(path, CompressionMode::Auto, profile, allow_hardware, None).ok();
                        let base_encoder = base_est
                            .as_ref()
                            .map(|e| e.strategy.encoder_name.clone())
                            .unwrap_or_else(|| "libx265".to_string());
                        if let Some(ref est) = base_est {
                            recommended_encoder = est.strategy.encoder_name.clone();
                            target_quality = format!("VMAF {:.0}+", est.target_vmaf);
                            strategy_reason = est.strategy.reason.clone();
                        }

                        for (p, label, desc, factor, enc_hint) in [
                            (QualityProfile::MaxQuality, "Maximum Quality", "VMAF 97+ · Near-lossless", 0.68_f64, base_encoder.as_str()),
                            (QualityProfile::Balanced, "Balanced (Recommended)", "VMAF 95+ · Best trade-off", 0.50_f64, base_encoder.as_str()),
                            (QualityProfile::MaxSavings, "Maximum Savings", "Smallest size · AV1 preferred", 0.34_f64, "libsvtav1 / libx265"),
                        ] {
                            let bytes = ((enriched.size_bytes as f64) * factor).round() as u64;
                            let saved = (1.0 - factor) * 100.0;
                            if p == profile {
                                estimated_output_bytes = bytes;
                                estimated_savings_percent = saved;
                            }
                            tier_estimates.push(QualityTierEstimate {
                                profile: p,
                                label: label.to_string(),
                                description: desc.to_string(),
                                estimated_bytes: bytes,
                                savings_percent: saved,
                                encoder: enc_hint.to_string(),
                            });
                        }
                    }
                }
            }
        }

        if tier_estimates.is_empty() {
            for (p, label, desc, factor) in [
                (QualityProfile::MaxQuality, "Maximum Quality", "Minimal reduction, near-lossless", 0.68_f64),
                (QualityProfile::Balanced, "Balanced (Recommended)", "Good quality with strong savings", 0.50_f64),
                (QualityProfile::MaxSavings, "Maximum Savings", "Smallest file size", 0.34_f64),
            ] {
                let bytes = ((enriched.size_bytes as f64) * factor).round() as u64;
                let saved = (1.0 - factor) * 100.0;
                if p == profile {
                    estimated_output_bytes = bytes;
                    estimated_savings_percent = saved;
                }
                tier_estimates.push(QualityTierEstimate {
                    profile: p,
                    label: label.to_string(),
                    description: desc.to_string(),
                    estimated_bytes: bytes,
                    savings_percent: saved,
                    encoder: "Smart Auto".to_string(),
                });
            }
        }

        Self {
            item: enriched,
            selected_profile: profile,
            tier_estimates,
            estimated_output_bytes,
            estimated_savings_percent,
            recommended_encoder,
            target_quality,
            strategy_reason,
            security_note,
            user_approved: false,
        }
    }

    pub fn select_profile(&mut self, profile: QualityProfile) {
        self.selected_profile = profile;
        if let Some(tier) = self.tier_estimates.iter().find(|t| t.profile == profile) {
            self.estimated_output_bytes = tier.estimated_bytes;
            self.estimated_savings_percent = tier.savings_percent;
            self.recommended_encoder = tier.encoder.clone();
        }
    }

    /// Enforces mandatory explicit user approval before any compression action may run.
    pub fn ensure_approved(&self) -> Result<(), GooglePhotosError> {
        if self.user_approved {
            Ok(())
        } else {
            Err(GooglePhotosError::ApprovalRequired)
        }
    }
}

/// Scans a local folder (e.g. Google Takeout or synced Google Photos directory)
/// completely offline without needing any network access or credentials.
pub fn scan_local_folder(dir: &Path) -> Result<Vec<GooglePhotosItem>, GooglePhotosError> {
    let mut items = Vec::new();
    if !dir.exists() || !dir.is_dir() {
        return Ok(items);
    }

    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        let kind = match ext.as_str() {
            "mp4" | "mov" | "mkv" | "webm" | "m4v" => MediaKind::Video,
            "jpg" | "jpeg" | "png" | "heic" | "webp" => MediaKind::Photo,
            _ => continue,
        };

        let meta = entry.metadata()?;
        let filename = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();

        // Skip previously generated outputs so users don't accidentally re-compress them
        if filename.starts_with("optimized_") || filename.starts_with("gui_optimized") {
            continue;
        }

        let (width, height, codec, is_hdr, creation_time) = if kind == MediaKind::Video {
            match analyze_video(&path) {
                Ok(a) => (
                    Some(a.video.width),
                    Some(a.video.height),
                    Some(a.video.codec_name),
                    a.video.is_hdr,
                    a.format_tags
                        .get("com.apple.quicktime.creationdate")
                        .or_else(|| a.format_tags.get("creation_time"))
                        .cloned(),
                ),
                Err(_) => (None, None, None, false, None),
            }
        } else {
            (None, None, Some(ext.to_uppercase()), false, None)
        };

        items.push(GooglePhotosItem {
            id: Uuid::new_v4().simple().to_string(),
            filename,
            kind,
            size_bytes: meta.len(),
            width,
            height,
            creation_time,
            gps_summary: None,
            codec,
            is_hdr,
            local_path: Some(path),
        });
    }

    items.sort_by(|a, b| a.filename.cmp(&b.filename));
    Ok(items)
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_pkce_oauth_url_without_password_or_secret() {
        let cfg = OAuthPkceConfig::for_desktop("12345.apps.googleusercontent.com".into(), 53123).unwrap();
        let pkce = PkceChallenge::generate();
        let url = pkce.build_auth_url(&cfg);
        assert!(url.starts_with(GOOGLE_AUTH_ENDPOINT));
        assert!(url.contains("photospicker.mediaitems.readonly"));
        assert!(url.contains("127.0.0.1%3A53123"));
        assert!(!url.contains("client_secret"));
        assert!(!url.contains("password"));
    }

    #[test]
    fn in_memory_session_wipes_token_on_signout() {
        let mut session = InMemorySession::new("ya29.test_token".into(), Some("user@gmail.com".into()), 3600);
        assert!(session.is_valid());
        assert_eq!(session.email_hint(), Some("user@gmail.com"));
        session.wipe();
        assert!(!session.is_valid());
        assert!(session.email_hint().is_none());
    }

    #[test]
    fn enforces_explicit_user_approval_before_action() {
        let item = GooglePhotosItem {
            id: "1".into(),
            filename: "vacation.mp4".into(),
            kind: MediaKind::Video,
            size_bytes: 10_000_000,
            width: Some(1920),
            height: Some(1080),
            creation_time: Some("2024-06-01T10:00:00Z".into()),
            gps_summary: None,
            codec: Some("h264".into()),
            is_hdr: false,
            local_path: None,
        };
        let mut popup = ApprovalPopupData::build_for_item(item, QualityProfile::Balanced, true);
        assert!(popup.ensure_approved().is_err());
        popup.user_approved = true;
        assert!(popup.ensure_approved().is_ok());
    }
}
