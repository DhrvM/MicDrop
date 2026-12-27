#!/bin/sh
# Run in a logged-in macOS desktop session. Opens the simulated preview briefly.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-preview.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
    "$root/crates/platform/tests/notch_preview.m" \
    "$root/crates/platform/native/notch/WaveformView.m" \
    -framework AppKit -framework Carbon -framework AVFoundation -framework ApplicationServices -o "$scratch/preview"
"$scratch/preview" 1
"$scratch/preview" 2
echo 'AppKit notch and no-notch previews passed'
