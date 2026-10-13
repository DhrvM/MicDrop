#!/bin/bash
# Usage: download-diarization-models.sh [MODEL_DIR]
set -euo pipefail
script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
destination="${1:-${script_dir}/../models/diarization}"
mkdir -p "$destination"
destination="$(cd "$destination" && pwd)"
scratch="$(mktemp -d "$destination/.micdrop-diarization.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT
if [[ ! -f "$destination/sherpa-onnx-pyannote-segmentation-3-0/model.onnx" ]]; then
  curl --fail --location --retry 3 \
    'https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-segmentation-models/sherpa-onnx-pyannote-segmentation-3-0.tar.bz2' \
    --output "$scratch/segmentation.tar.bz2"
  printf '%s  %s\n' '24615ee884c897d9d2ba09bb4d30da6bb1b15e685065962db5b02e76e4996488' "$scratch/segmentation.tar.bz2" | shasum -a 256 --check >&2
  tar -xjf "$scratch/segmentation.tar.bz2" -C "$scratch"
  if [[ -d "$destination/sherpa-onnx-pyannote-segmentation-3-0" ]]; then
    printf 'Existing incomplete segmentation directory; move it aside before retrying.\n' >&2
    exit 1
  fi
  mv "$scratch/sherpa-onnx-pyannote-segmentation-3-0" "$destination/"
fi
if [[ ! -f "$destination/embedding.onnx" ]]; then
  curl --fail --location --retry 3 \
    'https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_eres2net_base_sv_zh-cn_3dspeaker_16k.onnx' \
    --output "$scratch/embedding.onnx"
  printf '%s  %s\n' '1a331345f04805badbb495c775a6ddffcdd1a732567d5ec8b3d5749e3c7a5e4b' "$scratch/embedding.onnx" | shasum -a 256 --check >&2
  mv "$scratch/embedding.onnx" "$destination/embedding.onnx"
fi
printf '%s\n' "$destination"
