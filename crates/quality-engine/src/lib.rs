use hardware_detection::SystemCapabilities;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum QualityError {
    #[error("FFmpeg execution failed: {0}")]
    FfmpegFailed(#[source] std::io::Error),
    #[error("No supported quality metric filter (libvmaf, ssim, psnr) available in FFmpeg")]
    NoMetricAvailable,
    #[error("Failed to parse quality metric output: {0}")]
    ParseError(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityMetricKind {
    Vmaf,
    Ssim,
    Psnr,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityReport {
    pub metric: QualityMetricKind,
    pub score: f64,
    pub target_score: Option<f64>,
    pub sample_seconds: Option<f64>,
    pub meets_target: bool,
    pub summary: String,
}

/// Evaluates visual quality between `reference` (original) and `distorted` (compressed).
/// Prefers VMAF when `libvmaf` is available in FFmpeg, otherwise falls back to SSIM or PSNR.
/// Set `sample_seconds` to evaluate only the first N seconds for fast representative checks.
pub fn evaluate_quality(
    reference: &Path,
    distorted: &Path,
    caps: &SystemCapabilities,
    target_vmaf: Option<f64>,
    sample_seconds: Option<f64>,
) -> Result<QualityReport, QualityError> {
    if caps.tools.libvmaf {
        if let Ok(score) = run_vmaf(reference, distorted, sample_seconds) {
            let meets = target_vmaf.map(|t| score >= t).unwrap_or(true);
            return Ok(QualityReport {
                metric: QualityMetricKind::Vmaf,
                score,
                target_score: target_vmaf,
                sample_seconds,
                meets_target: meets,
                summary: format!("VMAF {:.2}{}", score, target_vmaf.map(|t| format!(" (target {:.1}+)", t)).unwrap_or_default()),
            });
        }
    }

    if caps.tools.ssim {
        let score = run_ssim(reference, distorted, sample_seconds)?;
        let target_ssim = Some(0.95);
        let meets = score >= 0.95;
        return Ok(QualityReport {
            metric: QualityMetricKind::Ssim,
            score,
            target_score: target_ssim,
            sample_seconds,
            meets_target: meets,
            summary: format!("SSIM {:.4} (libvmaf unavailable; fallback metric)", score),
        });
    }

    if caps.tools.psnr {
        let score = run_psnr(reference, distorted, sample_seconds)?;
        let target_psnr = Some(35.0);
        let meets = score >= 35.0;
        return Ok(QualityReport {
            metric: QualityMetricKind::Psnr,
            score,
            target_score: target_psnr,
            sample_seconds,
            meets_target: meets,
            summary: format!("PSNR {:.2} dB (fallback metric)", score),
        });
    }

    Err(QualityError::NoMetricAvailable)
}

fn run_vmaf(reference: &Path, distorted: &Path, sample_seconds: Option<f64>) -> Result<f64, QualityError> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-nostats"]);
    if let Some(secs) = sample_seconds {
        cmd.args(["-t", &format!("{:.2}", secs)]);
    }
    cmd.arg("-i").arg(distorted);
    if let Some(secs) = sample_seconds {
        cmd.args(["-t", &format!("{:.2}", secs)]);
    }
    cmd.arg("-i").arg(reference);
    cmd.args(["-lavfi", "libvmaf", "-f", "null", "-"]);

    let output = cmd.output().map_err(QualityError::FfmpegFailed)?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    parse_vmaf_score(&stderr).ok_or_else(|| QualityError::ParseError(stderr.chars().take(300).collect()))
}

fn run_ssim(reference: &Path, distorted: &Path, sample_seconds: Option<f64>) -> Result<f64, QualityError> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-nostats"]);
    if let Some(secs) = sample_seconds {
        cmd.args(["-t", &format!("{:.2}", secs)]);
    }
    cmd.arg("-i").arg(distorted);
    if let Some(secs) = sample_seconds {
        cmd.args(["-t", &format!("{:.2}", secs)]);
    }
    cmd.arg("-i").arg(reference);
    cmd.args(["-lavfi", "ssim", "-f", "null", "-"]);

    let output = cmd.output().map_err(QualityError::FfmpegFailed)?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    parse_ssim_score(&stderr).ok_or_else(|| QualityError::ParseError(stderr.chars().take(300).collect()))
}

fn run_psnr(reference: &Path, distorted: &Path, sample_seconds: Option<f64>) -> Result<f64, QualityError> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-nostats"]);
    if let Some(secs) = sample_seconds {
        cmd.args(["-t", &format!("{:.2}", secs)]);
    }
    cmd.arg("-i").arg(distorted);
    if let Some(secs) = sample_seconds {
        cmd.args(["-t", &format!("{:.2}", secs)]);
    }
    cmd.arg("-i").arg(reference);
    cmd.args(["-lavfi", "psnr", "-f", "null", "-"]);

    let output = cmd.output().map_err(QualityError::FfmpegFailed)?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    parse_psnr_score(&stderr).ok_or_else(|| QualityError::ParseError(stderr.chars().take(300).collect()))
}

fn parse_vmaf_score(stderr: &str) -> Option<f64> {
    for line in stderr.lines().rev() {
        if let Some(idx) = line.find("VMAF score:") {
            let val = line[idx + "VMAF score:".len()..].trim();
            if let Ok(score) = val.split_whitespace().next()?.parse::<f64>() {
                return Some(score);
            }
        }
    }
    None
}

fn parse_ssim_score(stderr: &str) -> Option<f64> {
    for line in stderr.lines().rev() {
        if let Some(idx) = line.find("All:") {
            let val = line[idx + "All:".len()..].trim();
            if let Ok(score) = val.split_whitespace().next()?.parse::<f64>() {
                return Some(score);
            }
        }
    }
    None
}

fn parse_psnr_score(stderr: &str) -> Option<f64> {
    for line in stderr.lines().rev() {
        if let Some(idx) = line.find("average:") {
            let val = line[idx + "average:".len()..].trim();
            if let Ok(score) = val.split_whitespace().next()?.parse::<f64>() {
                return Some(score);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffmpeg_quality_outputs() {
        assert_eq!(parse_vmaf_score("[Parsed_libvmaf_0] VMAF score: 96.4215"), Some(96.4215));
        assert_eq!(parse_ssim_score("[Parsed_ssim_0] SSIM Y:0.99 All:0.985421 (18.36)"), Some(0.985421));
        assert_eq!(parse_psnr_score("[Parsed_psnr_0] PSNR y:42.1 u:45.0 v:45.2 average:43.10 min:40.0"), Some(43.10));
    }
}
