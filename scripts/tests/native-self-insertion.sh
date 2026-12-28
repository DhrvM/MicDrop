#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-native-self-insertion.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
    "$root/crates/platform/tests/native_self_insertion.m" -o "$scratch/native-self-insertion" \
    -framework AppKit -framework Foundation -framework ApplicationServices \
    -framework AVFoundation -framework Security -framework Carbon \
    -framework ScreenCaptureKit -framework CoreMedia -framework AudioToolbox
"$scratch/native-self-insertion"
