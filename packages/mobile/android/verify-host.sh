#!/bin/bash
set -euo pipefail
project=$(cd "$(dirname "$0")" && pwd -P)
output="$project/build/host-policy"
mkdir -p "$output/classes" "$output/work"
javac -d "$output/classes" "$project/src/org/readmd/mobile/ReaderPolicy.java" \
    "$project/src/org/readmd/mobile/ImportStore.java" "$project/src/org/readmd/mobile/ExportStore.java" \
    "$project/src/org/readmd/mobile/OriginRegistry.java" \
    "$project/src/org/readmd/mobile/DirectoryImport.java" \
    "$project/src/org/readmd/mobile/DocumentPickerState.java" \
    "$project/test/HostPolicyCheck.java" "$project/test/ExportStoreCheck.java" "$project/test/OriginRegistryCheck.java" \
    "$project/test/DirectoryImportCheck.java" "$project/test/DocumentPickerStateCheck.java"
java -cp "$output/classes" org.readmd.mobile.HostPolicyCheck "$output/work"
java -cp "$output/classes" org.readmd.mobile.ExportStoreCheck "$output/work"
java -cp "$output/classes" org.readmd.mobile.OriginRegistryCheck "$output/work"
java -cp "$output/classes" org.readmd.mobile.DirectoryImportCheck "$output/work"
java -cp "$output/classes" org.readmd.mobile.DocumentPickerStateCheck
node "$project/test/AndroidDocumentTreeCheck.mjs"
node "$project/test/IdentityDescriptorCheck.mjs"
node "$project/test/ExportBridgeCheck.mjs"
