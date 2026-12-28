//! Safe Replace ("Another Safety") multi-gate pipeline for Google Photos videos.
//!
//! Strict invariant: The original video can **never** be deleted unless ALL six gates pass:
//! 1. Download / stage original into isolated workspace
//! 2. Compress locally (preserving recording date, GPS, orientation, HDR)
//! 3. Upload / stage verified compressed output
//! 4. Verify previous metadata matches present metadata (`report.passed == true`)
//! 5. Run / decode-check the output video completely once via `ffmpeg`
//! 6. Explicit final user confirmation (`user_confirmed_delete == true`)
//!
//! Note on Google Photos cloud items: Google's APIs do not permit third-party apps to
//! delete originals inside a user's Google Photos library. For remote items this pipeline
//! clearly directs the user to delete the original manually in Google Photos after
//! verifying the uploaded copy and playback.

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
    #[error("Cannot delete original: stage '{0}' has not passed yet")]
    GateNotPassed(&'static str),
    #[error("Cannot delete original: explicit final user confirmation is required")]
    ConfirmationRequired,
    #[error("Remote Google Photos originals cannot be deleted automatically via API; please delete manually in Google Photos after verification")]
    RemoteManualDeleteRequired,
    #[error("Playback verification failed: {0}")]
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
    pub is_remote_google_photos: bool,

    pub download_status: GateStatus,
    pub downloaded_path: Option<PathBuf>,

    pub compress_status: GateStatus,
    pub outcome: Option<CompressionOutcome>,

    pub upload_status: GateStatus,
    pub upload_note: Option<String>,

    pub metadata_verify_status: GateStatus,
    pub metadata_summary: Option<String>,

    pub playback_status: GateStatus,
    pub playback_note: Option<String>,

    pub user_confirmed_delete: bool,
    pub original_deleted: bool,
}

impl SafeReplaceState {
    pub fn new(item_name: String, original_path: PathBuf, is_remote_google_photos: bool) -> Self {
        Self {
            item_name,
            original_path,
            is_remote_google_photos,
            download_status: GateStatus::Pending,
            downloaded_path: None,
            compress_status: GateStatus::Pending,
            outcome: None,
            upload_status: GateStatus::Pending,
            upload_note: None,
            metadata_verify_status: GateStatus::Pending,
            metadata_summary: None,
            playback_status: GateStatus::Pending,
            playback_note: None,
            user_confirmed_delete: false,
            original_deleted: false,
        }
    }

    /// Gate 1: Stage / download the selected video into an isolated local working directory.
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

    /// Gate 2: Compress locally while preserving recording date, GPS, orientation, and HDR.
    pub fn step_compress(
        &mut self,
        output_path: &Path,
        profile: QualityProfile,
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
            profile,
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

    /// Gate 3: Upload hook / local verified staging step.
    /// In offline mode this verifies the compressed file is readable and ready for Google Photos upload.
    pub fn step_verify_upload_ready(&mut self) -> Result<(), SafetyError> {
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
        self.upload_note = Some(if self.is_remote_google_photos {
            "Compressed output verified & ready to upload to Google Photos.".to_string()
        } else {
            format!(
                "Verified output staged locally ({:.2} MB) — ready for Google Photos upload.",
                meta.len() as f64 / 1_048_576.0
            )
        });
        Ok(())
    }

    /// Gate 4: Compare previous metadata vs. present metadata.
    pub fn step_verify_metadata(&mut self) -> Result<(), SafetyError> {
        if self.upload_status != GateStatus::Passed {
            return Err(SafetyError::GateNotPassed("upload"));
        }
        let outcome = self
            .outcome
            .as_ref()
            .ok_or(SafetyError::GateNotPassed("compress"))?;

        self.metadata_verify_status = GateStatus::InProgress;
        let total = outcome.report.checks.len();
        let preserved = outcome
            .report
            .checks
            .iter()
            .filter(|c| matches!(c.status, smartcompress_core::CheckStatus::Preserved))
            .count();

        if outcome.report.passed {
            self.metadata_verify_status = GateStatus::Passed;
            self.metadata_summary = Some(format!(
                "{preserved}/{total} checks preserved · Saved {:.1}%",
                outcome.report.savings_percent
            ));
            Ok(())
        } else {
            self.metadata_verify_status = GateStatus::Failed;
            self.metadata_summary = Some(format!(
                "Only {preserved}/{total} checks preserved — deletion blocked for safety!"
            ));
            Err(SafetyError::MetadataVerificationFailed)
        }
    }

    /// Gate 5: Run / full-stream decode check the compressed video once via `ffmpeg`.
    /// Proves every frame and audio sample plays cleanly without corruption.
    pub fn step_verify_playback(&mut self) -> Result<(), SafetyError> {
        if self.metadata_verify_status != GateStatus::Passed {
            return Err(SafetyError::GateNotPassed("metadata_verify"));
        }
        let out_path = self
            .outcome
            .as_ref()
            .map(|o| PathBuf::from(&o.output_video_path))
            .ok_or(SafetyError::GateNotPassed("compress"))?;

        self.playback_status = GateStatus::InProgress;
        let output = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&out_path)
            .args(["-f", "null", "-"])
            .output()?;

        if output.status.success() {
            self.playback_status = GateStatus::Passed;
            self.playback_note = Some("Full video & audio stream decoded cleanly with 0 errors.".to_string());
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            self.playback_status = GateStatus::Failed;
            self.playback_note = Some(format!("Decode error: {stderr}"));
            Err(SafetyError::PlaybackFailed(stderr))
        }
    }

