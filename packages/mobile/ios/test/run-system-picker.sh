#!/bin/sh
set -eu
setdir=${1:?Pass the dedicated simulator device-set path}
device=${2:?Pass the dedicated simulator UDID}
output=${3:?Pass an absolute test output directory}
: "${READMD_RUST_LIBRARY:?Pass the already built iOS simulator Rust static library}"
case "$output" in /*) ;; *) echo 'Test output directory must be absolute' >&2; exit 2;; esac
here=$(cd "$(dirname "$0")" && pwd -P)
python3 "$here/build-system-picker-project.py" "$output"
xcodebuild -project "$output/SystemPickerQA.xcodeproj" -scheme SystemPickerQA \
  "-DVTSimulatorSetLocation=$setdir" -destination "platform=iOS Simulator,id=$device" \
  -derivedDataPath "$output/derived" -resultBundlePath "$output/Results.xcresult" \
  -parallel-testing-enabled NO -maximum-concurrent-test-simulator-destinations 1 \
  -test-timeouts-enabled YES -maximum-test-execution-time-allowance 90 \
  ${PICKER_ONLY_TEST:+-only-testing:$PICKER_ONLY_TEST} \
  "READMD_RUST_LIBRARY=$READMD_RUST_LIBRARY" CODE_SIGNING_ALLOWED=NO test
