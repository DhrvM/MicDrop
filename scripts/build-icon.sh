#!/bin/sh
# Rasterize the editable SVG at each macOS icon size with the system SVG reader.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
output=${1:-"$root/target/MicDrop.icns"}
mkdir -p "$(dirname -- "$output")"
work=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-icon.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/MicDrop.iconset"
clang -fobjc-arc -framework AppKit "$root/scripts/render-icon.m" -o "$work/render"
"$work/render" "$root/design/brand/micdrop-app-icon.svg" "$work/MicDrop.iconset"
iconutil -c icns "$work/MicDrop.iconset" -o "$output"
