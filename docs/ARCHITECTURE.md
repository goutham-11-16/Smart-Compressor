# SmartCompress Architecture (100% Pure Rust)

The entire SmartCompress repository is implemented in **Rust** for maximum performance, memory safety, low binary footprint, and zero runtime bloat across desktop, mobile, and CLI.

## Layers

1. **Applications (`apps/`)**
   - **`smartcompress-desktop`**: Native `eframe`/`egui` GPU-accelerated desktop app with an obsidian dark theme and background worker threads (`std::sync::mpsc`) so the UI never blocks during encoding.
   - **`smartcompress-mobile`**: Pure-Rust `cdylib`/`rlib` exposing C-ABI JSON entrypoints (`sc_detect_encoders`, `sc_analyze_video`, `sc_start_compression`, `sc_free_string`).
   - **`smartcompress` CLI**: Command-line frontend in `crates/smartcompress-core`.

2. **Shared Rust Core (`crates/`)**
   - `smartcompress-core`, `media-analyzer`, `compression-engine`, `metadata-engine`, `quality-engine`, `job-manager`, `hardware-detection`, `verification-engine`.

3. **Core Architectural Rule**
   Never sacrifice the original recording date or silently sacrifice visual quality just to achieve a smaller file. Originals are never overwritten.
