#!/usr/bin/env bash
set -euo pipefail

echo "Building SmartCompress Android app..."
if [ ! -d "apps/android" ]; then
  echo "apps/android directory not found"
  exit 1
fi
echo "Run ./gradlew assembleDebug inside apps/android once Android SDK/NDK and cargo-ndk are configured."
