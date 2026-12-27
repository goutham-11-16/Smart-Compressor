use chrono::{DateTime, Utc};
use media_analyzer::MediaAnalysis;
use metadata_engine::MetadataManifest;
use quality_engine::QualityReport;
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VerificationError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Preserved,
    Modified,
    Missing,
    Warning,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationCheck {
    pub field: String,
    pub expected: Option<String>,
    pub actual: Option<String>,
    pub status: CheckStatus,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationReport {
    pub schema_version: String,
    pub job_id: String,
    pub verified_at: DateTime<Utc>,
    pub passed: bool,
    pub source_file: String,
    pub output_file: String,
    pub source_size_bytes: u64,
    pub output_size_bytes: u64,
    pub savings_percent: f64,
    pub encoding_time_ms: u64,
    pub quality_metric: Option<QualityReport>,
    pub checks: Vec<VerificationCheck>,
}

pub fn verify_output(
    job_id: &str,
    source_analysis: &MediaAnalysis,
    output_analysis: &MediaAnalysis,
    source_manifest: &MetadataManifest,
    output_manifest: &MetadataManifest,
    encoding_time_ms: u64,
    quality_metric: Option<QualityReport>,
) -> VerificationReport {
    let mut checks = Vec::new();
    let mut passed = true;

    // 1. Duration check (within 1.0s tolerance)
    let dur_diff = (source_analysis.duration_seconds - output_analysis.duration_seconds).abs();
    let dur_ok = dur_diff <= 1.0;
    if !dur_ok {
        passed = false;
    }
    checks.push(VerificationCheck {
        field: "duration".to_string(),
        expected: Some(format!("{:.2}s", source_analysis.duration_seconds)),
        actual: Some(format!("{:.2}s", output_analysis.duration_seconds)),
        status: if dur_ok { CheckStatus::Preserved } else { CheckStatus::Failed },
        message: if dur_ok { None } else { Some(format!("Duration drifted by {:.2}s", dur_diff)) },
    });

    // 2. Resolution check
    let res_same = source_analysis.video.width == output_analysis.video.width
        && source_analysis.video.height == output_analysis.video.height;
    checks.push(VerificationCheck {
        field: "resolution".to_string(),
        expected: Some(format!("{}x{}", source_analysis.video.width, source_analysis.video.height)),
        actual: Some(format!("{}x{}", output_analysis.video.width, output_analysis.video.height)),
        status: if res_same { CheckStatus::Preserved } else { CheckStatus::Modified },
        message: if res_same { None } else { Some("Resolution was scaled.".to_string()) },
    });

    // 3. Frame rate check (within 0.5 fps tolerance)
    let fps_diff = (source_analysis.video.frame_rate - output_analysis.video.frame_rate).abs();
    checks.push(VerificationCheck {
        field: "frame_rate".to_string(),
        expected: Some(format!("{:.2} fps", source_analysis.video.frame_rate)),
        actual: Some(format!("{:.2} fps", output_analysis.video.frame_rate)),
        status: if fps_diff <= 0.5 { CheckStatus::Preserved } else { CheckStatus::Modified },
        message: None,
    });

    // 4. Orientation check
    let rot_same = source_analysis.video.rotation == output_analysis.video.rotation;
    checks.push(VerificationCheck {
        field: "orientation".to_string(),
        expected: Some(format!("{}°", source_analysis.video.rotation)),
        actual: Some(format!("{}°", output_analysis.video.rotation)),
        status: if rot_same { CheckStatus::Preserved } else { CheckStatus::Warning },
        message: if rot_same { None } else { Some("Rotation metadata changed; verify playback orientation.".to_string()) },
    });

    // 5. HDR / Color profile check
    let hdr_ok = !source_analysis.video.is_hdr || output_analysis.video.is_hdr;
    if !hdr_ok {
        passed = false;
    }
    checks.push(VerificationCheck {
        field: "hdr_color_profile".to_string(),
        expected: Some(if source_analysis.video.is_hdr { "HDR".to_string() } else { "SDR".to_string() }),
        actual: Some(if output_analysis.video.is_hdr { "HDR".to_string() } else { "SDR".to_string() }),
        status: if hdr_ok { CheckStatus::Preserved } else { CheckStatus::Failed },
        message: if hdr_ok { None } else { Some("Source HDR video became SDR!".to_string()) },
    });

    // 6. Audio stream presence
    let audio_ok = source_analysis.audio_streams.is_empty() || !output_analysis.audio_streams.is_empty();
    if !audio_ok {
        passed = false;
    }
    checks.push(VerificationCheck {
        field: "audio".to_string(),
        expected: Some(format!("{} stream(s)", source_analysis.audio_streams.len())),
        actual: Some(format!("{} stream(s)", output_analysis.audio_streams.len())),
        status: if audio_ok { CheckStatus::Preserved } else { CheckStatus::Failed },
        message: if audio_ok { None } else { Some("Audio stream missing in output.".to_string()) },
    });

    // 7. Original recording timestamp check (never silently claim preserved if missing!)
    match source_manifest.timestamps.best_recording_timestamp() {
        Some(expected_ts) => match output_manifest.timestamps.best_recording_timestamp() {
            Some(actual_ts) => {
                let norm = |s: &str| s.chars().take(10).collect::<String>().replace(':', "-");
                let date_match = norm(expected_ts) == norm(actual_ts);
                checks.push(VerificationCheck {
                    field: "recording_timestamp".to_string(),
                    expected: Some(expected_ts.to_string()),
                    actual: Some(actual_ts.to_string()),
                    status: if date_match { CheckStatus::Preserved } else { CheckStatus::Warning },
                    message: if date_match {
                        None
                    } else {
                        Some("Recording date differs between source and output.".to_string())
                    },
                });
            }
            None => {
                passed = false;
                checks.push(VerificationCheck {
                    field: "recording_timestamp".to_string(),
                    expected: Some(expected_ts.to_string()),
                    actual: None,
                    status: CheckStatus::Missing,
                    message: Some("Original recording timestamp was NOT preserved in output.".to_string()),
                });
            }
        },
        None => {
            checks.push(VerificationCheck {
                field: "recording_timestamp".to_string(),
                expected: None,
                actual: output_manifest.timestamps.best_recording_timestamp().map(str::to_string),
                status: CheckStatus::Warning,
                message: Some("No original recording timestamp found in source.".to_string()),
            });
        }
    }

    // 8. GPS coordinates check
    match &source_manifest.gps {
        Some(src_gps) => match &output_manifest.gps {
            Some(out_gps) => {
                let close = (src_gps.latitude - out_gps.latitude).abs() < 0.01
                    && (src_gps.longitude - out_gps.longitude).abs() < 0.01;
                checks.push(VerificationCheck {
                    field: "gps_coordinates".to_string(),
                    expected: Some(format!("{:.4}, {:.4}", src_gps.latitude, src_gps.longitude)),
                    actual: Some(format!("{:.4}, {:.4}", out_gps.latitude, out_gps.longitude)),
                    status: if close { CheckStatus::Preserved } else { CheckStatus::Warning },
                    message: if close { None } else { Some("GPS coordinates differ slightly.".to_string()) },
                });
            }
            None => {
                checks.push(VerificationCheck {
                    field: "gps_coordinates".to_string(),
                    expected: Some(format!("{:.4}, {:.4}", src_gps.latitude, src_gps.longitude)),
                    actual: None,
                    status: CheckStatus::Missing,
                    message: Some("GPS coordinates were not present in output container.".to_string()),
                });
            }
        },
        None => {}
    }

    // 9. Quality check (if computed)
    if let Some(ref q) = quality_metric {
        checks.push(VerificationCheck {
            field: "visual_quality".to_string(),
            expected: q.target_score.map(|t| format!("{:.2}", t)),
            actual: Some(format!("{:.2}", q.score)),
            status: if q.meets_target { CheckStatus::Preserved } else { CheckStatus::Warning },
            message: Some(q.summary.clone()),
        });
    }

    let source_size = source_analysis.file_size_bytes;
    let output_size = output_analysis.file_size_bytes;
    let savings_percent = if source_size > 0 {
        (1.0 - (output_size as f64 / source_size as f64)) * 100.0
    } else {
        0.0
    };

    VerificationReport {
        schema_version: "1.0".to_string(),
        job_id: job_id.to_string(),
        verified_at: Utc::now(),
        passed,
        source_file: source_analysis.file_path.clone(),
        output_file: output_analysis.file_path.clone(),
        source_size_bytes: source_size,
        output_size_bytes: output_size,
        savings_percent,
        encoding_time_ms,
        quality_metric,
        checks,
    }
}

pub fn save_report(report: &VerificationReport, path: &Path) -> Result<(), VerificationError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let json = serde_json::to_string_pretty(report)?;
    std::fs::write(path, json)?;
    Ok(())
}
