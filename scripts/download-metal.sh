#!/bin/bash
# Pin the model conversion. Never overwrite a file mapped by a running app.
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-v3}" in
  v3)
    dir="$PWD/models/parakeet-metal"
    name=parakeet-tdt-0.6b-v3
    quant=Q4_K_M
    sha=b68557be1e3c40207fd7c4bd9d63f1d3316b963f15325bfb0cc16a8bb0ffd181
    revision=d8d8c32cb2017c57e5307767343e97870f8a7f53
    ;;
  english)
    dir="$PWD/models/parakeet-metal-english"
    name=parakeet-unified-en-0.6b
    quant=Q8_0
    sha=4b50b6dd862bf6e346929aaf4f5eaacec003bfa3f56462d6c874b41ef2f38795
    revision=7e948f21b7bdbac698d3318db9d350f1096f3b6c
    ;;
  *) echo "Usage: $0 [v3|english]" >&2; exit 2 ;;
esac
mkdir -p "$dir"
file="$dir/parakeet.gguf"
verify() { [[ -f "$1" ]] && [[ "$(shasum -a 256 "$1" | awk '{print $1}')" == "$sha" ]]; }
if ! verify "$file"; then
    tmp=$(mktemp "$dir/.download.XXXXXX")
    trap 'rm -f -- "$tmp"' EXIT
    curl --fail --location --retry 3 --output "$tmp" \
        "https://huggingface.co/handy-computer/$name-gguf/resolve/$revision/$name-$quant.gguf"
    verify "$tmp" || { echo "Invalid Parakeet GGUF checksum" >&2; exit 1; }
    mv -f "$tmp" "$file"
fi
printf '%s\n' "$dir"
