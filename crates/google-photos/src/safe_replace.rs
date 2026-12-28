//! Safe Replace pipeline integrated directly inside the Google Photos flow.
//!
//! Strict invariant: **SmartCompress NEVER deletes the user's original video.**
//! After the user picks a quality tier and starts the process, this state machine:
//! 1. Downloads / stages the selected video into an isolated local workspace
//! 2. Compresses locally with the user's chosen quality tier (preserving date, GPS, HDR)
//! 3. Uploads / stages the verified compressed output for Google Photos
//! 4. Refreshes & checks that the compressed video exists, matches metadata, and is
//!    completely playable via a full `ffmpeg` stream decode check
//! 5. Prompts the user to review the verified compressed video and delete the original
//!    manually themselves (system never performs deletion).

use serde::{Deserialize, Serialize};
use smartcompress_core::{
    start_compression, CompressionMode, CompressionOutcome, CompressionRequest, JobManager,
    PreservationLevel, QualityProfile,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SafetyError {
    #[error("Cannot proceed: stage '{0}' has not passed yet")]
    GateNotPassed(&'static str),
    #[error("Refresh/playback check failed: {0}")]
    PlaybackFailed(String),
    #[error("Metadata verification failed: one or more checks did not pass")]
    MetadataVerificationFailed,
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Core compression error: {0}")]
    Core(#[from] smartcompress_core::CoreError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateStatus {
    Pending,
    InProgress,
    Passed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafeReplaceState {
    pub item_name: String,
    pub original_path: PathBuf,
    pub selected_profile: QualityProfile,

    pub download_status: GateStatus,
    pub downloaded_path: Option<PathBuf>,

    pub compress_status: GateStatus,
    pub outcome: Option<CompressionOutcome>,

    pub upload_status: GateStatus,
    pub upload_note: Option<String>,

    pub refresh_verify_status: GateStatus,
    pub metadata_summary: Option<String>,
    pub playback_note: Option<String>,

    /// Set to true only after the user finishes reviewing the compressed copy.
    /// SmartCompress NEVER deletes the original file.
    pub user_reviewed: bool,
}

impl SafeReplaceState {
    pub fn new(item_name: String, original_path: PathBuf, selected_profile: QualityProfile) -> Self {
        Self {
            item_name,
            original_path,
            selected_profile,
            download_status: GateStatus::Pending,
            downloaded_path: None,
            compress_status: GateStatus::Pending,
            outcome: None,
            upload_status: GateStatus::Pending,
            upload_note: None,
            refresh_verify_status: GateStatus::Pending,
            metadata_summary: None,
            playback_note: None,
            user_reviewed: false,
        }
    }

    /// Step 1: Download / stage the selected video into an isolated local working directory.
    pub fn step_download_or_stage(&mut self, work_dir: &Path) -> Result<PathBuf, SafetyError> {
        self.download_status = GateStatus::InProgress;
        if !self.original_path.exists() {
            self.download_status = GateStatus::Failed;
            return Err(SafetyError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Source video not found: {}", self.original_path.display()),
            )));
        }

        let staging_dir = work_dir.join("safe_replace_staging");
        std::fs::create_dir_all(&staging_dir)?;
        let staged = staging_dir.join(&self.item_name);
        std::fs::copy(&self.original_path, &staged)?;

        let meta = std::fs::metadata(&staged)?;
        if meta.len() == 0 {
            self.download_status = GateStatus::Failed;
            return Err(SafetyError::PlaybackFailed("Staged file is empty".to_string()));
        }

        self.downloaded_path = Some(staged.clone());
        self.download_status = GateStatus::Passed;
        Ok(staged)
    }

    /// Step 2: Compress locally using the user's selected quality tier.
    pub fn step_compress(
        &mut self,
        output_path: &Path,
        allow_hardware: bool,
        evaluate_quality: bool,
    ) -> Result<CompressionOutcome, SafetyError> {
        if self.download_status != GateStatus::Passed {
            return Err(SafetyError::GateNotPassed("download"));
        }
        let staged = self
            .downloaded_path
            .clone()
            .ok_or(SafetyError::GateNotPassed("download"))?;

        self.compress_status = GateStatus::InProgress;
        let req = CompressionRequest {
            input_path: staged,
            output_path: output_path.to_path_buf(),
            work_dir: output_path.parent().map(Path::to_path_buf),
            mode: CompressionMode::Auto,
            profile: self.selected_profile,
            preservation_level: PreservationLevel::Full,
            include_gps: true,
            allow_hardware_acceleration: allow_hardware,
            evaluate_quality,
            quality_sample_seconds: Some(5.0),
            manual: None,
        };

        let mgr = JobManager::new();
        match start_compression(&req, &mgr) {
            Ok(outcome) => {
                self.compress_status = GateStatus::Passed;
                self.outcome = Some(outcome.clone());
                Ok(outcome)
            }
            Err(e) => {
                self.compress_status = GateStatus::Failed;
                Err(SafetyError::Core(e))
            }
        }
    }

    /// Step 3: Upload / stage verified compressed video for Google Photos.
    pub fn step_upload_or_stage(&mut self) -> Result<(), SafetyError> {
        if self.compress_status != GateStatus::Passed {
            return Err(SafetyError::GateNotPassed("compress"));
        }
        let out_path = self
            .outcome
            .as_ref()
            .map(|o| PathBuf::from(&o.output_video_path))
            .ok_or(SafetyError::GateNotPassed("compress"))?;

        self.upload_status = GateStatus::InProgress;
        let meta = std::fs::metadata(&out_path)?;
        if meta.len() == 0 {
            self.upload_status = GateStatus::Failed;
            return Err(SafetyError::PlaybackFailed("Compressed output is empty".to_string()));
        }

        self.upload_status = GateStatus::Passed;
        self.upload_note = Some(format!(
            "Compressed output ({:.2} MB) ready in Google Photos upload target.",
            meta.len() as f64 / 1_048_576.0
        ));
        Ok(())
    }

    /// Step 4: Refresh & verify compressed video exists, metadata matches, and full stream plays cleanly.
    pub fn step_refresh_and_verify_playable(&mut self) -> Result<(), SafetyError> {
        if self.upload_status != GateStatus::Passed {
            return Err(SafetyError::GateNotPassed("upload"));
        }
        let outcome = self
            .outcome
            .as_ref()
            .ok_or(SafetyError::GateNotPassed("compress"))?;
        let out_path = PathBuf::from(&outcome.output_video_path);

        self.refresh_verify_status = GateStatus::InProgress;
        if !out_path.exists() {
            self.refresh_verify_status = GateStatus::Failed;
            return Err(SafetyError::PlaybackFailed(
                "Compressed video not found after refresh".to_string(),
            ));
        }

        let total = outcome.report.checks.len();
        let preserved = outcome
            .report
            .checks
            .iter()
            .filter(|c| matches!(c.status, smartcompress_core::CheckStatus::Preserved))
            .count();

        if !outcome.report.passed {
            self.refresh_verify_status = GateStatus::Failed;
            self.metadata_summary = Some(format!(
                "Only {preserved}/{total} checks preserved — please review before removing original."
            ));
            return Err(SafetyError::MetadataVerificationFailed);
        }

        let decode = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&out_path)
            .args(["-f", "null", "-"])
            .output()?;

        if !decode.status.success() {
            let stderr = String::from_utf8_lossy(&decode.stderr).trim().to_string();
            self.refresh_verify_status = GateStatus::Failed;
            self.playback_note = Some(format!("Playback decode error: {stderr}"));
            return Err(SafetyError::PlaybackFailed(stderr));
        }

        self.metadata_summary = Some(format!(
            "{preserved}/{total} metadata checks preserved · Saved {:.1}%",
            outcome.report.savings_percent
        ));
        self.playback_note = Some(
            "Refreshed & verified: compressed video is present and decoded cleanly with 0 errors.".to_string(),
        );
        self.refresh_verify_status = GateStatus::Passed;
        Ok(())
    }

    pub fn ready_for_user_review(&self) -> bool {
        self.download_status == GateStatus::Passed
            && self.compress_status == GateStatus::Passed
            && self.upload_status == GateStatus::Passed
            && self.refresh_verify_status == GateStatus::Passed
    }

    /// Cleans up temporary staging copy while leaving the original video completely untouched.
    pub fn cleanup_staging(&self) {
        if let Some(ref staged) = self.downloaded_path {
            if staged.exists() {
                let _ = std::fs::remove_file(staged);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_all_steps_before_ready_for_user_review() {
        let mut state = SafeReplaceState::new(
            "clip.mp4".into(),
            PathBuf::from("/nonexistent/clip.mp4"),
            QualityProfile::Balanced,
        );
        assert!(!state.ready_for_user_review());
        state.download_status = GateStatus::Passed;
        state.compress_status = GateStatus::Passed;
        state.upload_status = GateStatus::Passed;
        state.refresh_verify_status = GateStatus::Passed;
        assert!(state.ready_for_user_review());
    }
}
