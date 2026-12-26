#!/usr/bin/env bash
# Compile the Rust cdylib and pair it with the Java Activity shipped by the
# exact locked Miniquad version. Requires SDK, NDK, JDK and Python 3.
set -euo pipefail
cd "$(dirname "$0")/.."

arch=${ARCH:-aarch64-linux-android}
case "$arch" in
    aarch64-linux-android) abi=arm64-v8a; triple=aarch64-linux-android ;;
    x86_64-linux-android) abi=x86_64; triple=x86_64-linux-android ;;
    *) echo "Unsupported Android target: $arch" >&2; exit 1 ;;
esac
sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:?Set ANDROID_HOME or ANDROID_SDK_ROOT}}
ndk=${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:?Set ANDROID_NDK_HOME or ANDROID_NDK_ROOT}}
build_tools="$sdk/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}"
compile_sdk=${ANDROID_COMPILE_SDK:-34}
jar="$sdk/platforms/android-$compile_sdk/android.jar"
[[ -f "$jar" ]] || { echo "Missing SDK package platforms;android-$compile_sdk" >&2; exit 1; }
for tool in aapt d8 zipalign apksigner; do
    [[ -x "$build_tools/$tool" ]] || { echo "Missing Android build tool: $build_tools/$tool" >&2; exit 1; }
done
case $(uname -s) in
    Linux) host=linux-x86_64 ;;
    Darwin) host=darwin-x86_64 ;;
    *) echo "Build the APK on Linux or macOS" >&2; exit 1 ;;
esac
bin="$ndk/toolchains/llvm/prebuilt/$host/bin"

rustup target add "$arch"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cargo metadata --locked --format-version 1 --filter-platform "$arch" > "$work/cargo.json"
min_api=$(python3 tools/android_package.py min-sdk "$work/cargo.json" "$compile_sdk")
linker="$bin/$triple$min_api-clang"
[[ -x "$linker" ]] || { echo "Missing NDK compiler: $linker" >&2; exit 1; }
link_var=$(printf '%s' "$arch" | tr '[:lower:]-' '[:upper:]_')
export "CARGO_TARGET_${link_var}_LINKER=$linker"

# Explicit target dir makes the APK's library input independent of local Cargo
# target-dir configuration. Build the library, not the desktop binary.
cargo rustc --locked --release --lib --crate-type cdylib --target "$arch" --features public --target-dir target -- \
    -C link-arg=-Wl,-z,max-page-size=16384
library="target/$arch/release/libopphilon.so"
[[ -s "$library" ]] || { echo "No Android shared library: $library" >&2; exit 1; }
"$bin/llvm-nm" -D --defined-only "$library" > "$work/exports.txt"
grep -Eq '[[:space:]]Java_quad_1native_QuadNative_init$' "$work/exports.txt"

python3 tools/android_package.py prepare "$work/cargo.json" "$work" "$compile_sdk"
mkdir -p "$work/classes" "$work/dex" target/release/apk
javac --release 8 -classpath "$jar" -d "$work/classes" "$work"/*.java
find "$work/classes" -name '*.class' -exec "$build_tools/d8" --lib "$jar" --min-api "$min_api" --output "$work/dex" {} +
"$build_tools/aapt" package -f -M "$work/AndroidManifest.xml" -I "$jar" -F "$work/base.apk"
python3 tools/android_package.py add "$work" "$library" "$abi"
"$build_tools/zipalign" -f -P 16 4 "$work/base.apk" "$work/aligned.apk"

# CI uses a disposable debug signature; callers can reuse a local debug key.
key=${ANDROID_DEBUG_KEYSTORE:-"$HOME/.android/debug.keystore"}
if [[ ! -f "$key" ]]; then
    mkdir -p "$(dirname "$key")"
    keytool -genkeypair -keystore "$key" -storepass android -keypass android \
        -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Android Debug,O=Android,C=US'
fi
apk=target/release/apk/OpPhilon.apk
"$build_tools/apksigner" sign --ks "$key" --ks-key-alias androiddebugkey --ks-pass pass:android \
    --key-pass pass:android --out "$apk" "$work/aligned.apk"
"$build_tools/apksigner" verify "$apk"
"$build_tools/aapt" dump badging "$apk"
printf 'APK: %s\n' "$apk"
