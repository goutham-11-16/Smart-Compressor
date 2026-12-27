use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HardwareDetectionError {
    #[error("FFmpeg binary not found on PATH")]
    FfmpegNotFound,
    #[error("Failed to execute {tool}: {source}")]
    CommandFailed {
        tool: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{tool} exited with non-zero status: {stderr}")]
    NonZeroExit { tool: String, stderr: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodecFamily {
    H264,
    Hevc,
    Av1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HardwareBackend {
    Software,
    Nvenc,
    Vaapi,
    Qsv,
    Amf,
    VideoToolbox,
    MediaCodec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncoderInfo {
    pub name: String,
    pub codec: CodecFamily,
    pub backend: HardwareBackend,
    pub is_hardware: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolAvailability {
    pub ffmpeg: bool,
    pub ffprobe: bool,
    pub exiftool: bool,
    pub libvmaf: bool,
    pub ssim: bool,
    pub psnr: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemCapabilities {
    pub tools: ToolAvailability,
    pub encoders: Vec<EncoderInfo>,
    pub platform: String,
    pub arch: String,
}

impl SystemCapabilities {
    pub fn preferred_encoder(&self, codec: CodecFamily, allow_hardware: bool) -> Option<&EncoderInfo> {
        if allow_hardware {
            if let Some(hw) = self
                .encoders
                .iter()
                .find(|e| e.codec == codec && e.is_hardware)
            {
                return Some(hw);
            }
        }
        self.encoders
            .iter()
            .find(|e| e.codec == codec && !e.is_hardware)
    }

    pub fn supports_codec(&self, codec: CodecFamily) -> bool {
        self.encoders.iter().any(|e| e.codec == codec)
    }
}

const KNOWN_ENCODERS: &[(&str, CodecFamily, HardwareBackend, bool)] = &[
    // Hardware encoders (checked first for preference)
    ("h264_nvenc", CodecFamily::H264, HardwareBackend::Nvenc, true),
    ("hevc_nvenc", CodecFamily::Hevc, HardwareBackend::Nvenc, true),
    ("av1_nvenc", CodecFamily::Av1, HardwareBackend::Nvenc, true),
    ("h264_vaapi", CodecFamily::H264, HardwareBackend::Vaapi, true),
    ("hevc_vaapi", CodecFamily::Hevc, HardwareBackend::Vaapi, true),
    ("av1_vaapi", CodecFamily::Av1, HardwareBackend::Vaapi, true),
    ("h264_qsv", CodecFamily::H264, HardwareBackend::Qsv, true),
    ("hevc_qsv", CodecFamily::Hevc, HardwareBackend::Qsv, true),
    ("av1_qsv", CodecFamily::Av1, HardwareBackend::Qsv, true),
    ("h264_amf", CodecFamily::H264, HardwareBackend::Amf, true),
    ("hevc_amf", CodecFamily::Hevc, HardwareBackend::Amf, true),
    ("av1_amf", CodecFamily::Av1, HardwareBackend::Amf, true),
    ("h264_videotoolbox", CodecFamily::H264, HardwareBackend::VideoToolbox, true),
    ("hevc_videotoolbox", CodecFamily::Hevc, HardwareBackend::VideoToolbox, true),
    // Software encoders
    ("libx264", CodecFamily::H264, HardwareBackend::Software, false),
    ("libx265", CodecFamily::Hevc, HardwareBackend::Software, false),
    ("libsvtav1", CodecFamily::Av1, HardwareBackend::Software, false),
    ("libaom-av1", CodecFamily::Av1, HardwareBackend::Software, false),
];

pub fn detect_capabilities() -> Result<SystemCapabilities, HardwareDetectionError> {
    let has_ffmpeg = which::which("ffmpeg").is_ok();
    let has_ffprobe = which::which("ffprobe").is_ok();
    let has_exiftool = which::which("exiftool").is_ok();

    let (encoders, has_vmaf, has_ssim, has_psnr) = if has_ffmpeg {
        let enc_names = query_ffmpeg_list("-encoders")?;
        let filter_names = query_ffmpeg_list("-filters").unwrap_or_default();

        let detected = KNOWN_ENCODERS
            .iter()
            .filter(|(name, _, _, _)| enc_names.contains(*name))
            .filter(|(name, _, _, is_hw)| !*is_hw || probe_encoder_usable(name))
            .map(|(name, codec, backend, is_hw)| EncoderInfo {
                name: (*name).to_string(),
                codec: *codec,
                backend: *backend,
                is_hardware: *is_hw,
            })
            .collect();

        (
            detected,
            filter_names.contains("libvmaf"),
            filter_names.contains("ssim"),
            filter_names.contains("psnr"),
        )
    } else {
        (Vec::new(), false, false, false)
    };

    Ok(SystemCapabilities {
        tools: ToolAvailability {
            ffmpeg: has_ffmpeg,
            ffprobe: has_ffprobe,
            exiftool: has_exiftool,
            libvmaf: has_vmaf,
            ssim: has_ssim,
            psnr: has_psnr,
        },
        encoders,
        platform: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
    })
}

fn query_ffmpeg_list(flag: &str) -> Result<HashSet<String>, HardwareDetectionError> {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", flag])
        .output()
        .map_err(|source| HardwareDetectionError::CommandFailed {
            tool: "ffmpeg".to_string(),
            source,
        })?;

    if !output.status.success() {
        return Err(HardwareDetectionError::NonZeroExit {
            tool: "ffmpeg".to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut names = HashSet::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        // FFmpeg lines look like: " V..... libx264              libx264 H.264 / AVC"
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 2 && parts[0].len() >= 3 && !parts[0].starts_with('-') && parts[0] != "Encoders:" && parts[0] != "Filters:" {
            names.insert(parts[1].to_string());
        }
    }
    Ok(names)
}

fn probe_encoder_usable(encoder: &str) -> bool {
    Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=256x256:d=0.1",
            "-frames:v",
            "1",
            "-c:v",
            encoder,
            "-f",
            "null",
            "-",
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferred_encoder_respects_hardware_flag() {
        let caps = SystemCapabilities {
            tools: ToolAvailability {
                ffmpeg: true,
                ffprobe: true,
                exiftool: false,
                libvmaf: false,
                ssim: true,
                psnr: true,
            },
            encoders: vec![
                EncoderInfo {
                    name: "hevc_nvenc".to_string(),
                    codec: CodecFamily::Hevc,
                    backend: HardwareBackend::Nvenc,
                    is_hardware: true,
                },
                EncoderInfo {
                    name: "libx265".to_string(),
                    codec: CodecFamily::Hevc,
                    backend: HardwareBackend::Software,
                    is_hardware: false,
                },
            ],
            platform: "linux".to_string(),
            arch: "x86_64".to_string(),
        };

        assert_eq!(caps.preferred_encoder(CodecFamily::Hevc, true).unwrap().name, "hevc_nvenc");
        assert_eq!(caps.preferred_encoder(CodecFamily::Hevc, false).unwrap().name, "libx265");
        assert!(!caps.supports_codec(CodecFamily::Av1));
    }
}
