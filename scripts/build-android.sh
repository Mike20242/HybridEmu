#!/usr/bin/env bash
set -euo pipefail

if ! command -v cargo-ndk >/dev/null 2>&1; then
    echo "cargo-ndk is required (install with: cargo install cargo-ndk)" >&2
    exit 1
fi

(cd core && cargo ndk \
    -t arm64-v8a \
    -t armeabi-v7a \
    -t x86_64 \
    -o ../android/app/src/main/jniLibs \
    build --release)
