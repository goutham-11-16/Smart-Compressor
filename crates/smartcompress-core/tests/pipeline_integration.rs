use smartcompress_core::{
    start_compression, CheckStatus, CompressionMode, CompressionRequest, JobManager,
    PreservationLevel, QualityProfile,
};
use std::path::Path;
use std::process::Command;

fn generate_sample_mp4(path: &Path) {
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=2:size=640x360:rate=30",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-movflags",
            "+use_metadata_tags",
            "-metadata",
            "creation_time=2023-07-15T09:00:00Z",
            "-metadata",
            "com.apple.quicktime.creationdate=2023-07-15T14:30:00+05:30",
            "-metadata",
            "location=+12.9716+077.5946+920.0/",
            "-metadata",
            "com.apple.quicktime.location.iso6709=+12.9716+077.5946+920.0/",
            "-metadata",
            "com.apple.quicktime.make=OnePlus",
            "-metadata",
            "com.apple.quicktime.model=Nord CE 4",
        ])
        .arg(path)
        .status()
        .expect("ffmpeg must be installed to run integration tests");
    assert!(status.success(), "failed to generate sample mp4");
}

fn generate_hdr_sample_mp4(path: &Path) {
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=duration=2:size=640x360:rate=30",
            "-c:v",
            "libx265",
            "-preset",
            "ultrafast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p10le",
            "-color_primaries",
            "bt2020",
            "-color_trc",
            "smpte2084",
            "-colorspace",
            "bt2020nc",
            "-tag:v",
            "hvc1",
            "-metadata",
            "creation_time=2024-01-10T12:00:00Z",
        ])
        .arg(path)
        .status()
        .expect("ffmpeg must be installed to run integration tests");
    assert!(status.success(), "failed to generate HDR sample mp4");
}

#[test]
fn compresses_mp4_and_preserves_metadata() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("original.mp4");
    let output = tmp.path().join("optimized.mp4");
    generate_sample_mp4(&input);

    let original_bytes = std::fs::read(&input).unwrap();
    let req = CompressionRequest {
        input_path: input.clone(),
        output_path: output.clone(),
        work_dir: Some(tmp.path().to_path_buf()),
        mode: CompressionMode::Auto,
        profile: QualityProfile::Balanced,
        preservation_level: PreservationLevel::Full,
        include_gps: true,
        allow_hardware_acceleration: true,
        evaluate_quality: true,
        quality_sample_seconds: Some(2.0),
        manual: None,
    };

    let manager = JobManager::new();
    let outcome = start_compression(&req, &manager).expect("compression should succeed");

    assert!(outcome.report.passed);
    assert!(Path::new(&outcome.output_video_path).exists());
    assert!(Path::new(&outcome.metadata_manifest_path).exists());
    assert!(Path::new(&outcome.verification_report_path).exists());
    // Original source file must remain completely untouched
    assert_eq!(std::fs::read(&input).unwrap(), original_bytes);

    let ts_check = outcome
        .report
        .checks
        .iter()
        .find(|c| c.field == "recording_timestamp")
        .expect("recording_timestamp check must be present");
    assert_eq!(ts_check.status, CheckStatus::Preserved);

    let gps_check = outcome
        .report
        .checks
        .iter()
        .find(|c| c.field == "gps_coordinates")
        .expect("gps_coordinates check must be present");
    assert_eq!(gps_check.status, CheckStatus::Preserved);
}

#[test]
fn refuses_to_overwrite_source_file() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("same.mp4");
    std::fs::write(&input, b"dummy").unwrap();

    let req = CompressionRequest {
        input_path: input.clone(),
        output_path: input,
        work_dir: Some(tmp.path().to_path_buf()),
        mode: CompressionMode::Auto,
        profile: QualityProfile::Balanced,
        preservation_level: PreservationLevel::Full,
        include_gps: true,
        allow_hardware_acceleration: true,
        evaluate_quality: false,
        quality_sample_seconds: None,
        manual: None,
    };

    let manager = JobManager::new();
    let err = start_compression(&req, &manager).unwrap_err();
    assert!(err.to_string().contains("Refusing to overwrite"));
}

#[test]
fn preserves_hdr_color_profile() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("hdr_input.mp4");
    let output = tmp.path().join("hdr_output.mp4");
    generate_hdr_sample_mp4(&input);

    let req = CompressionRequest {
        input_path: input,
        output_path: output,
        work_dir: Some(tmp.path().to_path_buf()),
        mode: CompressionMode::Auto,
        profile: QualityProfile::MaxQuality,
        preservation_level: PreservationLevel::Full,
        include_gps: true,
        allow_hardware_acceleration: true,
        evaluate_quality: false,
        quality_sample_seconds: None,
        manual: None,
    };

    let manager = JobManager::new();
    let outcome = start_compression(&req, &manager).expect("HDR compression should succeed");

    let hdr_check = outcome
        .report
        .checks
        .iter()
        .find(|c| c.field == "hdr_color_profile")
        .expect("hdr_color_profile check must be present");
    assert_eq!(hdr_check.status, CheckStatus::Preserved);
    assert_eq!(hdr_check.actual.as_deref(), Some("HDR"));
}
