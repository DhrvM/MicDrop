#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-composer-transaction.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
    "$root/crates/platform/tests/composer_transaction.m" -o "$scratch/composer-transaction" \
    -framework AppKit -framework Foundation -framework ApplicationServices \
    -framework AVFoundation -framework Security -framework Carbon \
    -framework ScreenCaptureKit -framework CoreMedia -framework AudioToolbox
"$scratch/composer-transaction"
