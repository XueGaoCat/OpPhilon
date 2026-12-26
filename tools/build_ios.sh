#!/usr/bin/env bash
# Miniquad supplies UIApplicationMain. Link the existing Rust binary against
# the device SDK, then wrap it in an unsigned application bundle.
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ $(uname -s) != Darwin ]]; then
    echo "Building the iOS device executable requires macOS and Xcode." >&2
    exit 1
fi
arch=aarch64-apple-ios
rustup target list --installed | grep -Fx "$arch" >/dev/null || rustup target add "$arch"
rustc --version
SDKROOT=$(xcrun --sdk iphoneos --show-sdk-path)
CARGO_TARGET_AARCH64_APPLE_IOS_LINKER=$(xcrun --sdk iphoneos --find clang)
export SDKROOT CARGO_TARGET_AARCH64_APPLE_IOS_LINKER
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-15.0}"
printf 'Building %s, minimum iOS %s, SDK %s\n' "$arch" "$IPHONEOS_DEPLOYMENT_TARGET" "$SDKROOT"

cargo build --locked --release --target "$arch" --target-dir target --features public --bin opphilon
binary="target/$arch/release/opphilon"
[[ -s "$binary" ]] || { echo "No device executable: $binary" >&2; exit 1; }
xcrun lipo "$binary" -verify_arch arm64
xcrun vtool -show-build "$binary"

cargo metadata --locked --no-deps --format-version 1 |
    python3 tools/ios_package.py "$binary" target/ios "$IPHONEOS_DEPLOYMENT_TARGET"
plutil -lint target/ios/OpPhilon.app/Info.plist
unzip -tq target/ios/OpPhilon.ipa
echo "Unsigned IPA: target/ios/OpPhilon.ipa"