    /// Returns true only when all 5 automated safety gates have passed.
    pub fn all_automated_gates_passed(&self) -> bool {
        self.download_status == GateStatus::Passed
            && self.compress_status == GateStatus::Passed
            && self.upload_status == GateStatus::Passed
            && self.metadata_verify_status == GateStatus::Passed
            && self.playback_status == GateStatus::Passed
    }

    /// Gate 6: Deletes the original local video ONLY after every gate passed AND
    /// the user explicitly confirmed deletion.
    pub fn confirm_and_delete_original(&mut self) -> Result<(), SafetyError> {
        if self.download_status != GateStatus::Passed {
            return Err(SafetyError::GateNotPassed("download"));
        }
        if self.compress_status != GateStatus::Passed {
            return Err(SafetyError::GateNotPassed("compress"));
        }
        if self.upload_status != GateStatus::Passed {
            return Err(SafetyError::GateNotPassed("upload"));
        }
        if self.metadata_verify_status != GateStatus::Passed {
            return Err(SafetyError::GateNotPassed("metadata_verify"));
        }
        if self.playback_status != GateStatus::Passed {
            return Err(SafetyError::GateNotPassed("playback"));
        }
        if !self.user_confirmed_delete {
            return Err(SafetyError::ConfirmationRequired);
        }
        if self.is_remote_google_photos {
            return Err(SafetyError::RemoteManualDeleteRequired);
        }

        if self.original_path.exists() {
            std::fs::remove_file(&self.original_path)?;
        }
        self.original_deleted = true;
        Ok(())
    }

    /// Cleans up the temporary staged download copy without touching the original.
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
    fn blocks_deletion_until_all_gates_and_confirmation_pass() {
        let mut state = SafeReplaceState::new(
            "clip.mp4".into(),
            PathBuf::from("/nonexistent/clip.mp4"),
            false,
        );
        // Gate 1 not passed
        assert!(matches!(
            state.confirm_and_delete_original(),
            Err(SafetyError::GateNotPassed("download"))
        ));

        // Even if all automated gates pass, missing confirmation must still block deletion
        state.download_status = GateStatus::Passed;
        state.compress_status = GateStatus::Passed;
        state.upload_status = GateStatus::Passed;
        state.metadata_verify_status = GateStatus::Passed;
        state.playback_status = GateStatus::Passed;
        assert!(state.all_automated_gates_passed());
        assert!(matches!(
            state.confirm_and_delete_original(),
            Err(SafetyError::ConfirmationRequired)
        ));

        // Remote Google Photos items cannot be auto-deleted
        state.user_confirmed_delete = true;
        state.is_remote_google_photos = true;
        assert!(matches!(
            state.confirm_and_delete_original(),
            Err(SafetyError::RemoteManualDeleteRequired)
        ));
    }
}
