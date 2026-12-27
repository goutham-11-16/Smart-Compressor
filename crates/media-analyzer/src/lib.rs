use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MediaAnalysisError {
    #[error("Input file does not exist: {0}")]
    FileNotFound(String),
    #[error("Input file is empty: {0}")]
    EmptyFile(String),
    #[error("No video stream found in file: {0}")]
    NoVideoStream(String),
    #[error("Failed to execute ffprobe: {0}")]
    FfprobeFailed(#[source] std::io::Error),
    #[error("ffprobe returned error: {0}")]
    FfprobeError(String),
    #[error("Failed to parse ffprobe JSON output: {0}")]
    ParseError(#[source] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoStreamInfo {
    pub index: u32,
    pub codec_name: String,
    pub profile: Option<String>,
    pub width: u32,
    pub height: u32,
    pub pix_fmt: Option<String>,
    pub bit_depth: u8,
    pub frame_rate: f64,
    pub avg_frame_rate: Option<String>,
    pub bitrate_bps: Option<u64>,
    pub duration_seconds: Option<f64>,
    pub color_primaries: Option<String>,
    pub color_transfer: Option<String>,
    pub color_space: Option<String>,
    pub color_range: Option<String>,
    pub is_hdr: bool,
    pub rotation: i32,
    pub tags: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioStreamInfo {
    pub index: u32,
    pub codec_name: String,
    pub channels: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bitrate_bps: Option<u64>,
    pub tags: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAnalysis {
    pub file_path: String,
    pub file_name: String,
    pub file_size_bytes: u64,
    pub format_name: String,
    pub duration_seconds: f64,
    pub overall_bitrate_bps: u64,
    pub video: VideoStreamInfo,
    pub audio_streams: Vec<AudioStreamInfo>,
    pub format_tags: HashMap<String, String>,
}

impl MediaAnalysis {
    pub fn is_4k(&self) -> bool {
        self.video.width >= 3840 || self.video.height >= 2160
    }

    pub fn is_1080p_or_above(&self) -> bool {
        self.video.width >= 1920 || self.video.height >= 1080
    }

    pub fn has_compatible_audio_for_mp4(&self) -> bool {
        self.audio_streams
            .iter()
            .all(|a| matches!(a.codec_name.as_str(), "aac" | "mp3" | "alac" | "ac3" | "eac3"))
    }
}

#[derive(Debug, Deserialize)]
struct FfprobeOutput {
    format: Option<FfprobeFormat>,
    streams: Option<Vec<FfprobeStream>>,
}

#[derive(Debug, Deserialize)]
struct FfprobeFormat {
    format_name: Option<String>,
    duration: Option<String>,
    size: Option<String>,
    bit_rate: Option<String>,
    tags: Option<HashMap<String, String>>,
}

#[derive(Debug, Deserialize)]
struct FfprobeStream {
    index: u32,
    codec_type: Option<String>,
    codec_name: Option<String>,
    profile: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    pix_fmt: Option<String>,
    bits_per_raw_sample: Option<String>,
    r_frame_rate: Option<String>,
    avg_frame_rate: Option<String>,
    bit_rate: Option<String>,
    duration: Option<String>,
    color_primaries: Option<String>,
    color_transfer: Option<String>,
    color_space: Option<String>,
    color_range: Option<String>,
    channels: Option<u32>,
    sample_rate: Option<String>,
    tags: Option<HashMap<String, String>>,
    side_data_list: Option<Vec<FfprobeSideData>>,
}

#[derive(Debug, Deserialize)]
struct FfprobeSideData {
    side_data_type: Option<String>,
    rotation: Option<i32>,
}

pub fn analyze_file(path: &Path) -> Result<MediaAnalysis, MediaAnalysisError> {
    if !path.exists() {
        return Err(MediaAnalysisError::FileNotFound(path.display().to_string()));
    }
    let meta = std::fs::metadata(path).map_err(|_| MediaAnalysisError::FileNotFound(path.display().to_string()))?;
    if meta.len() == 0 {
        return Err(MediaAnalysisError::EmptyFile(path.display().to_string()));
    }

    let output = Command::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .map_err(MediaAnalysisError::FfprobeFailed)?;

    if !output.status.success() {
        return Err(MediaAnalysisError::FfprobeError(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }

    let probe: FfprobeOutput = serde_json::from_slice(&output.stdout).map_err(MediaAnalysisError::ParseError)?;
    let format = probe.format.unwrap_or(FfprobeFormat {
        format_name: None,
        duration: None,
        size: None,
        bit_rate: None,
        tags: None,
    });
    let streams = probe.streams.unwrap_or_default();

    let video_raw = streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("video"))
        .ok_or_else(|| MediaAnalysisError::NoVideoStream(path.display().to_string()))?;

    let frame_rate = parse_fraction(video_raw.avg_frame_rate.as_deref().unwrap_or("0/1"))
        .filter(|fps| *fps > 0.0)
        .or_else(|| parse_fraction(video_raw.r_frame_rate.as_deref().unwrap_or("0/1")))
        .unwrap_or(0.0);

    let rotation = extract_rotation(video_raw);
    let bit_depth = infer_bit_depth(video_raw.bits_per_raw_sample.as_deref(), video_raw.pix_fmt.as_deref());
    let is_hdr = detect_hdr(
        video_raw.color_primaries.as_deref(),
        video_raw.color_transfer.as_deref(),
        bit_depth,
    );

    let video = VideoStreamInfo {
        index: video_raw.index,
        codec_name: video_raw.codec_name.clone().unwrap_or_else(|| "unknown".to_string()),
        profile: video_raw.profile.clone(),
        width: video_raw.width.unwrap_or(0),
        height: video_raw.height.unwrap_or(0),
        pix_fmt: video_raw.pix_fmt.clone(),
        bit_depth,
        frame_rate,
        avg_frame_rate: video_raw.avg_frame_rate.clone(),
        bitrate_bps: video_raw.bit_rate.as_deref().and_then(|s| s.parse().ok()),
        duration_seconds: video_raw.duration.as_deref().and_then(|s| s.parse().ok()),
        color_primaries: video_raw.color_primaries.clone(),
        color_transfer: video_raw.color_transfer.clone(),
        color_space: video_raw.color_space.clone(),
        color_range: video_raw.color_range.clone(),
        is_hdr,
        rotation,
        tags: video_raw.tags.clone().unwrap_or_default(),
    };

    let audio_streams = streams
        .iter()
        .filter(|s| s.codec_type.as_deref() == Some("audio"))
        .map(|s| AudioStreamInfo {
            index: s.index,
            codec_name: s.codec_name.clone().unwrap_or_else(|| "unknown".to_string()),
            channels: s.channels,
            sample_rate: s.sample_rate.as_deref().and_then(|r| r.parse().ok()),
            bitrate_bps: s.bit_rate.as_deref().and_then(|b| b.parse().ok()),
            tags: s.tags.clone().unwrap_or_default(),
        })
        .collect();

    let file_size_bytes = format
        .size
        .as_deref()
        .and_then(|s| s.parse().ok())
        .unwrap_or(meta.len());

    let duration_seconds = format
        .duration
        .as_deref()
        .and_then(|s| s.parse().ok())
        .or(video.duration_seconds)
        .unwrap_or(0.0);

    let overall_bitrate_bps = format
        .bit_rate
        .as_deref()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            if duration_seconds > 0.0 {
                ((file_size_bytes as f64 * 8.0) / duration_seconds) as u64
            } else {
                0
            }
        });

    Ok(MediaAnalysis {
        file_path: path.display().to_string(),
        file_name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        file_size_bytes,
        format_name: format.format_name.unwrap_or_else(|| "unknown".to_string()),
        duration_seconds,
        overall_bitrate_bps,
        video,
        audio_streams,
        format_tags: format.tags.unwrap_or_default(),
    })
}

fn parse_fraction(s: &str) -> Option<f64> {
    if let Some((num, den)) = s.split_once('/') {
        let n: f64 = num.trim().parse().ok()?;
        let d: f64 = den.trim().parse().ok()?;
        if d > 0.0 {
            Some(n / d)
        } else {
            None
        }
    } else {
        s.trim().parse().ok()
    }
}

fn extract_rotation(stream: &FfprobeStream) -> i32 {
    if let Some(side_data) = &stream.side_data_list {
        for sd in side_data {
            if let Some(rot) = sd.rotation {
                return rot;
            }
            if sd
                .side_data_type
                .as_deref()
                .map(|t| t.contains("Display Matrix"))
                .unwrap_or(false)
            {
                if let Some(rot) = sd.rotation {
                    return rot;
                }
            }
        }
    }
    if let Some(tags) = &stream.tags {
        if let Some(rot_str) = tags.get("rotate") {
            if let Ok(rot) = rot_str.parse::<i32>() {
                return rot;
            }
        }
    }
    0
}

fn infer_bit_depth(bits_per_raw: Option<&str>, pix_fmt: Option<&str>) -> u8 {
    if let Some(b) = bits_per_raw.and_then(|s| s.parse::<u8>().ok()) {
        if b > 0 {
            return b;
        }
    }
    if let Some(fmt) = pix_fmt {
        if fmt.contains("12") {
            return 12;
        }
        if fmt.contains("10") {
            return 10;
        }
    }
    8
}

fn detect_hdr(primaries: Option<&str>, transfer: Option<&str>, bit_depth: u8) -> bool {
    let hdr_transfer = matches!(
        transfer,
        Some("smpte2084") | Some("arib-std-b67") | Some("smpte2086")
    );
    let hdr_primaries = matches!(primaries, Some("bt2020"));
    hdr_transfer || (hdr_primaries && bit_depth >= 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frame_rate_fractions() {
        assert!((parse_fraction("30000/1001").unwrap() - 29.97002997).abs() < 0.001);
        assert_eq!(parse_fraction("60/1"), Some(60.0));
        assert_eq!(parse_fraction("0/0"), None);
    }

    #[test]
    fn detects_hdr_streams() {
        assert!(detect_hdr(Some("bt2020"), Some("smpte2084"), 10));
        assert!(detect_hdr(Some("bt2020"), Some("arib-std-b67"), 10));
        assert!(detect_hdr(Some("bt2020"), None, 10));
        assert!(!detect_hdr(Some("bt709"), Some("bt709"), 8));
    }
}
