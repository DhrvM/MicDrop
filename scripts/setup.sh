#!/bin/sh
# Build locally, fetch the verified model, and configure this checkout.
set -eu
micdrop_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$micdrop_root"
./scripts/download-models.sh parakeet
./scripts/bundle.sh
binary="$micdrop_root/dist/MicDrop.app/Contents/MacOS/micdrop"
config_path=$("$binary" config path)
if [ ! -f "$config_path" ]; then
    "$binary" --model-dir "$micdrop_root/models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8" config init
fi
if [ ! -f "$micdrop_root/.env" ]; then
    cp "$micdrop_root/.env.example" "$micdrop_root/.env"
fi
printf 'Ready. Launch: open "%s/dist/MicDrop.app"\n' "$micdrop_root"
printf 'Configure cleanup key: "%s" key set\n' "$binary"
