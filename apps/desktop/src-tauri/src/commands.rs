// Tauri 2 command handlers bridging the React UI to `smartcompress-core`.
// Enable with `cargo tauri dev` once platform WebKit/GTK dependencies are installed.

use std::path::PathBuf;

pub fn analyze_video_cmd(path: String) -> Result<String, String> {
    let analysis = smartcompress_core::analyze_video(&PathBuf::from(path))
        .map_err(|e| e.to_string())?;
    serde_json::to_string(&analysis).map_err(|e| e.to_string())
}

pub fn detect_encoders_cmd() -> Result<String, String> {
    let caps = smartcompress_core::detect_encoders().map_err(|e| e.to_string())?;
    serde_json::to_string(&caps).map_err(|e| e.to_string())
}
