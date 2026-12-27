//! Pure-Rust mobile/Android library entrypoint (`cdylib` + `rlib`).
//! Exposes stable C-ABI functions returning JSON payloads for `smartcompress-core`,
//! enabling Android builds via `cargo-ndk` / `android-activity` with zero Kotlin business logic.

use smartcompress_core::{
    analyze_video, detect_encoders, start_compression, CompressionRequest, JobManager,
};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::Path;

fn to_c_string(s: String) -> *mut c_char {
    CString::new(s).unwrap_or_else(|_| CString::new("{\"error\":\"nul byte\"}").unwrap()).into_raw()
}

/// Frees a string previously returned by this library.
#[no_mangle]
pub unsafe extern "C" fn sc_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = CString::from_raw(ptr);
    }
}

/// Returns JSON describing detected encoders and tools.
#[no_mangle]
pub extern "C" fn sc_detect_encoders() -> *mut c_char {
    let out = match detect_encoders() {
        Ok(caps) => serde_json::to_string(&caps).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}")),
        Err(e) => format!("{{\"error\":\"{e}\"}}"),
    };
    to_c_string(out)
}

/// Analyzes a video file path and returns JSON `MediaAnalysis`.
#[no_mangle]
pub unsafe extern "C" fn sc_analyze_video(path_ptr: *const c_char) -> *mut c_char {
    if path_ptr.is_null() {
        return to_c_string("{\"error\":\"null path\"}".to_string());
    }
    let Ok(path_str) = CStr::from_ptr(path_ptr).to_str() else {
        return to_c_string("{\"error\":\"invalid utf-8 path\"}".to_string());
    };
    let out = match analyze_video(Path::new(path_str)) {
        Ok(a) => serde_json::to_string(&a).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}")),
        Err(e) => format!("{{\"error\":\"{e}\"}}"),
    };
    to_c_string(out)
}

/// Runs a full compression job from a JSON `CompressionRequest` string.
#[no_mangle]
pub unsafe extern "C" fn sc_start_compression(request_json_ptr: *const c_char) -> *mut c_char {
    if request_json_ptr.is_null() {
        return to_c_string("{\"error\":\"null request\"}".to_string());
    }
    let Ok(req_str) = CStr::from_ptr(request_json_ptr).to_str() else {
        return to_c_string("{\"error\":\"invalid utf-8 request\"}".to_string());
    };
    let req: CompressionRequest = match serde_json::from_str(req_str) {
        Ok(r) => r,
        Err(e) => return to_c_string(format!("{{\"error\":\"invalid request json: {e}\"}}")),
    };
    let manager = JobManager::new();
    let out = match start_compression(&req, &manager) {
        Ok(o) => serde_json::to_string(&o).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}")),
        Err(e) => format!("{{\"error\":\"{e}\"}}"),
    };
    to_c_string(out)
}
