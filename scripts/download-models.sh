#!/bin/bash
# Verified sherpa-onnx exports. Usage: download-models.sh [parakeet|whisper] [MODEL_PARENT_DIR]
set -euo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
model_parent="${2:-${script_dir}/../models}"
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
if [[ "${MICDROP_MODEL_TEST_MODE:-0}" == 1 ]]; then
  checksum="${MICDROP_MODEL_TEST_CHECKSUM:?MICDROP_MODEL_TEST_CHECKSUM is required in test mode}"
fi

mkdir -p "$model_parent"
model_parent="$(cd "$model_parent" && pwd)"
target="$model_parent/$model"
lock="$model_parent/.micdrop-model.lock"
stage=""
scratch=""
lock_held=0

cleanup() {
  if [[ -n "$stage" && -e "$stage" ]]; then rm -rf -- "$stage"; fi
  if [[ -n "$scratch" && -e "$scratch" ]]; then rm -rf -- "$scratch"; fi
  if [[ "$lock_held" == 1 ]]; then rmdir -- "$lock" 2>/dev/null || true; fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

if ! mkdir -- "$lock" 2>/dev/null; then
  printf 'Another model installation is already running under %s\n' "$model_parent" >&2
  exit 1
fi
lock_held=1

hash_file() { shasum -a 256 -- "$1" | awk '{print $1}'; }

write_manifest() {
  local root="$1" output="$2" count=0 file rel digest
  printf 'archive_sha256\t%s\n' "$checksum" > "$output"
  while IFS= read -r -d '' file; do
    rel="${file#./}"
    digest="$(hash_file "$root/$rel")"
    printf 'file_sha256\t%s\t%s\n' "$digest" "$rel" >> "$output"
    count=$((count + 1))
  done < <(cd "$root" && find . -type f ! -name '.micdrop-manifest*' -print0)
  printf 'file_count\t%s\n' "$count" >> "$output"
}

manifest_valid() {
  local root="$1" kind expected rel actual listed=0 count=0
  [[ -f "$root/.micdrop-manifest" ]] || return 1
  if find "$root" \( -type l -o -type p -o -type s \) -print -quit | grep -q .; then return 1; fi
  IFS=$'\t' read -r kind expected < "$root/.micdrop-manifest"
  [[ "$kind" == archive_sha256 && "$expected" == "$checksum" ]] || return 1
  while IFS=$'\t' read -r kind expected rel; do
    case "$kind" in
      file_sha256)
        [[ -n "$expected" && -n "$rel" && "$rel" != /* && "$rel" != *..* ]] || return 1
        [[ -f "$root/$rel" ]] || return 1
        actual="$(hash_file "$root/$rel")"
        [[ "$actual" == "$expected" ]] || return 1
        listed=$((listed + 1))
        ;;
      file_count) [[ "$expected" == "$listed" ]] || return 1; break ;;
      *) return 1 ;;
    esac
  done < <(tail -n +2 "$root/.micdrop-manifest")
  while IFS= read -r -d '' rel; do count=$((count + 1)); done < <(cd "$root" && find . -type f ! -name '.micdrop-manifest*' -print0)
  [[ "$count" == "$listed" ]]
}

validate_archive() {
  local archive="$1"
  command -v python3 >/dev/null 2>&1 || { printf 'python3 is required for safe archive validation\n' >&2; return 1; }
  python3 - "$archive" "$model" <<'PY'
import posixpath, sys, tarfile
archive, root = sys.argv[1:]
with tarfile.open(archive, "r:bz2") as stream:
    for member in stream.getmembers():
        name = member.name
        normalized = posixpath.normpath(name)
        if (not name or name.startswith("/") or normalized == ".." or normalized.startswith("../")
                or normalized != name.rstrip("/") or not (name == root or name.startswith(root + "/"))):
            raise SystemExit("unsafe archive path: " + name)
        if member.issym() or member.islnk() or not (member.isdir() or member.isreg()):
            raise SystemExit("unsupported archive entry: " + name)
PY
}

activate_stage() {
  local previous="" payload="$stage/$model"
  [[ -d "$payload" ]] || { printf 'Staging directory is missing %s\n' "$model" >&2; return 1; }
  # Directory replacement is a two-rename sequence. A crash between moves can
  # leave the target absent; the named sibling backup makes that state recoverable.
  if [[ -e "$target" ]]; then
    previous="$model_parent/.${model}.previous.$$.${RANDOM}"
    mv -- "$target" "$previous"
  fi
  if ! mv -- "$payload" "$target"; then
    if [[ -n "$previous" && -e "$previous" ]]; then mv -- "$previous" "$target"; fi
    return 1
  fi
  printf 'Installed verified model at %s\n' "$target" >&2
}

if [[ -d "$target" ]] && manifest_valid "$target"; then
  printf 'Verified model already exists: %s\n' "$target" >&2
  printf '%s\n' "$target"
  exit 0
fi

scratch="$(mktemp -d "$model_parent/.micdrop-model.XXXXXX")"
archive="$scratch/model.tar.bz2"
stage="$model_parent/.${model}.stage.$$"
mkdir -- "$stage"
url="https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/$model.tar.bz2"
if [[ "${MICDROP_MODEL_TEST_MODE:-0}" == 1 ]]; then
  cp -- "${MICDROP_MODEL_TEST_ARCHIVE:?MICDROP_MODEL_TEST_ARCHIVE is required in test mode}" "$archive"
else
  curl --fail --location --retry 3 "$url" --output "$archive"
fi
printf '%s  %s\n' "$checksum" "$archive" | shasum -a 256 --check >&2
validate_archive "$archive"
tar -xjf "$archive" -C "$stage"
[[ -d "$stage/$model" ]] || { printf 'Archive did not contain %s\n' "$model" >&2; exit 1; }
if find "$stage/$model" \( -type l -o -type p -o -type s \) -print -quit | grep -q .; then
  printf 'Archive contains unsupported links or special files\n' >&2
  exit 1
fi

require_file() { [[ -f "$1" ]] || { printf 'Verified archive is missing %s\n' "$2" >&2; exit 1; }; }
require_any() {
  local root="$1" label="$2" pattern path
  shift 2
  for pattern in "$@"; do
    while IFS= read -r -d '' path; do return 0; done < <(find "$root" -maxdepth 1 -type f -name "$pattern" -print0)
  done
  printf 'Verified archive is missing %s\n' "$label" >&2
  exit 1
}
if [[ "${1:-parakeet}" == parakeet ]]; then
  require_any "$stage/$model" encoder 'encoder.int8.onnx' 'encoder.onnx'
  require_any "$stage/$model" decoder 'decoder.int8.onnx' 'decoder.onnx'
  require_any "$stage/$model" joiner 'joiner.int8.onnx' 'joiner.onnx'
  require_file "$stage/$model/tokens.txt" tokens.txt
  awk '{ id=$NF; NF--; print $0, (id < 274 ? 0 : 274-id) }' \
    "$stage/$model/tokens.txt" > "$stage/$model/bpe.vocab"
else
  require_any "$stage/$model" 'Whisper encoder' '*encoder.int8.onnx' '*encoder.onnx'
  require_any "$stage/$model" 'Whisper decoder' '*decoder.int8.onnx' '*decoder.onnx'
  require_any "$stage/$model" 'Whisper tokens' '*tokens.txt'
fi
manifest_tmp="$stage/.micdrop-manifest.tmp"
write_manifest "$stage/$model" "$manifest_tmp"
mv -- "$manifest_tmp" "$stage/$model/.micdrop-manifest"
manifest_valid "$stage/$model"
activate_stage
printf '%s\n' "$target"
