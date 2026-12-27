use smartcompress_core::{
    analyze_video, cancel_compression, detect_encoders, estimate_compression, extract_metadata,
    start_compression, CompressionMode, CompressionOutcome, CompressionRequest, JobManager,
    JobRecord, MediaAnalysis, MetadataManifest, PreservationLevel, QualityProfile,
    SystemCapabilities,
};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub fn detect_encoders_cmd() -> Result<SystemCapabilities, String> {
    detect_encoders().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn analyze_video_cmd(path: String) -> Result<MediaAnalysis, String> {
    analyze_video(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn extract_metadata_cmd(
    path: String,
    preservation_level: PreservationLevel,
) -> Result<MetadataManifest, String> {
    extract_metadata(&PathBuf::from(path), preservation_level).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn estimate_compression_cmd(
    path: String,
    profile: QualityProfile,
    allow_hardware: bool,
) -> Result<smartcompress_core::CompressionEstimate, String> {
    estimate_compression(
        &PathBuf::from(path),
        CompressionMode::Auto,
        profile,
        allow_hardware,
        None,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn start_compression_cmd(
    request: CompressionRequest,
    manager: State<'_, Arc<JobManager>>,
) -> Result<CompressionOutcome, String> {
    start_compression(&request, &manager).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_compression_cmd(
    job_id: String,
    manager: State<'_, Arc<JobManager>>,
) -> Result<(), String> {
    cancel_compression(&manager, &job_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_jobs_cmd(manager: State<'_, Arc<JobManager>>) -> Vec<JobRecord> {
    manager.list_jobs()
}
