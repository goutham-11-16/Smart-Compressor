pub use compression_engine::{
    CompressionEstimate, CompressionMode, CompressionStrategy, EncodingProgress, ManualOptions,
    QualityProfile,
};
pub use hardware_detection::{CodecFamily, EncoderInfo, HardwareBackend, SystemCapabilities};
pub use job_manager::{JobManager, JobRecord, JobStatus, JobWorkspace};
pub use media_analyzer::MediaAnalysis;
pub use metadata_engine::{MetadataManifest, PreservationLevel, RestoreResult};
pub use quality_engine::{QualityMetricKind, QualityReport};
pub use verification_engine::{CheckStatus, VerificationCheck, VerificationReport};

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Hardware detection error: {0}")]
    Hardware(#[from] hardware_detection::HardwareDetectionError),
    #[error("Media analysis error: {0}")]
    Analysis(#[from] media_analyzer::MediaAnalysisError),
    #[error("Metadata error: {0}")]
    Metadata(#[from] metadata_engine::MetadataError),
    #[error("Compression error: {0}")]
    Compression(#[from] compression_engine::CompressionError),
    #[error("Verification error: {0}")]
    Verification(#[from] verification_engine::VerificationError),
    #[error("Job error: {0}")]
    Job(#[from] job_manager::JobError),
    #[error("Refusing to overwrite original source file: {0}")]
    OverwriteRefused(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionRequest {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub work_dir: Option<PathBuf>,
    pub mode: CompressionMode,
    pub profile: QualityProfile,
    pub preservation_level: PreservationLevel,
    pub include_gps: bool,
    pub allow_hardware_acceleration: bool,
    pub evaluate_quality: bool,
    pub quality_sample_seconds: Option<f64>,
    pub manual: Option<ManualOptions>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionOutcome {
    pub job_id: String,
    pub output_video_path: String,
    pub metadata_manifest_path: String,
    pub verification_report_path: String,
    pub strategy: CompressionStrategy,
    pub restore_result: RestoreResult,
    pub report: VerificationReport,
}

// Stable core API operations specified in Smart Compress.md Section 7

pub fn detect_encoders() -> Result<SystemCapabilities, CoreError> {
    Ok(hardware_detection::detect_capabilities()?)
}

pub fn analyze_video(path: &Path) -> Result<MediaAnalysis, CoreError> {
    Ok(media_analyzer::analyze_file(path)?)
}

pub fn extract_metadata(
    path: &Path,
    preservation_level: PreservationLevel,
) -> Result<MetadataManifest, CoreError> {
    let analysis = analyze_video(path)?;
    Ok(metadata_engine::extract_manifest(path, &analysis, preservation_level)?)
}

pub fn create_manifest(
    path: &Path,
    manifest_output: &Path,
    preservation_level: PreservationLevel,
) -> Result<MetadataManifest, CoreError> {
    let manifest = extract_metadata(path, preservation_level)?;
    metadata_engine::save_manifest(&manifest, manifest_output)?;
    Ok(manifest)
}

pub fn estimate_compression(
    path: &Path,
    mode: CompressionMode,
    profile: QualityProfile,
    allow_hardware: bool,
    manual: Option<&ManualOptions>,
) -> Result<CompressionEstimate, CoreError> {
    let caps = detect_encoders()?;
    let analysis = analyze_video(path)?;
    Ok(compression_engine::estimate_compression(
        &analysis,
        &caps,
        mode,
        profile,
        allow_hardware,
        manual,
    )?)
}

pub fn restore_metadata(
    output_path: &Path,
    manifest: &MetadataManifest,
    include_gps: bool,
) -> Result<RestoreResult, CoreError> {
    Ok(metadata_engine::restore_metadata_with_exiftool(
        output_path,
        manifest,
        include_gps,
    )?)
}

pub fn verify_output(
    job_id: &str,
    source_path: &Path,
    output_path: &Path,
    source_manifest: &MetadataManifest,
    encoding_time_ms: u64,
    quality_metric: Option<QualityReport>,
) -> Result<VerificationReport, CoreError> {
    let source_analysis = analyze_video(source_path)?;
    let output_analysis = analyze_video(output_path)?;
    let output_manifest =
        metadata_engine::extract_manifest(output_path, &output_analysis, source_manifest.preservation_level)?;
    Ok(verification_engine::verify_output(
        job_id,
        &source_analysis,
        &output_analysis,
        source_manifest,
        &output_manifest,
        encoding_time_ms,
        quality_metric,
    ))
}

pub fn cancel_compression(manager: &JobManager, job_id: &str) -> Result<(), CoreError> {
    Ok(manager.cancel_job(job_id)?)
}

/// Runs the complete SmartCompress pipeline:
/// 1. Validate & analyze source video
/// 2. Extract metadata & save JSON manifest
/// 3. Detect available encoders & choose strategy
/// 4. Encode to isolated temporary file (source never overwritten)
/// 5. Restore supported metadata (FFmpeg + ExifTool)
/// 6. Evaluate quality (VMAF, or SSIM/PSNR fallback) if enabled
/// 7. Verify output integrity & metadata
/// 8. Finalize output file, manifest, and verification report
pub fn start_compression(
    request: &CompressionRequest,
    manager: &JobManager,
) -> Result<CompressionOutcome, CoreError> {
    start_compression_with_progress(request, manager, None)
}

pub fn start_compression_with_progress(
    request: &CompressionRequest,
    manager: &JobManager,
    on_progress: Option<&mut dyn FnMut(EncodingProgress)>,
) -> Result<CompressionOutcome, CoreError> {
    // Safety rule: never overwrite the original source file.
    if paths_match(&request.input_path, &request.output_path) {
        return Err(CoreError::OverwriteRefused(request.input_path.display().to_string()));
    }

    let ext = request
        .output_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4");

    let work_base = request
        .work_dir
        .clone()
        .or_else(|| request.output_path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));

    let job = manager.create_job(&request.input_path, &request.output_path, &work_base);
    let ws = JobWorkspace::create(&work_base, &job.id, ext)?;
    let cancel_token = manager.cancel_token(&job.id);

    // Stage A & B: Validate & analyze
    manager.update_status(&job.id, JobStatus::Analyzing, None);
    let source_analysis = match analyze_video(&request.input_path) {
        Ok(a) => a,
        Err(e) => {
            manager.update_status(&job.id, JobStatus::Failed, Some(e.to_string()));
            return Err(e);
        }
    };

    // Stage C: Extract metadata & save manifest
    manager.update_status(&job.id, JobStatus::ExtractingMetadata, None);
    let source_manifest =
        metadata_engine::extract_manifest(&request.input_path, &source_analysis, request.preservation_level)?;
    metadata_engine::save_manifest(&source_manifest, &ws.manifest_path)?;

    // Stage D: Detect encoders & select compression strategy
    let caps = detect_encoders()?;
    let strategy = compression_engine::select_strategy(
        &source_analysis,
        &caps,
        request.mode,
        request.profile,
        request.allow_hardware_acceleration,
        request.manual.as_ref(),
    )?;

    // Stage E: Encode to temporary file with real-time progress
    manager.update_status(&job.id, JobStatus::Encoding, None);
    let enc_result = match compression_engine::encode_video_with_progress(
        &request.input_path,
        &ws.temp_output,
        &source_analysis,
        &source_manifest,
        &strategy,
        request.include_gps,
        cancel_token.as_deref(),
        on_progress,
    ) {
        Ok(r) => r,
        Err(e) => {
            let _ = ws.cleanup();
            manager.update_status(&job.id, JobStatus::Failed, Some(e.to_string()));
            return Err(e.into());
        }
    };

    // Stage F: Restore metadata via ExifTool if available
    manager.update_status(&job.id, JobStatus::RestoringMetadata, None);
    let restore_result = restore_metadata(&ws.temp_output, &source_manifest, request.include_gps)?;

    // Stage G: Optional quality evaluation & verification
    manager.update_status(&job.id, JobStatus::Verifying, None);
    let quality_metric = if request.evaluate_quality {
        let target_vmaf = match request.profile {
            QualityProfile::MaxQuality => Some(97.0),
            QualityProfile::Balanced | QualityProfile::Custom => Some(95.0),
            QualityProfile::MaxSavings => None,
        };
        quality_engine::evaluate_quality(
            &request.input_path,
            &ws.temp_output,
            &caps,
            target_vmaf,
            request.quality_sample_seconds,
        )
        .ok()
    } else {
        None
    };

    let output_analysis = analyze_video(&ws.temp_output)?;
    let output_manifest = metadata_engine::extract_manifest(
        &ws.temp_output,
        &output_analysis,
        request.preservation_level,
    )?;

    let mut report = verification_engine::verify_output(
        &job.id,
        &source_analysis,
        &output_analysis,
        &source_manifest,
        &output_manifest,
        enc_result.encoding_time_ms,
        quality_metric,
    );
    report.output_file = request.output_path.display().to_string();

    // Stage H: Finalize outputs safely
    if let Some(parent) = request.output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    // Move temp file to final output (fallback to copy+remove across filesystems)
    if std::fs::rename(&ws.temp_output, &request.output_path).is_err() {
        std::fs::copy(&ws.temp_output, &request.output_path)?;
        let _ = std::fs::remove_file(&ws.temp_output);
    }

    let manifest_sidecar = sidecar_path(&request.output_path, "metadata.json");
    let report_sidecar = request
        .output_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("verification_report.json");

    metadata_engine::save_manifest(&source_manifest, &manifest_sidecar)?;
    verification_engine::save_report(&report, &report_sidecar)?;
    verification_engine::save_report(&report, &ws.verification_path)?;

    if report.passed {
        manager.update_status(&job.id, JobStatus::Completed, None);
    } else {
        manager.update_status(
            &job.id,
            JobStatus::Failed,
            Some("Verification reported one or more failed checks.".to_string()),
        );
    }

    Ok(CompressionOutcome {
        job_id: job.id,
        output_video_path: request.output_path.display().to_string(),
        metadata_manifest_path: manifest_sidecar.display().to_string(),
        verification_report_path: report_sidecar.display().to_string(),
        strategy,
        restore_result,
        report,
    })
}

fn paths_match(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

fn sidecar_path(output_path: &Path, suffix: &str) -> PathBuf {
    let stem = output_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let parent = output_path.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!("{}.{}", stem, suffix))
}
