#!/bin/sh
set -eu
setdir=${1:?Pass the dedicated simulator device-set path}
device=${2:?Pass the dedicated simulator UDID}
output=${3:?Pass an absolute test output directory}
case "$output" in /*) ;; *) echo 'Test output directory must be absolute' >&2; exit 2;; esac
here=$(cd "$(dirname "$0")" && pwd -P)
mkdir -p "$output/modules" "$output/tmp"
xcrun --sdk iphonesimulator swiftc -module-cache-path "$output/modules" -parse-as-library \
    -sdk "$(xcrun --sdk iphonesimulator --show-sdk-path)" -target arm64-apple-ios17.0-simulator \
    "$here/../MobileSave.swift" "$here/MobileSaveTest.swift" -o "$output/MobileSaveTest"
SIMCTL_CHILD_TMPDIR="$output/tmp" xcrun simctl --set "$setdir" spawn "$device" "$output/MobileSaveTest"
