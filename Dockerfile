# Stage 1: Build SmartCompress (100% pure Rust) with all native dependencies preinstalled
FROM rust:1.85-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libxkbcommon-dev \
    libxcb-render0-dev \
    libxcb-shape0-dev \
    libxcb-xfixes0-dev \
    libwayland-dev \
    libgl1-mesa-dev \
    libglu1-mesa-dev \
    libgtk-3-dev \
    libsoup-3.0-dev \
    libjavascriptcoregtk-4.1-dev \
    libwebkit2gtk-4.1-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY . .

RUN cargo build --release -p smartcompress-desktop -p smartcompress-browser -p smartcompress-core

# Stage 2: Lean runtime image with FFmpeg, FFprobe, ExifTool, and WebKitGTK prebuilt
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    ffmpeg \
    libimage-exiftool-perl \
    libgtk-3-0 \
    libsoup-3.0-0 \
    libjavascriptcoregtk-4.1-0 \
    libwebkit2gtk-4.1-0 \
    libxkbcommon0 \
    libxcb-render0 \
    libxcb-shape0 \
    libxcb-xfixes0 \
    libwayland-client0 \
    libgl1 \
    libegl1 \
    ca-certificates \
    xdg-utils \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/smartcompress-desktop /usr/local/bin/smartcompress-desktop
COPY --from=builder /app/target/release/smartcompress-browser /usr/local/bin/smartcompress-browser
COPY --from=builder /app/target/release/smartcompress /usr/local/bin/smartcompress

WORKDIR /data
ENV DISPLAY=:0
ENTRYPOINT ["/usr/local/bin/smartcompress-desktop"]
