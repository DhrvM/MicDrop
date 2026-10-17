#!/bin/bash
# Usage: download-diarization-models.sh [MODEL_DIR]
set -euo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
destination="${1:-${script_dir}/../models/diarization}"
mkdir -p "$destination"
destination="$(cd "$destination" && pwd)"
manifest="$destination/.micdrop-manifest"
lock="$(dirname "$destination")/.$(basename "$destination").lock"
stage=""
scratch=""
lock_held=0
seg_checksum="24615ee884c897d9d2ba09bb4d30da6bb1b15e685065962db5b02e76e4996488"
embedding_checksum="1a331345f04805badbb495c775a6ddffcdd1a732567d5ec8b3d5749e3c7a5e4b"
seg_model="sherpa-onnx-pyannote-segmentation-3-0"
if [[ "${MICDROP_MODEL_TEST_MODE:-0}" == 1 ]]; then
  seg_checksum="${MICDROP_MODEL_TEST_SEG_CHECKSUM:?MICDROP_MODEL_TEST_SEG_CHECKSUM is required in test mode}"
  embedding_checksum="${MICDROP_MODEL_TEST_EMBEDDING_CHECKSUM:?MICDROP_MODEL_TEST_EMBEDDING_CHECKSUM is required in test mode}"
fi

cleanup() {
  if [[ -n "$stage" && -e "$stage" ]]; then rm -rf -- "$stage"; fi
  if [[ -n "$scratch" && -e "$scratch" ]]; then rm -rf -- "$scratch"; fi
  if [[ "$lock_held" == 1 ]]; then rmdir -- "$lock" 2>/dev/null || true; fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM
if ! mkdir -- "$lock" 2>/dev/null; then
  printf 'Another diarization installation is already running under %s\n' "$destination" >&2
  exit 1
fi
lock_held=1

hash_file() { shasum -a 256 -- "$1" | awk '{print $1}'; }
write_manifest() {
  local root="$1" output="$2" count=0 file rel digest
  printf 'archive_sha256\tsegmentation=%s\tembedding=%s\n' "$seg_checksum" "$embedding_checksum" > "$output"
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
  IFS=$'\t' read -r kind expected rel < "$root/.micdrop-manifest"
  [[ "$kind" == archive_sha256 && "$expected" == "segmentation=$seg_checksum" && "$rel" == "embedding=$embedding_checksum" ]] || return 1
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
  local archive="$1" root="$2"
  command -v python3 >/dev/null 2>&1 || { printf 'python3 is required for safe archive validation\n' >&2; return 1; }
  python3 - "$archive" "$root" <<'PY'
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
  local previous=""
  # Directory replacement is a two-rename sequence. A crash between moves can
  # leave the target absent; the named sibling backup makes that state recoverable.
  previous="$(dirname "$destination")/.$(basename "$destination").previous.$$.${RANDOM}"
  mv -- "$destination" "$previous"
  if ! mv -- "$stage" "$destination"; then
    mv -- "$previous" "$destination"
    return 1
  fi
  printf 'Installed verified diarization models at %s\n' "$destination" >&2
}

if manifest_valid "$destination"; then
  printf 'Verified diarization models already exist: %s\n' "$destination" >&2
  printf '%s\n' "$destination"
  exit 0
fi

scratch="$(mktemp -d "$(dirname "$destination")/.micdrop-diarization.XXXXXX")"
seg_archive="$scratch/segmentation.tar.bz2"
embedding_archive="$scratch/embedding.onnx"
stage="$(dirname "$destination")/.$(basename "$destination").stage.$$"
mkdir -- "$stage"
if [[ "${MICDROP_MODEL_TEST_MODE:-0}" == 1 ]]; then
  cp -- "${MICDROP_MODEL_TEST_SEG_ARCHIVE:?MICDROP_MODEL_TEST_SEG_ARCHIVE is required in test mode}" "$seg_archive"
else
  curl --fail --location --retry 3 \
    'https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-segmentation-models/sherpa-onnx-pyannote-segmentation-3-0.tar.bz2' \
    --output "$seg_archive"
fi
printf '%s  %s\n' "$seg_checksum" "$seg_archive" | shasum -a 256 --check >&2
validate_archive "$seg_archive" "$seg_model"
tar -xjf "$seg_archive" -C "$stage"
[[ -d "$stage/$seg_model" ]] || { printf 'Archive did not contain %s\n' "$seg_model" >&2; exit 1; }
[[ -f "$stage/$seg_model/model.onnx" ]] || { printf 'Archive is missing segmentation model.onnx\n' >&2; exit 1; }
if [[ "${MICDROP_MODEL_TEST_MODE:-0}" == 1 ]]; then
  cp -- "${MICDROP_MODEL_TEST_EMBEDDING_ARCHIVE:?MICDROP_MODEL_TEST_EMBEDDING_ARCHIVE is required in test mode}" "$embedding_archive"
else
  curl --fail --location --retry 3 \
    'https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_eres2net_base_sv_zh-cn_3dspeaker_16k.onnx' \
    --output "$embedding_archive"
fi
printf '%s  %s\n' "$embedding_checksum" "$embedding_archive" | shasum -a 256 --check >&2
cp -- "$embedding_archive" "$stage/embedding.onnx"
if find "$stage" \( -type l -o -type p -o -type s \) -print -quit | grep -q .; then
  printf 'Archive contains unsupported links or special files\n' >&2
  exit 1
fi
manifest_tmp="$stage/.micdrop-manifest.tmp"
write_manifest "$stage" "$manifest_tmp"
mv -- "$manifest_tmp" "$stage/.micdrop-manifest"
manifest_valid "$stage"
activate_stage
printf '%s\n' "$destination"
