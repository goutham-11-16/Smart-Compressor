# SmartCompress

*Compress smarter. Preserve every moment.*

Cross-platform, offline-first video optimization that reduces video file sizes while preserving visual quality and original recording metadata (recording date/time, timezone, GPS coordinates, camera info, orientation, HDR/color profile).

## Architecture

SmartCompress uses a **shared Rust core** with native platform applications:

- **Desktop (Windows & Linux)**: Tauri 2 + React + TypeScript (`apps/desktop`)
- **Android**: Kotlin + Jetpack Compose (`apps/android`)
- **Shared Core**: Rust workspace (`crates/`)

### Rust Workspace Crates

| Crate | Responsibility |
| --- | --- |
| `smartcompress-core` | Pipeline coordinator, stable API, and `smartcompress` CLI |
| `media-analyzer` | FFprobe stream/container inspection & input validation |
| `compression-engine` | Smart Auto & Manual codec/profile selection and FFmpeg runner |
| `metadata-engine` | Extraction (FFprobe + ExifTool), JSON manifest, restoration |
| `quality-engine` | VMAF perceptual quality evaluation (with SSIM/PSNR fallback) |
| `job-manager` | Job queues, workspace isolation, temp cleanup, cancellation |
| `hardware-detection` | Runtime encoder detection (NVENC, QSV, VAAPI, AMF, VideoToolbox, software) |
| `verification-engine` | Output integrity & metadata comparison report |

## Prerequisites

- Rust 1.75+ (`cargo`)
- `ffmpeg` and `ffprobe` on `PATH`
- `exiftool` (optional, recommended for extended QuickTime/GPS metadata coverage)
- Node.js 20+ (for `apps/desktop`)

## Quick Start (CLI Core Engine)

```bash
# Build the workspace
cargo build --workspace

# Inspect available hardware and software encoders
cargo run -p smartcompress-core -- encoders

# Analyze a video
cargo run -p smartcompress-core -- analyze path/to/video.mp4

# Compress using Smart Auto (Balanced profile)
cargo run -p smartcompress-core -- compress path/to/video.mp4 \
  --output path/to/optimized_video.mp4 \
  --profile balanced

# Manual mode example
cargo run -p smartcompress-core -- compress path/to/video.mp4 \
  --output path/to/optimized_video.mp4 \
  --mode manual \
  --codec hevc \
  --crf 24 \
  --preset medium \
  --preservation-level full
```

Each compression run produces:
- `optimized_video.mp4` (never overwrites the original source file)
- `optimized_video.metadata.json` (metadata manifest backup)
- `verification_report.json` (integrity, quality, and metadata comparison report)

## Running Tests

```bash
cargo test --workspace
```

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Codecs](docs/CODECS.md)
- [Metadata Preservation](docs/METADATA.md)
- [Quality Evaluation](docs/QUALITY.md)
- [Contributing](docs/CONTRIBUTING.md)
