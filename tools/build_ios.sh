#!/usr/bin/env bash
# Build an iOS app bundle on macOS with Xcode. Produces
# target/ios/OpPhilon.app, then wraps it into an unsigned OpPhilon.ipa.
# A signed, installable IPA additionally needs a developer certificate and a
# provisioning profile (set TEAM_ID / PROFILE or build through Xcode).
set -euo pipefail
cd "$(dirname "$0")/.."

ARCH="aarch64-apple-ios"
APP_NAME="OpPhilon"
rustup target add "$ARCH" >/dev/null

# cargo-mobile2 generates and drives the Xcode project for macroquad apps.
if ! command -v cargo-mobile >/dev/null 2>&1; then
    cargo install --git https://github.com/tauri-apps/cargo-mobile2
fi

# Generate the ios/ project once, then build the static lib + bundle.
cargo mobile init --name "$APP_NAME" --org cat.xuegao >/dev/null 2>&1 || true
cargo apple build --release --target "$ARCH"

APP="target/ios/$APP_NAME.app"
if [ -d "$APP" ]; then
    rm -f "target/ios/$APP_NAME.ipa"
    mkdir -p target/ios/Payload
    cp -R "$APP" target/ios/Payload/
    (cd target/ios && zip -qr "$APP_NAME.ipa" Payload)
    rm -rf target/ios/Payload
    echo "Unsigned IPA: target/ios/$APP_NAME.ipa"
else
    echo "App bundle not found at $APP" >&2
    exit 1
fi
