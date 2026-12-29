use hardware_detection::{CodecFamily, SystemCapabilities};
use media_analyzer::MediaAnalysis;
use metadata_engine::{build_ffmpeg_metadata_args, MetadataManifest};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CompressionError {
    #[error("No suitable encoder found for codec {0:?}")]
    NoEncoderAvailable(CodecFamily),
    #[error("FFmpeg execution failed: {0}")]
    FfmpegFailed(#[source] std::io::Error),
    #[error("FFmpeg encoding error: {0}")]
    EncodingError(String),
    #[error("Compression job was cancelled")]
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityProfile {
    MaxQuality,
    Balanced,
    MaxSavings,
    Custom,
}

impl Default for QualityProfile {
    fn default() -> Self {
        Self::Balanced
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressionMode {
    Auto,
    Manual,
}

impl Default for CompressionMode {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualOptions {
    pub codec: CodecFamily,
    pub crf: Option<u8>,
    pub target_bitrate_kbps: Option<u32>,
    pub preset: Option<String>,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub max_fps: Option<f64>,
    pub audio_bitrate_kbps: Option<u32>,
    pub allow_hardware_acceleration: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionStrategy {
    pub codec: CodecFamily,
    pub encoder_name: String,
    pub is_hardware: bool,
    pub crf: Option<u8>,
    pub target_bitrate_kbps: Option<u32>,
    pub preset: String,
    pub preserve_hdr: bool,
    pub copy_audio: bool,
    pub audio_bitrate_kbps: u32,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub max_fps: Option<f64>,
    pub already_efficient_warning: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionEstimate {
    pub strategy: CompressionStrategy,
    pub estimated_size_bytes: u64,
    pub estimated_savings_percent: f64,
    pub target_vmaf: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncodingResult {
    pub strategy: CompressionStrategy,
    pub output_path: String,
    pub encoding_time_ms: u64,
}

pub fn select_strategy(
    analysis: &MediaAnalysis,
    caps: &SystemCapabilities,
    mode: CompressionMode,
    profile: QualityProfile,
    allow_hardware: bool,
    manual: Option<&ManualOptions>,
) -> Result<CompressionStrategy, CompressionError> {
    if mode == CompressionMode::Manual {
        if let Some(m) = manual {
            let enc = caps
                .preferred_encoder(m.codec, m.allow_hardware_acceleration)
                .ok_or(CompressionError::NoEncoderAvailable(m.codec))?;
            let preset = m.preset.clone().unwrap_or_else(|| default_preset_for_encoder(&enc.name));
            return Ok(CompressionStrategy {
                codec: m.codec,
                encoder_name: enc.name.clone(),
                is_hardware: enc.is_hardware,
                crf: if m.target_bitrate_kbps.is_some() { None } else { Some(m.crf.unwrap_or(24)) },
                target_bitrate_kbps: m.target_bitrate_kbps,
                preset,
                preserve_hdr: analysis.video.is_hdr,
                copy_audio: analysis.has_compatible_audio_for_mp4() && m.audio_bitrate_kbps.is_none(),
                audio_bitrate_kbps: m.audio_bitrate_kbps.unwrap_or(160),
                max_width: m.max_width,
                max_height: m.max_height,
                max_fps: m.max_fps,
                already_efficient_warning: None,
                reason: format!("Manual mode using {} ({})", enc.name, if enc.is_hardware { "hardware" } else { "software" }),
            });
        }
    }

    // Smart Auto decision logic
    let source_codec = analysis.video.codec_name.to_ascii_lowercase();
    let mbps = analysis.overall_bitrate_bps as f64 / 1_000_000.0;
    let is_hevc_or_av1 = source_codec == "hevc" || source_codec == "h265" || source_codec == "av1";

    let mut warning = None;
    if is_hevc_or_av1 && ((analysis.is_4k() && mbps < 12.0) || (!analysis.is_4k() && mbps < 4.0)) {
        warning = Some(format!(
            "Input is already efficiently encoded ({}, {:.1} Mbps). Further compression may yield limited savings or quality loss.",
            source_codec, mbps
        ));
    }

    let desired_codec = match profile {
        QualityProfile::MaxSavings => {
            if caps.supports_codec(CodecFamily::Av1) {
                CodecFamily::Av1
            } else if caps.supports_codec(CodecFamily::Hevc) {
                CodecFamily::Hevc
            } else {
                CodecFamily::H264
            }
        }
        QualityProfile::MaxQuality | QualityProfile::Balanced | QualityProfile::Custom => {
            if caps.supports_codec(CodecFamily::Hevc) {
                CodecFamily::Hevc
            } else {
                CodecFamily::H264
            }
        }
    };

    let enc = caps
        .preferred_encoder(desired_codec, allow_hardware)
        .or_else(|| caps.preferred_encoder(CodecFamily::H264, allow_hardware))
        .ok_or(CompressionError::NoEncoderAvailable(desired_codec))?;

    let (crf, preset) = match (profile, enc.codec) {
        (QualityProfile::MaxQuality, CodecFamily::H264) => (18, "medium"),
        (QualityProfile::MaxQuality, CodecFamily::Hevc) => (20, "medium"),
        (QualityProfile::MaxQuality, CodecFamily::Av1) => (24, "7"),
        (QualityProfile::Balanced, CodecFamily::H264) => (22, "fast"),
        (QualityProfile::Balanced, CodecFamily::Hevc) => (24, "fast"),
        (QualityProfile::Balanced, CodecFamily::Av1) => (29, "8"),
        (QualityProfile::MaxSavings, CodecFamily::H264) => (26, "faster"),
        (QualityProfile::MaxSavings, CodecFamily::Hevc) => (28, "faster"),
        (QualityProfile::MaxSavings, CodecFamily::Av1) => (34, "9"),
        (QualityProfile::Custom, CodecFamily::H264) => (22, "fast"),
        (QualityProfile::Custom, CodecFamily::Hevc) => (24, "fast"),
        (QualityProfile::Custom, CodecFamily::Av1) => (29, "8"),
    };

    let reason = if analysis.video.is_hdr {
        format!(
            "Smart Auto ({:?}) selected {} to preserve HDR/10-bit color metadata.",
            profile, enc.name
        )
    } else if analysis.is_4k() {
        format!(
            "Smart Auto ({:?}) selected {} for 4K {} source ({:.1} Mbps).",
            profile, enc.name, source_codec, mbps
        )
    } else {
        format!(
            "Smart Auto ({:?}) selected {} for {}x{} {} source ({:.1} Mbps).",
            profile, enc.name, analysis.video.width, analysis.video.height, source_codec, mbps
        )
    };

    Ok(CompressionStrategy {
        codec: enc.codec,
        encoder_name: enc.name.clone(),
        is_hardware: enc.is_hardware,
        crf: Some(crf),
        target_bitrate_kbps: None,
        preset: if enc.is_hardware {
            default_preset_for_encoder(&enc.name)
        } else {
            preset.to_string()
        },
        preserve_hdr: analysis.video.is_hdr,
        copy_audio: analysis.has_compatible_audio_for_mp4(),
        audio_bitrate_kbps: match profile {
            QualityProfile::MaxQuality => 192,
            QualityProfile::Balanced | QualityProfile::Custom => 160,
            QualityProfile::MaxSavings => 128,
        },
        max_width: None,
        max_height: None,
        max_fps: None,
        already_efficient_warning: warning,
        reason,
    })
}

pub fn estimate_compression(
    analysis: &MediaAnalysis,
    caps: &SystemCapabilities,
    mode: CompressionMode,
    profile: QualityProfile,
    allow_hardware: bool,
    manual: Option<&ManualOptions>,
) -> Result<CompressionEstimate, CompressionError> {
    let strategy = select_strategy(analysis, caps, mode, profile, allow_hardware, manual)?;

    let factor: f64 = match (strategy.codec, profile) {
        (CodecFamily::Av1, QualityProfile::MaxSavings) => 0.32,
        (CodecFamily::Av1, _) => 0.45,
        (CodecFamily::Hevc, QualityProfile::MaxQuality) => 0.68,
        (CodecFamily::Hevc, QualityProfile::Balanced) => 0.50,
        (CodecFamily::Hevc, QualityProfile::MaxSavings) => 0.36,
        (CodecFamily::H264, QualityProfile::MaxQuality) => 0.85,
        (CodecFamily::H264, QualityProfile::Balanced) => 0.65,
        _ => 0.55,
    };

    // If source is already HEVC/AV1, reduce expected savings proportionally
    let source_codec = analysis.video.codec_name.to_ascii_lowercase();
    let adjusted_factor = if (source_codec == "hevc" || source_codec == "av1") && strategy.codec != CodecFamily::Av1 {
        (factor + 0.25).min(0.95)
    } else {
        factor
    };

    let estimated_size_bytes = ((analysis.file_size_bytes as f64) * adjusted_factor).round() as u64;
    let estimated_savings_percent = (1.0 - adjusted_factor) * 100.0;
    let target_vmaf = match profile {
        QualityProfile::MaxQuality => 97.0,
        QualityProfile::Balanced | QualityProfile::Custom => 95.0,
        QualityProfile::MaxSavings => 90.0,
    };

    Ok(CompressionEstimate {
        strategy,
        estimated_size_bytes,
        estimated_savings_percent,
        target_vmaf,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncodingProgress {
    pub processed_seconds: f64,
    pub total_seconds: f64,
    pub percent: f64,
    pub eta_seconds: Option<f64>,
    pub speed_x: Option<f64>,
}

pub fn encode_video(
    input_path: &Path,
    output_path: &Path,
    analysis: &MediaAnalysis,
    manifest: &MetadataManifest,
    strategy: &CompressionStrategy,
    include_gps: bool,
    cancel_flag: Option<&AtomicBool>,
) -> Result<EncodingResult, CompressionError> {
    encode_video_with_progress(
        input_path,
        output_path,
        analysis,
        manifest,
        strategy,
        include_gps,
        cancel_flag,
        None,
    )
}

pub fn encode_video_with_progress(
    input_path: &Path,
    output_path: &Path,
    analysis: &MediaAnalysis,
    manifest: &MetadataManifest,
    strategy: &CompressionStrategy,
    include_gps: bool,
    cancel_flag: Option<&AtomicBool>,
    mut on_progress: Option<&mut dyn FnMut(EncodingProgress)>,
) -> Result<EncodingResult, CompressionError> {
    use std::io::{BufRead, BufReader, Read};
    use std::process::Stdio;

    if let Some(flag) = cancel_flag {
        if flag.load(Ordering::Relaxed) {
            return Err(CompressionError::Cancelled);
        }
    }

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-nostats", "-progress", "pipe:1"]);
    cmd.arg("-i").arg(input_path);

    // Map primary video and optional audio streams
    cmd.args(["-map", "0:v:0", "-map", "0:a?"]);

    // Video codec and encoder with full multi-core threading
    cmd.args(["-threads", "0", "-c:v", &strategy.encoder_name]);
    if strategy.encoder_name == "libx265" {
        cmd.args(["-x265-params", "pools=+"]);
    }

    if let Some(bitrate) = strategy.target_bitrate_kbps {
        cmd.args(["-b:v", &format!("{}k", bitrate)]);
    } else if let Some(crf) = strategy.crf {
        if strategy.encoder_name.contains("nvenc") {
            cmd.args(["-cq", &crf.to_string()]);
        } else if strategy.encoder_name.contains("vaapi") {
            cmd.args(["-qp", &crf.to_string()]);
        } else {
            cmd.args(["-crf", &crf.to_string()]);
        }
    }

    if strategy.encoder_name == "libx264"
        || strategy.encoder_name == "libx265"
        || strategy.encoder_name.contains("nvenc")
        || strategy.encoder_name == "libsvtav1"
    {
        cmd.args(["-preset", &strategy.preset]);
    }

    // Tag HEVC as hvc1 for maximum Apple/Android/Google Photos compatibility
    if strategy.codec == CodecFamily::Hevc {
        cmd.args(["-tag:v", "hvc1"]);
    }

    // Pixel format and HDR preservation
    if strategy.preserve_hdr && analysis.video.is_hdr {
        cmd.args(["-pix_fmt", "yuv420p10le"]);
        if let Some(p) = &analysis.video.color_primaries {
            cmd.args(["-color_primaries", p]);
        }
        if let Some(t) = &analysis.video.color_transfer {
            cmd.args(["-color_trc", t]);
        }
        if let Some(s) = &analysis.video.color_space {
            cmd.args(["-colorspace", s]);
        }
    } else {
        cmd.args(["-pix_fmt", "yuv420p"]);
    }

    // Optional scaling filter
    if let (Some(w), Some(h)) = (strategy.max_width, strategy.max_height) {
        cmd.args([
            "-vf",
            &format!("scale='min({},iw)':'min({},ih)':force_original_aspect_ratio=decrease", w, h),
        ]);
    }

    if let Some(fps) = strategy.max_fps {
        if analysis.video.frame_rate > fps {
            cmd.args(["-r", &format!("{:.2}", fps)]);
        }
    }

    // Audio handling: copy if compatible, otherwise encode AAC
    if strategy.copy_audio {
        cmd.args(["-c:a", "copy"]);
    } else {
        cmd.args(["-c:a", "aac", "-b:a", &format!("{}k", strategy.audio_bitrate_kbps)]);
    }

    // Container metadata preservation flags
    cmd.args(["-map_metadata", "0"]);
    cmd.args(["-movflags", "+faststart+use_metadata_tags"]);
    for arg in build_ffmpeg_metadata_args(manifest, include_gps) {
        cmd.arg(arg);
    }

    cmd.arg(output_path);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let start = Instant::now();
    let mut child = cmd.spawn().map_err(CompressionError::FfmpegFailed)?;
    let total_seconds = analysis.duration_seconds.max(0.0);

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        let mut processed_seconds = 0.0_f64;
        let mut speed_x: Option<f64> = None;

        for line in reader.lines().map_while(Result::ok) {
            if let Some(flag) = cancel_flag {
                if flag.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_file(output_path);
                    return Err(CompressionError::Cancelled);
                }
            }

            if let Some(val) = line.strip_prefix("out_time_us=") {
                if let Ok(us) = val.trim().parse::<f64>() {
                    if us >= 0.0 {
                        processed_seconds = us / 1_000_000.0;
                    }
                }
            } else if let Some(val) = line.strip_prefix("speed=") {
                let s = val.trim().trim_end_matches('x');
                if let Ok(sp) = s.parse::<f64>() {
                    if sp > 0.0 {
                        speed_x = Some(sp);
                    }
                }
            } else if line.starts_with("progress=") {
                let done = line.trim() == "progress=end";
                let clamped = if done && total_seconds > 0.0 {
                    total_seconds
                } else if total_seconds > 0.0 {
                    processed_seconds.min(total_seconds)
                } else {
                    processed_seconds
                };
                let percent = if done {
                    100.0
                } else if total_seconds > 0.0 {
                    ((clamped / total_seconds) * 100.0).clamp(0.0, 99.9)
                } else {
                    0.0
                };
                let eta_seconds = if done {
                    Some(0.0)
                } else if total_seconds > clamped {
                    let elapsed = start.elapsed().as_secs_f64();
                    if let Some(sp) = speed_x {
                        Some((total_seconds - clamped) / sp)
                    } else if clamped > 0.2 && elapsed > 0.2 {
                        let rate = clamped / elapsed;
                        Some((total_seconds - clamped) / rate)
                    } else {
                        None
                    }
                } else {
                    None
                };

                if let Some(ref mut cb) = on_progress {
                    cb(EncodingProgress {
                        processed_seconds: clamped,
                        total_seconds,
                        percent,
                        eta_seconds,
                        speed_x,
                    });
                }
            }
        }
    }

    let mut stderr_buf = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut stderr_buf);
    }

    let status = child.wait().map_err(CompressionError::FfmpegFailed)?;
    let elapsed_ms = start.elapsed().as_millis() as u64;

    if let Some(flag) = cancel_flag {
        if flag.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(output_path);
            return Err(CompressionError::Cancelled);
        }
    }

    if !status.success() {
        return Err(CompressionError::EncodingError(stderr_buf));
    }

    Ok(EncodingResult {
        strategy: strategy.clone(),
        output_path: output_path.display().to_string(),
        encoding_time_ms: elapsed_ms,
    })
}

fn default_preset_for_encoder(name: &str) -> String {
    if name.contains("svtav1") {
        "6".to_string()
    } else if name.contains("nvenc") {
        "p4".to_string()
    } else {
        "medium".to_string()
    }
}
