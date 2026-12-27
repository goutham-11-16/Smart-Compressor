# SmartCompress (100% Pure Rust)

*Compress smarter. Preserve every moment.*

Cross-platform, offline-first video optimization built **entirely in Rust** — no Node.js, no JavaScript, no Electron/WebView overhead, and no Kotlin/Gradle bloat.

## Workspace Architecture

### Applications (`apps/`)
- **`smartcompress-desktop`** (`apps/smartcompress-desktop`): Native GPU-accelerated desktop GUI built with `eframe` / `egui` (Windows & Linux) wired directly to `smartcompress-core`.
- **`smartcompress-mobile`** (`apps/smartcompress-mobile`): Pure-Rust `cdylib` + `rlib` library exposing stable C-ABI/JSON entrypoints for Android (`cargo-ndk`).
- **`smartcompress` CLI** (`crates/smartcompress-core/src/bin/smartcompress.rs`): Full-featured command-line tool.

### Shared Core Crates (`crates/`)
| Crate | Responsibility |
| --- | --- |
| `smartcompress-core` | Pipeline coordinator, stable API, and `smartcompress` CLI |
| `media-analyzer` | FFprobe stream/container inspection & input validation |
| `compression-engine` | Smart Auto & Manual codec/profile selection and FFmpeg runner |
| `metadata-engine` | Extraction (FFprobe + ExifTool), JSON manifest, restoration |
| `quality-engine` | VMAF perceptual quality evaluation (with SSIM/PSNR fallback) |
| `job-manager` | Job queues, workspace isolation, temp cleanup, cancellation |
| `hardware-detection` | Runtime-probed encoder detection (NVENC, VAAPI, QSV, AMF, VideoToolbox, software) |
| `verification-engine` | Output integrity & metadata comparison report |

## Prerequisites

- Rust 1.75+ (`cargo`)
- `ffmpeg` and `ffprobe` on `PATH`
- `exiftool` (optional, recommended for extended QuickTime/GPS metadata coverage)

## Quick Start

```bash
# Build all crates (core + CLI + native egui desktop GUI + mobile cdylib)
cargo build --workspace

# Run all unit and integration tests
cargo test --workspace

# Launch the native Rust desktop GUI
cargo run -p smartcompress-desktop

# Or use the CLI directly
cargo run -p smartcompress-core -- encoders
cargo run -p smartcompress-core -- analyze path/to/video.mp4
cargo run -p smartcompress-core -- compress path/to/video.mp4 \
  --output path/to/optimized_video.mp4 \
  --profile balanced \
  --preservation-level full \
  --evaluate-quality
```

## Documentation
- [Architecture](docs/ARCHITECTURE.md)
- [Codecs](docs/CODECS.md)
- [Metadata Preservation](docs/METADATA.md)
- [Quality Evaluation](docs/QUALITY.md)
- [Contributing](docs/CONTRIBUTING.md)
