#!/bin/bash
set -euo pipefail
# Uses installed tools only. Nothing is downloaded or installed by this script.
project=$(cd "$(dirname "$0")" && pwd -P)
repo=$(cd "$project/../../.." && pwd -P)
sdk=${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}
build=${READMD_ANDROID_BUILD_DIR:-"$project/build"}
platform=35
tools_version=35.0.0
ndk_version=28.2.13676358
min_api=28
case "$(uname -s)" in Darwin) host=darwin-x86_64;; Linux) host=linux-x86_64;; *) echo "Only macOS and Linux hosts are supported" >&2; exit 2;; esac
ndk=${ANDROID_NDK_HOME:-"$sdk/ndk/$ndk_version"}
toolchain="$ndk/toolchains/llvm/prebuilt/$host"
java_bin=${JAVA_HOME:+"$JAVA_HOME/bin/"}
missing=0
need_file() { if test ! -f "$1"; then echo "Missing: $1" >&2; missing=1; fi; }
need_command() { if ! command -v "$1" >/dev/null 2>&1; then echo "Missing command: $1" >&2; missing=1; fi; }
if test -z "$sdk"; then echo "Set ANDROID_SDK_ROOT to an existing SDK" >&2; missing=1; fi
need_file "$sdk/platforms/android-$platform/android.jar"
need_file "$sdk/build-tools/$tools_version/core-lambda-stubs.jar"
for tool in aapt2 d8 zipalign apksigner; do need_file "$sdk/build-tools/$tools_version/$tool"; done
need_file "$toolchain/bin/aarch64-linux-android${min_api}-clang"
need_file "$toolchain/bin/llvm-ar"
for tool in cargo rustup node zip "${java_bin}java" "${java_bin}javac" "${java_bin}jar" "${java_bin}keytool"; do need_command "$tool"; done
if command -v rustup >/dev/null 2>&1 && ! rustup target list --installed | grep -qx aarch64-linux-android; then
    echo "Missing Rust target: aarch64-linux-android" >&2; missing=1
fi
if test "$missing" -ne 0; then exit 2; fi
node "$repo/tools/stage-mobile-publication-fonts.mjs" --check
if test "${1:-}" = --check; then
    echo "Android prerequisites ready: API $platform, build-tools $tools_version, NDK $ndk_version, arm64-v8a, locked publication fonts"
    exit 0
fi
if test "$#" -ne 0; then echo "Usage: $0 [--check]" >&2; exit 2; fi
case "$build" in /*) ;; *) echo "READMD_ANDROID_BUILD_DIR must be absolute" >&2; exit 2;; esac
mkdir -p "$build"
build=$(cd "$build" && pwd -P)
case "$build" in /|"$repo"|"$project"|"$sdk") echo "Choose a dedicated build directory" >&2; exit 2;; esac
staging="$build/staging"
classes="$build/classes"
rm -rf "$staging" "$classes"
mkdir -p "$staging/lib/arm64-v8a" "$classes"
: "${CARGO_TARGET_DIR:?Set CARGO_TARGET_DIR to the shared Rust target directory}"
export CARGO_TARGET_DIR
case "$CARGO_TARGET_DIR" in /*) ;; *) echo "CARGO_TARGET_DIR must be absolute" >&2; exit 2;; esac
export CARGO_INCREMENTAL=0
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
export CC_aarch64_linux_android="$toolchain/bin/aarch64-linux-android${min_api}-clang"
export AR_aarch64_linux_android="$toolchain/bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
export TMPDIR="$build/tmp"
mkdir -p "$TMPDIR"
cargo rustc --manifest-path "$repo/rust/Cargo.toml" --locked --offline -p readmd-kernel --lib \
    --no-default-features --features mobile-ffi --target aarch64-linux-android --crate-type staticlib
"$CC_aarch64_linux_android" -shared -fPIC -fvisibility=hidden -Wall -Wextra -Werror \
    -I "$project/../include" "$project/jni/readmd_bridge.c" \
    "$CARGO_TARGET_DIR/aarch64-linux-android/debug/libreadmd_kernel.a" \
    -Wl,-soname,libreadmd_mobile.so -Wl,--exclude-libs,ALL -Wl,--gc-sections -Wl,--no-undefined \
    -Wl,-z,max-page-size=16384 -ldl -llog -landroid -lm -o "$staging/lib/arm64-v8a/libreadmd_mobile.so"
node "$project/scripts/stage-web-assets.mjs" "$staging/assets"
node "$repo/tools/stage-mobile-publication-fonts.mjs" --output "$staging/assets/web"
tools="$sdk/build-tools/$tools_version"
"$tools/aapt2" compile --dir "$project/res" -o "$build/compiled-res.zip"
"$tools/aapt2" link -o "$build/resources.apk" --manifest "$project/AndroidManifest.xml" \
    -I "$sdk/platforms/android-$platform/android.jar" --min-sdk-version "$min_api" \
    --target-sdk-version "$platform" --version-name "$(cat "$repo/VERSION")" \
    -A "$staging/assets" "$build/compiled-res.zip"
"${java_bin}javac" -g -source 8 -target 8 \
    -bootclasspath "$sdk/build-tools/$tools_version/core-lambda-stubs.jar:$sdk/platforms/android-$platform/android.jar" \
    -d "$classes" "$project"/src/org/readmd/mobile/*.java
"${java_bin}jar" cf "$build/classes.jar" -C "$classes" .
"$tools/d8" --debug --min-api "$min_api" --lib "$sdk/platforms/android-$platform/android.jar" \
    --output "$staging" "$build/classes.jar"
cp "$build/resources.apk" "$build/unsigned.apk"
(cd "$staging" && zip -q "$build/unsigned.apk" classes*.dex lib/arm64-v8a/libreadmd_mobile.so)
"$tools/zipalign" -f -P 16 4 "$build/unsigned.apk" "$build/aligned.apk"
if test ! -f "$build/debug.keystore"; then
    "${java_bin}keytool" -genkeypair -keystore "$build/debug.keystore" -storepass android -alias readmd-debug \
        -keypass android -dname 'CN=ReadMD Development' -keyalg RSA -keysize 2048 -validity 10000
fi
apk="$build/ReadMD-android-arm64-debug.apk"
"$tools/apksigner" sign --ks "$build/debug.keystore" --ks-key-alias readmd-debug --ks-pass pass:android \
    --key-pass pass:android --out "$apk" "$build/aligned.apk"
"$tools/apksigner" verify "$apk"
"$tools/zipalign" -c -P 16 4 "$apk"
echo "Built: $apk"
