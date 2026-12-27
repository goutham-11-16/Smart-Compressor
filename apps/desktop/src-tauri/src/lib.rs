mod commands;

use smartcompress_core::JobManager;
use std::sync::Arc;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let job_manager = Arc::new(JobManager::new());

    tauri::Builder::default()
        .manage(job_manager)
        .invoke_handler(tauri::generate_handler![
            commands::detect_encoders_cmd,
            commands::analyze_video_cmd,
            commands::extract_metadata_cmd,
            commands::estimate_compression_cmd,
            commands::start_compression_cmd,
            commands::cancel_compression_cmd,
            commands::list_jobs_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SmartCompress desktop application");
}
