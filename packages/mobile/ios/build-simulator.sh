#!/bin/sh
set -eu
: "${CARGO_TARGET_DIR:?Set CARGO_TARGET_DIR to the shared Rust build directory}"
case "$CARGO_TARGET_DIR" in /*) ;; *) echo "CARGO_TARGET_DIR must be absolute" >&2; exit 2;; esac
derived=${1:?Pass an absolute directory for Xcode build products}
case "$derived" in /*) ;; *) echo "Xcode build directory must be absolute" >&2; exit 2;; esac
cd "$(dirname "$0")"
node_bin=$(command -v node)
"$node_bin" ../../../tools/stage-mobile-publication-fonts.mjs --check
export CARGO_INCREMENTAL=0 IPHONEOS_DEPLOYMENT_TARGET=17.0
case "$(uname -m)" in arm64) triple=aarch64-apple-ios-sim; arch=arm64;; x86_64) triple=x86_64-apple-ios; arch=x86_64;; *) exit 2;; esac
cargo rustc --manifest-path ../../../rust/Cargo.toml --locked --offline -p readmd-kernel --lib --no-default-features --features mobile-ffi --target "$triple" --crate-type staticlib
xcodebuild -project ReadMD.xcodeproj -scheme ReadMD -configuration Debug -destination 'generic/platform=iOS Simulator' -derivedDataPath "$derived" "ARCHS=$arch" "READMD_NODE=$node_bin" "READMD_MOBILE_FONT_PACK=${READMD_MOBILE_FONT_PACK:-}" "READMD_RUST_LIBRARY=$CARGO_TARGET_DIR/$triple/debug/libreadmd_kernel.a" build
