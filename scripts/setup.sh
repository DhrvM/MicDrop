#!/bin/sh
# Build locally, fetch the verified model, and configure this checkout.
set -eu
micdrop_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$micdrop_root"
if [ "$(uname -m)" = arm64 ]; then
    model=$(./scripts/download-metal.sh)
else
    model=$(./scripts/download-models.sh parakeet)
fi
./scripts/bundle.sh
binary="$micdrop_root/dist/MicDrop.app/Contents/MacOS/micdrop"
config_path=$("$binary" config path)
if [ ! -f "$config_path" ]; then
    "$binary" --model-dir "$model" config init
fi
printf 'Ready. Launch: open "%s/dist/MicDrop.app"\n' "$micdrop_root"
printf 'Text cleanup runs locally with the configured cleanup level.\n'
