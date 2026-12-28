#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-insertion-context.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
    "$root/crates/platform/tests/insertion_context.m" -o "$scratch/insertion-context" \
    -framework Foundation
"$scratch/insertion-context"
