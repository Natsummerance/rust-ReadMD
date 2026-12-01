#!/bin/bash
set -euo pipefail
project=$(cd "$(dirname "$0")" && pwd -P)
output="$project/build/host-policy"
mkdir -p "$output/classes" "$output/work"
javac -d "$output/classes" "$project/src/org/readmd/mobile/ReaderPolicy.java" \
    "$project/src/org/readmd/mobile/ImportStore.java" "$project/test/HostPolicyCheck.java"
java -cp "$output/classes" org.readmd.mobile.HostPolicyCheck "$output/work"
