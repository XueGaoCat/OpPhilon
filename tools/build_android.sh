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
key=${ANDROID_DEBUG_KEYSTORE:-"$HOME/.android/debug.keystore"}
python=python3
suffix=
case $(uname -s) in
    Linux) host=linux-x86_64 ;;
    Darwin) host=darwin-x86_64 ;;
    MINGW*|MSYS*)
        host=windows-x86_64
        suffix=.cmd
        python=python
        sdk=$(cygpath -u "$sdk")
        ndk=$(cygpath -u "$ndk")
        key=$(cygpath -u "$key")
        ;;
    *) echo "Use Linux, macOS or Git Bash for Windows" >&2; exit 1 ;;
esac
build_tools="$sdk/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}"
compile_sdk=${ANDROID_COMPILE_SDK:-34}
jar="$sdk/platforms/android-$compile_sdk/android.jar"
[[ -f "$jar" ]] || { echo "Missing SDK package platforms;android-$compile_sdk" >&2; exit 1; }
for tool in aapt zipalign; do
    [[ -x "$build_tools/$tool" ]] || { echo "Missing Android build tool: $build_tools/$tool" >&2; exit 1; }
done
for tool in d8 apksigner; do
    [[ -s "$build_tools/lib/$tool.jar" ]] || { echo "Missing Android build tool: $tool.jar" >&2; exit 1; }
done
bin="$ndk/toolchains/llvm/prebuilt/$host/bin"

rustup target list --installed | grep -Fx "$arch" >/dev/null || rustup target add "$arch"
rustc --version
java -version
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cargo metadata --locked --format-version 1 --filter-platform "$arch" > "$work/cargo.json"
min_api=$("$python" tools/android_package.py min-sdk "$work/cargo.json" "$compile_sdk")
linker="$bin/$triple$min_api-clang$suffix"
[[ -x "$linker" || ( -n "$suffix" && -f "$linker" ) ]] || { echo "Missing NDK compiler: $linker" >&2; exit 1; }
if [[ -n "$suffix" ]]; then linker=$(cygpath -m "$linker"); fi
link_var=$(printf '%s' "$arch" | tr '[:lower:]-' '[:upper:]_')
export "CARGO_TARGET_${link_var}_LINKER=$linker"
# rustls uses ring, whose C and assembly objects must use the Android NDK
# for the same ABI and minimum API as rustc.
target_var=${arch//-/_}
export "CC_${target_var}=$linker"
ar="$bin/llvm-ar"
if [[ -n "$suffix" ]]; then ar=$(cygpath -m "$ar.exe"); fi
export "AR_${target_var}=$ar"
printf 'Android %s, %s, API %s, compiler: %s\n' "$arch" "$abi" "$min_api" "$linker"

# Explicit target dir makes the APK's library input independent of local Cargo
# target-dir configuration. Build the library, not the desktop binary.
cargo rustc --locked --release --lib --crate-type cdylib --target "$arch" --features public --target-dir target -- \
    -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,--no-undefined
library="target/$arch/release/libopphilon.so"
[[ -s "$library" ]] || { echo "No Android shared library: $library" >&2; exit 1; }
"$bin/llvm-nm" -D --defined-only "$library" > "$work/exports.txt"
grep -Eq '[[:space:]]Java_quad_1native_QuadNative_init[[:space:]]*$' "$work/exports.txt" || {
    echo 'libopphilon.so is missing the JNI entry point QuadNative.init' >&2; exit 1;
}

"$python" tools/android_package.py prepare "$work/cargo.json" "$work" "$compile_sdk"
mkdir -p "$work/classes" "$work/dex" target/release/apk
javac --release 8 -encoding UTF-8 -classpath "$jar" -d "$work/classes" "$work"/*.java
javap -J-Duser.language=en -s -classpath "$work/classes" quad_native.QuadNative > "$work/methods.txt"
"$python" tools/android_package.py verify-jni "$work/methods.txt" src/android_entry.rs
jar cf "$work/classes.jar" -C "$work/classes" .
java -cp "$build_tools/lib/d8.jar" com.android.tools.r8.D8 \
    --lib "$jar" --min-api "$min_api" --output "$work/dex" "$work/classes.jar"
"$build_tools/aapt" package -f -M "$work/AndroidManifest.xml" -I "$jar" -F "$work/base.apk"
"$python" tools/android_package.py add "$work" "$library" "$abi"
"$build_tools/zipalign" -f -P 16 4 "$work/base.apk" "$work/aligned.apk"

# CI uses a disposable debug signature; callers can reuse a local debug key.
if [[ ! -f "$key" ]]; then
    mkdir -p "$(dirname "$key")"
    keytool -genkeypair -keystore "$key" -storepass android -keypass android \
        -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Android Debug,O=Android,C=US'
fi
apk=target/release/apk/OpPhilon.apk
java -jar "$build_tools/lib/apksigner.jar" sign --ks "$key" --ks-key-alias androiddebugkey --ks-pass pass:android \
    --key-pass pass:android --out "$work/signed.apk" "$work/aligned.apk"
java -jar "$build_tools/lib/apksigner.jar" verify --verbose "$work/signed.apk"
"$build_tools/zipalign" -c -P 16 4 "$work/signed.apk"
"$build_tools/aapt" dump badging "$work/signed.apk" | tee "$work/badging.txt"
grep -q '^launchable-activity:' "$work/badging.txt" || { echo 'APK has no launcher' >&2; exit 1; }
grep -Fq "native-code: '$abi'" "$work/badging.txt" || { echo "Missing $abi library" >&2; exit 1; }
cp "$work/signed.apk" "$apk"
printf 'APK: %s\n' "$apk"
