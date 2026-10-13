#!/bin/bash
# Verified sherpa-onnx exports. Usage: download-models.sh [parakeet|whisper] [MODEL_PARENT_DIR]
set -euo pipefail
script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
destination="${2:-${script_dir}/../models}"
case "${1:-parakeet}" in
  parakeet)
    model="sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"
    checksum="5793d0fd397c5778d2cf2126994d58e9d56b1be7c04d13c7a15bb1b4eafb16bf"
    ;;
  whisper)
    model="sherpa-onnx-whisper-turbo"
    checksum="b11acbbcd660b44a8e0df33724feb5aaa709cf65668f2823d59f656312544f22"
    ;;
  *) printf 'Usage: %s [parakeet|whisper] [MODEL_PARENT_DIR]\n' "$0" >&2; exit 2 ;;
esac
mkdir -p "$destination"
destination="$(cd "$destination" && pwd)"
if [[ -d "$destination/$model" ]]; then
  printf 'Model directory already exists: %s\n' "$destination/$model" >&2
else
scratch="$(mktemp -d "$destination/.micdrop-model.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT
url="https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/$model.tar.bz2"
curl --fail --location --retry 3 "$url" --output "$scratch/model.tar.bz2"
printf '%s  %s\n' "$checksum" "$scratch/model.tar.bz2" | shasum -a 256 --check >&2
tar -xjf "$scratch/model.tar.bz2" -C "$scratch"
mv "$scratch/$model" "$destination/$model"
fi
# This pinned NVIDIA SentencePiece BPE vocabulary has 274 special tokens before
# the ranked merges. Reconstruct its token/negative-rank table for sherpa's BPE
# contextual decoder. The ASR symbol IDs stay those of the original tokens.txt.
if [[ "${1:-parakeet}" == parakeet && ! -f "$destination/$model/bpe.vocab" ]]; then
  awk '{ id=$NF; NF--; print $0, (id < 274 ? 0 : 274-id) }' \
    "$destination/$model/tokens.txt" > "$destination/$model/bpe.vocab.tmp"
  mv "$destination/$model/bpe.vocab.tmp" "$destination/$model/bpe.vocab"
fi
printf '%s\n' "$destination/$model"
