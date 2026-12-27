#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-panel-test.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
    "$root/crates/platform/tests/panel_state.m" "$root/crates/platform/native/notch/WaveformView.m" -o "$scratch/panel-state" \
    -framework AppKit -framework Foundation -framework ApplicationServices \
    -framework AVFoundation -framework Security -framework Carbon \
    -framework ScreenCaptureKit -framework CoreMedia -framework AudioToolbox
"$scratch/panel-state"
