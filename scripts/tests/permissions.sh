#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-permissions-test.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
    "$root/crates/platform/tests/permissions.m" "$root/crates/platform/native/notch/WaveformView.m" -o "$scratch/permissions" \
    -framework AppKit -framework Foundation -framework ApplicationServices \
    -framework AVFoundation -framework Security -framework Carbon \
    -framework ScreenCaptureKit -framework CoreMedia -framework AudioToolbox
"$scratch/permissions"
