# SmartCompress Architecture

SmartCompress is structured around a shared Rust core engine with native platform interfaces for Android, Windows, and Linux.

## Layers

1. **Platform Applications**
   - **Android (`apps/android`)**: Native Kotlin + Jetpack Compose, using Storage Access Framework (SAF), WorkManager for background jobs, and a JNI/UniFFI bridge to the Rust core.
   - **Desktop (`apps/desktop`)**: Tauri 2 + React + TypeScript targeting Windows (`.exe`/`.msi`) and Linux (`.deb`/AppImage).

2. **Shared Rust Core (`crates/`)**
   - `smartcompress-core`: Public API & pipeline orchestrator (`analyze_video`, `extract_metadata`, `create_manifest`, `estimate_compression`, `start_compression`, `cancel_compression`, `restore_metadata`, `verify_output`).
   - `media-analyzer`: FFprobe inspection and input validation.
   - `compression-engine`: Smart Auto strategy selector, Manual options, and FFmpeg runner.
   - `metadata-engine`: Extraction (FFprobe + ExifTool), JSON manifest backup, and restoration.
   - `quality-engine`: VMAF perceptual quality evaluation with SSIM/PSNR fallback.
   - `job-manager`: Isolated per-job working directories, cancellation tokens, and cleanup.
   - `hardware-detection`: Runtime tool & encoder discovery (NVENC, VAAPI, QSV, AMF, VideoToolbox, software).
   - `verification-engine`: Post-compression integrity and metadata comparison report.

3. **Core Architectural Rule**
   Never sacrifice the original recording date or silently sacrifice visual quality just to achieve a smaller file. Originals are never overwritten.
