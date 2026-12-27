#!/usr/bin/env bash
set -euo pipefail

echo "Building SmartCompress Rust core (release)..."
cargo build --workspace --release

echo "Running workspace tests..."
cargo test --workspace

echo "Build complete. CLI binary: target/release/smartcompress"
