#!/usr/bin/env bash
# Build an Android APK. Runs on Linux/macOS with the Android SDK+NDK and
# cargo-apk installed. Produces target/release/apk/*.apk (debug-signed).
set -euo pipefail
cd "$(dirname "$0")/.."

ARCH="${ARCH:-aarch64-linux-android}"

# Android NDK/SDK come from the environment or standard locations.
if [ -z "${ANDROID_NDK_HOME:-}" ] && [ -n "${ANDROID_NDK_ROOT:-}" ]; then
    export ANDROID_NDK_HOME="$ANDROID_NDK_ROOT"
fi
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
    echo "ANDROID_NDK_HOME is not set" >&2
    exit 1
fi

rustup target add "$ARCH" >/dev/null
if ! command -v cargo-apk >/dev/null 2>&1; then
    cargo install cargo-apk --locked
fi

# Match the architecture to the NDK toolchain that cargo-apk expects.
case "$ARCH" in
    aarch64-linux-android) CARGO_APK_TARGET="arm64-v8a" ;;
    x86_64-linux-android)  CARGO_APK_TARGET="x86_64" ;;
    *) echo "unsupported arch $ARCH" >&2; exit 1 ;;
esac

cargo apk build --release --target "$ARCH"
echo "APK: target/release/apk/"
ls -la target/release/apk/ 2>/dev/null || true
