use chrono::{DateTime, Utc};
use media_analyzer::MediaAnalysis;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MetadataError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("ExifTool failed: {0}")]
    ExifToolFailed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreservationLevel {
    Full,
    Compatible,
    BestEffort,
}

impl Default for PreservationLevel {
    fn default() -> Self {
        Self::Full
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimestampMetadata {
    pub creation_time: Option<String>,
    pub quicktime_creation_date: Option<String>,
    pub media_create_date: Option<String>,
    pub track_create_date: Option<String>,
    pub timezone_offset: Option<String>,
    pub filesystem_modified: Option<String>,
}

impl TimestampMetadata {
    /// Returns the highest-confidence original recording timestamp string.
    pub fn best_recording_timestamp(&self) -> Option<&str> {
        self.quicktime_creation_date
            .as_deref()
            .or(self.creation_time.as_deref())
            .or(self.media_create_date.as_deref())
            .or(self.track_create_date.as_deref())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpsMetadata {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude: Option<f64>,
    pub raw_iso6709: Option<String>,
}

impl GpsMetadata {
    pub fn to_iso6709(&self) -> String {
        let lat_sign = if self.latitude >= 0.0 { "+" } else { "-" };
        let lon_sign = if self.longitude >= 0.0 { "+" } else { "-" };
        match self.altitude {
            Some(alt) => {
                let alt_sign = if alt >= 0.0 { "+" } else { "-" };
                format!(
                    "{}{:07.4}{}{:08.4}{}{:.1}/",
                    lat_sign,
                    self.latitude.abs(),
                    lon_sign,
                    self.longitude.abs(),
                    alt_sign,
                    alt.abs()
                )
            }
            None => format!(
                "{}{:07.4}{}{:08.4}/",
                lat_sign,
                self.latitude.abs(),
                lon_sign,
                self.longitude.abs()
            ),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CameraMetadata {
    pub make: Option<String>,
    pub model: Option<String>,
    pub software: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestMediaProperties {
    pub width: u32,
    pub height: u32,
    pub frame_rate: f64,
    pub duration_seconds: f64,
    pub rotation: i32,
    pub is_hdr: bool,
    pub color_primaries: Option<String>,
    pub color_transfer: Option<String>,
    pub color_space: Option<String>,
    pub pix_fmt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataManifest {
    pub schema_version: String,
    pub source_file: String,
    pub original_filename: String,
    pub extracted_at: DateTime<Utc>,
    pub preservation_level: PreservationLevel,
    pub timestamps: TimestampMetadata,
    pub gps: Option<GpsMetadata>,
    pub camera: CameraMetadata,
    pub media_properties: ManifestMediaProperties,
    pub raw_tags: HashMap<String, String>,
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreResult {
    pub method: String,
    pub applied_fields: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn extract_manifest(
    source_path: &Path,
    analysis: &MediaAnalysis,
    preservation_level: PreservationLevel,
) -> Result<MetadataManifest, MetadataError> {
    let mut sources = vec!["ffprobe".to_string()];
    let mut raw_tags = analysis.format_tags.clone();

    let mut timestamps = TimestampMetadata::default();
    let mut camera = CameraMetadata::default();
    let mut gps: Option<GpsMetadata> = None;

    // Extract from FFprobe format tags (case-insensitive lookup)
    timestamps.creation_time = find_tag(&raw_tags, &["creation_time"]);
    timestamps.quicktime_creation_date =
        find_tag(&raw_tags, &["com.apple.quicktime.creationdate"]);

    if let Some(ts) = timestamps.best_recording_timestamp() {
        timestamps.timezone_offset = extract_timezone_offset(ts);
    }

    if let Some(loc) = find_tag(
        &raw_tags,
        &[
            "com.apple.quicktime.location.iso6709",
            "location",
            "location-eng",
        ],
    ) {
        gps = parse_iso6709(&loc);
    }

    camera.make = find_tag(&raw_tags, &["com.apple.quicktime.make", "make"]);
    camera.model = find_tag(&raw_tags, &["com.apple.quicktime.model", "model"]);
    camera.software = find_tag(
        &raw_tags,
        &["com.apple.quicktime.software", "encoder", "software"],
    );

    if let Ok(meta) = std::fs::metadata(source_path) {
        if let Ok(modified) = meta.modified() {
            let dt: DateTime<Utc> = modified.into();
            timestamps.filesystem_modified = Some(dt.to_rfc3339());
        }
    }

    // Optionally enrich with ExifTool if installed on system
    if which::which("exiftool").is_ok() {
        if let Ok(exif_map) = run_exiftool_json(source_path) {
            sources.push("exiftool".to_string());
            for (k, v) in &exif_map {
                raw_tags.entry(format!("exiftool:{}", k)).or_insert_with(|| v.clone());
            }

            if timestamps.quicktime_creation_date.is_none() {
                timestamps.quicktime_creation_date = find_tag(
                    &exif_map,
                    &["Keys:CreationDate", "UserData:DateTimeOriginal", "QuickTime:CreationDate"],
                );
            }
            if timestamps.media_create_date.is_none() {
                timestamps.media_create_date =
                    find_tag(&exif_map, &["Track1:MediaCreateDate", "QuickTime:MediaCreateDate"]);
            }
            if timestamps.track_create_date.is_none() {
                timestamps.track_create_date =
                    find_tag(&exif_map, &["Track1:TrackCreateDate", "QuickTime:TrackCreateDate"]);
            }
            if timestamps.creation_time.is_none() {
                timestamps.creation_time =
                    find_tag(&exif_map, &["QuickTime:CreateDate", "Keys:CreationDate"]);
            }
            if timestamps.timezone_offset.is_none() {
                if let Some(ts) = timestamps.best_recording_timestamp() {
                    timestamps.timezone_offset = extract_timezone_offset(ts);
                }
            }

            if gps.is_none() {
                if let Some(lat_s) = find_tag(&exif_map, &["Composite:GPSLatitude", "Keys:GPSCoordinates", "QuickTime:GPSCoordinates"]) {
                    if let Some(parsed) = parse_iso6709(&lat_s) {
                        gps = Some(parsed);
                    } else if let (Ok(lat), Some(lon_s)) = (
                        lat_s.parse::<f64>(),
                        find_tag(&exif_map, &["Composite:GPSLongitude"]),
                    ) {
                        if let Ok(lon) = lon_s.parse::<f64>() {
                            let alt = find_tag(&exif_map, &["Composite:GPSAltitude"])
                                .and_then(|a| a.parse::<f64>().ok());
                            gps = Some(GpsMetadata {
                                latitude: lat,
                                longitude: lon,
                                altitude: alt,
                                raw_iso6709: None,
                            });
                        }
                    }
                }
            }

            if camera.make.is_none() {
                camera.make = find_tag(&exif_map, &["Keys:Make", "QuickTime:Make"]);
            }
            if camera.model.is_none() {
                camera.model = find_tag(&exif_map, &["Keys:Model", "QuickTime:Model"]);
            }
            if camera.software.is_none() {
                camera.software = find_tag(&exif_map, &["Keys:Software", "QuickTime:Software"]);
            }
        }
    }

    Ok(MetadataManifest {
        schema_version: "1.0".to_string(),
        source_file: source_path.display().to_string(),
        original_filename: analysis.file_name.clone(),
        extracted_at: Utc::now(),
        preservation_level,
        timestamps,
        gps,
        camera,
        media_properties: ManifestMediaProperties {
            width: analysis.video.width,
            height: analysis.video.height,
            frame_rate: analysis.video.frame_rate,
            duration_seconds: analysis.duration_seconds,
            rotation: analysis.video.rotation,
            is_hdr: analysis.video.is_hdr,
            color_primaries: analysis.video.color_primaries.clone(),
            color_transfer: analysis.video.color_transfer.clone(),
            color_space: analysis.video.color_space.clone(),
            pix_fmt: analysis.video.pix_fmt.clone(),
        },
        raw_tags,
        sources,
    })
}

pub fn save_manifest(manifest: &MetadataManifest, path: &Path) -> Result<(), MetadataError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let json = serde_json::to_string_pretty(manifest)?;
    std::fs::write(path, json)?;
    Ok(())
}

pub fn load_manifest(path: &Path) -> Result<MetadataManifest, MetadataError> {
    let data = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&data)?)
}

/// Builds FFmpeg `-metadata` arguments to embed key timestamps, GPS, and camera info
/// directly during encoding/muxing.
pub fn build_ffmpeg_metadata_args(manifest: &MetadataManifest, include_gps: bool) -> Vec<String> {
    let mut args = Vec::new();

    if let Some(ct) = &manifest.timestamps.creation_time {
        args.push("-metadata".to_string());
        args.push(format!("creation_time={}", ct));
    } else if let Some(qt) = &manifest.timestamps.quicktime_creation_date {
        args.push("-metadata".to_string());
        args.push(format!("creation_time={}", qt));
    }

    if let Some(qt) = &manifest.timestamps.quicktime_creation_date {
        args.push("-metadata".to_string());
        args.push(format!("com.apple.quicktime.creationdate={}", qt));
    }

    if include_gps && manifest.preservation_level != PreservationLevel::Compatible {
        if let Some(gps) = &manifest.gps {
            let iso = gps
                .raw_iso6709
                .clone()
                .unwrap_or_else(|| gps.to_iso6709());
            args.push("-metadata".to_string());
            args.push(format!("location={}", iso));
            args.push("-metadata".to_string());
            args.push(format!("com.apple.quicktime.location.iso6709={}", iso));
        }
    } else if include_gps {
        if let Some(gps) = &manifest.gps {
            let iso = gps
                .raw_iso6709
                .clone()
                .unwrap_or_else(|| gps.to_iso6709());
            args.push("-metadata".to_string());
            args.push(format!("location={}", iso));
        }
    }

    if let Some(make) = &manifest.camera.make {
        args.push("-metadata".to_string());
        args.push(format!("com.apple.quicktime.make={}", make));
    }
    if let Some(model) = &manifest.camera.model {
        args.push("-metadata".to_string());
        args.push(format!("com.apple.quicktime.model={}", model));
    }

    args
}

/// Performs post-encode metadata restoration via ExifTool when available to maximize
/// QuickTime/MP4 atom compatibility (e.g. Google Photos timeline dates & GPS).
pub fn restore_metadata_with_exiftool(
    output_path: &Path,
    manifest: &MetadataManifest,
    include_gps: bool,
) -> Result<RestoreResult, MetadataError> {
    if which::which("exiftool").is_err() {
        return Ok(RestoreResult {
            method: "ffmpeg_only".to_string(),
            applied_fields: Vec::new(),
            warnings: vec!["ExifTool not installed; relied on FFmpeg container metadata.".to_string()],
        });
    }

    let mut cmd = Command::new("exiftool");
    cmd.args(["-overwrite_original", "-api", "QuickTimeUTC"]);
    let mut applied = Vec::new();
    let mut warnings = Vec::new();

    if let Some(ts) = manifest.timestamps.best_recording_timestamp() {
        let normalized = normalize_for_exiftool(ts);
        cmd.arg(format!("-QuickTime:CreateDate={}", normalized));
        cmd.arg(format!("-QuickTime:ModifyDate={}", normalized));
        cmd.arg(format!("-Keys:CreationDate={}", ts));
        applied.push("creation_date".to_string());
    }

    if include_gps {
        if let Some(gps) = &manifest.gps {
            cmd.arg(format!(
                "-Keys:GPSCoordinates={} {}, {}",
                gps.latitude, gps.longitude, gps.altitude.unwrap_or(0.0)
            ));
            applied.push("gps".to_string());
        }
    }

    if let Some(make) = &manifest.camera.make {
        cmd.arg(format!("-Keys:Make={}", make));
        applied.push("camera_make".to_string());
    }
    if let Some(model) = &manifest.camera.model {
        cmd.arg(format!("-Keys:Model={}", model));
        applied.push("camera_model".to_string());
    }

    if applied.is_empty() {
        return Ok(RestoreResult {
            method: "exiftool_skipped".to_string(),
            applied_fields: applied,
            warnings: vec!["No additional metadata fields to restore via ExifTool.".to_string()],
        });
    }

    cmd.arg(output_path);
    let output = cmd.output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        warnings.push(format!("ExifTool exited with warning/error: {}", stderr.trim()));
    }

    Ok(RestoreResult {
        method: "exiftool".to_string(),
        applied_fields: applied,
        warnings,
    })
}

fn run_exiftool_json(path: &Path) -> Result<HashMap<String, String>, MetadataError> {
    let output = Command::new("exiftool")
        .args(["-j", "-G1", "-n"])
        .arg(path)
        .output()?;

    if !output.status.success() {
        return Err(MetadataError::ExifToolFailed(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }

    let arr: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout)?;
    let mut map = HashMap::new();
    if let Some(serde_json::Value::Object(obj)) = arr.into_iter().next() {
        for (k, v) in obj {
            let s = match v {
                serde_json::Value::String(s) => s,
                serde_json::Value::Number(n) => n.to_string(),
                serde_json::Value::Bool(b) => b.to_string(),
                _ => continue,
            };
            map.insert(k, s);
        }
    }
    Ok(map)
}

fn find_tag(map: &HashMap<String, String>, keys: &[&str]) -> Option<String> {
    for wanted in keys {
        if let Some(v) = map.get(*wanted) {
            if !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
        let wanted_lower = wanted.to_ascii_lowercase();
        for (k, v) in map {
            if k.to_ascii_lowercase() == wanted_lower && !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn extract_timezone_offset(ts: &str) -> Option<String> {
    let s = ts.trim();
    if s.ends_with('Z') || s.ends_with('z') {
        return Some("+00:00".to_string());
    }
    // Look for trailing +HH:MM, -HH:MM, +HHMM, -HHMM after date part
    if s.len() >= 19 {
        let tail = &s[10..];
        for (idx, ch) in tail.char_indices().rev() {
            if ch == '+' || ch == '-' {
                let off = &tail[idx..];
                if off.len() == 5 || off.len() == 6 {
                    return Some(off.to_string());
                }
            }
        }
    }
    None
}

fn normalize_for_exiftool(ts: &str) -> String {
    // Converts ISO 8601 "2023-07-15T14:30:00+05:30" or "2023-07-15T14:30:00.000000Z"
    // to "2023:07:15 14:30:00"
    let s = ts.trim();
    let date_time = s.split(['.', 'Z', 'z', '+']).next().unwrap_or(s);
    let date_time = if let Some((date_part, time_part)) = date_time.split_once('T') {
        format!("{} {}", date_part.replace('-', ":"), time_part)
    } else {
        date_time.replace('-', ":")
    };
    date_time.chars().take(19).collect()
}

pub fn parse_iso6709(raw: &str) -> Option<GpsMetadata> {
    // Example: "+12.9716+077.5946+920.0/" or "+37.7749-122.4194/"
    let s = raw.trim().trim_end_matches('/');
    let mut parts: Vec<&str> = Vec::new();
    let mut start = 0;
    for (idx, ch) in s.char_indices() {
        if (ch == '+' || ch == '-') && idx > 0 {
            parts.push(&s[start..idx]);
            start = idx;
        }
    }
    parts.push(&s[start..]);

    if parts.len() >= 2 {
        let lat = parts[0].parse::<f64>().ok()?;
        let lon = parts[1].parse::<f64>().ok()?;
        let alt = parts.get(2).and_then(|a| a.parse::<f64>().ok());
        if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
            return Some(GpsMetadata {
                latitude: lat,
                longitude: lon,
                altitude: alt,
                raw_iso6709: Some(raw.trim().to_string()),
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_iso6709_gps() {
        let gps = parse_iso6709("+12.9716+077.5946+920.0/").unwrap();
        assert!((gps.latitude - 12.9716).abs() < 1e-4);
        assert!((gps.longitude - 77.5946).abs() < 1e-4);
        assert_eq!(gps.altitude, Some(920.0));
        assert!(gps.to_iso6709().starts_with("+12.9716+077.5946"));
    }

    #[test]
    fn extracts_timezone_and_normalizes_timestamps() {
        assert_eq!(
            extract_timezone_offset("2023-07-15T14:30:00+05:30"),
            Some("+05:30".to_string())
        );
        assert_eq!(
            extract_timezone_offset("2023-07-15T09:00:00.000000Z"),
            Some("+00:00".to_string())
        );
        assert_eq!(
            normalize_for_exiftool("2023-07-15T14:30:00+05:30"),
            "2023:07:15 14:30:00"
        );
    }
}
