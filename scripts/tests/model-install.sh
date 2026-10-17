#!/bin/bash
# Offline integrity and activation fixtures for the model installer.
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
tmp="$(mktemp -d /private/tmp/micdrop-model-install.XXXXXX)"
trap 'rm -rf -- "$tmp"' EXIT

fixture="$tmp/fixture"
model=sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8
mkdir -p "$fixture/$model"
printf 'tokens\n' > "$fixture/$model/tokens.txt"
printf 'weights\n' > "$fixture/$model/model.onnx"
printf 'encoder\n' > "$fixture/$model/encoder.int8.onnx"
printf 'decoder\n' > "$fixture/$model/decoder.int8.onnx"
printf 'joiner\n' > "$fixture/$model/joiner.int8.onnx"
COPYFILE_DISABLE=1 tar -cjf "$tmp/model.tar.bz2" -C "$fixture" "$model"
model_hash="$(shasum -a 256 "$tmp/model.tar.bz2" | awk '{print $1}')"

run_model() {
  MICDROP_MODEL_TEST_MODE=1 \
  MICDROP_MODEL_TEST_CHECKSUM="$model_hash" \
  MICDROP_MODEL_TEST_ARCHIVE="$tmp/model.tar.bz2" \
  "$root/scripts/download-models.sh" parakeet "$tmp/models"
}

run_model >/dev/null
test -f "$tmp/models/$model/.micdrop-manifest"
mv "$tmp/model.tar.bz2" "$tmp/model.tar.bz2.saved"
run_model >/dev/null
mv "$tmp/model.tar.bz2.saved" "$tmp/model.tar.bz2"
printf corrupt >> "$tmp/models/$model/model.onnx"
run_model >/dev/null
test "$(cat "$tmp/models/$model/model.onnx")" = weights
mkdir -p "$tmp/fakebin"

cat > "$tmp/fakebin/cp" <<'SH'
#!/bin/sh
/bin/sleep 10
exec /bin/cp "$@"
SH
chmod +x "$tmp/fakebin/cp"
printf changed >> "$tmp/models/$model/model.onnx"
(PATH="$tmp/fakebin:$PATH" run_model >/dev/null 2>&1) &
installer_pid=$!
for _ in $(seq 1 50); do
  test -d "$tmp/models/.micdrop-model.lock" && break
  /bin/sleep 0.02
done
test -d "$tmp/models/.micdrop-model.lock"
kill -INT "$installer_pid"
wait "$installer_pid" || true
test ! -e "$tmp/models/.micdrop-model.lock"
rm -f "$tmp/fakebin/cp"

whisper_fixture="$tmp/whisper-fixture"
whisper_model=sherpa-onnx-whisper-turbo
mkdir -p "$whisper_fixture/$whisper_model"
printf encoder > "$whisper_fixture/$whisper_model/foo.encoder.onnx"
printf decoder > "$whisper_fixture/$whisper_model/foo.decoder.onnx"
printf tokens > "$whisper_fixture/$whisper_model/foo.tokens.txt"
COPYFILE_DISABLE=1 tar -cjf "$tmp/whisper.tar.bz2" -C "$whisper_fixture" "$whisper_model"
whisper_hash="$(shasum -a 256 "$tmp/whisper.tar.bz2" | awk '{print $1}')"
MICDROP_MODEL_TEST_MODE=1 MICDROP_MODEL_TEST_CHECKSUM="$whisper_hash" \
  MICDROP_MODEL_TEST_ARCHIVE="$tmp/whisper.tar.bz2" \
  "$root/scripts/download-models.sh" whisper "$tmp/whisper-models" >/dev/null
test -f "$tmp/whisper-models/$whisper_model/.micdrop-manifest"

# A second installer uses a stable sibling lock because its destination itself
# is moved to a recoverable backup during activation.
dia_fixture="$tmp/dia-fixture"
dia_model=sherpa-onnx-pyannote-segmentation-3-0
mkdir -p "$dia_fixture/$dia_model"
printf segmentation > "$dia_fixture/$dia_model/model.onnx"
COPYFILE_DISABLE=1 tar -cjf "$tmp/segmentation.tar.bz2" -C "$dia_fixture" "$dia_model"
printf embedding > "$tmp/embedding.onnx"
seg_hash="$(shasum -a 256 "$tmp/segmentation.tar.bz2" | awk '{print $1}')"
embedding_hash="$(shasum -a 256 "$tmp/embedding.onnx" | awk '{print $1}')"
run_diarization() {
  MICDROP_MODEL_TEST_MODE=1 \
  MICDROP_MODEL_TEST_SEG_CHECKSUM="$seg_hash" \
  MICDROP_MODEL_TEST_EMBEDDING_CHECKSUM="$embedding_hash" \
  MICDROP_MODEL_TEST_SEG_ARCHIVE="$tmp/segmentation.tar.bz2" \
  MICDROP_MODEL_TEST_EMBEDDING_ARCHIVE="$tmp/embedding.onnx" \
  "$root/scripts/download-diarization-models.sh" "$tmp/diarization"
}
run_diarization >/dev/null
test -f "$tmp/diarization/.micdrop-manifest"
mv "$tmp/segmentation.tar.bz2" "$tmp/segmentation.tar.bz2.saved"
mv "$tmp/embedding.onnx" "$tmp/embedding.onnx.saved"
run_diarization >/dev/null
mv "$tmp/segmentation.tar.bz2.saved" "$tmp/segmentation.tar.bz2"
mv "$tmp/embedding.onnx.saved" "$tmp/embedding.onnx"
printf corrupt >> "$tmp/diarization/embedding.onnx"
run_diarization >/dev/null
grep -q '^embedding$' "$tmp/diarization/embedding.onnx"
test ! -e "$tmp/.diarization.lock"

python3 - "$tmp/unsafe.tar.bz2" <<'PY'
import io, sys, tarfile
with tarfile.open(sys.argv[1], "w:bz2") as archive:
    data = b"escape"
    item = tarfile.TarInfo("../escape")
    item.size = len(data)
    archive.addfile(item, io.BytesIO(data))
PY
unsafe_hash="$(shasum -a 256 "$tmp/unsafe.tar.bz2" | awk '{print $1}')"
if MICDROP_MODEL_TEST_MODE=1 MICDROP_MODEL_TEST_CHECKSUM="$unsafe_hash" MICDROP_MODEL_TEST_ARCHIVE="$tmp/unsafe.tar.bz2" \
  "$root/scripts/download-models.sh" parakeet "$tmp/unsafe" >/dev/null 2>&1; then
  printf 'unsafe archive was accepted\n' >&2
  exit 1
fi
test ! -e "$tmp/unsafe/$model"

mkdir -p "$tmp/fakebin"
cat > "$tmp/fakebin/mv" <<'SH'
#!/bin/sh
source=
destination=
for arg in "$@"; do
  case "$arg" in
    --) ;;
    *.stage.*) source="$arg" ;;
    *) if [ -n "$source" ]; then destination="$arg"; fi ;;
  esac
done
case "$source:$destination" in
  *.stage.*:*/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8) exit 1 ;;
esac
exec /bin/mv "$@"
SH
chmod +x "$tmp/fakebin/mv"
printf corrupt-again >> "$tmp/models/$model/model.onnx"
if PATH="$tmp/fakebin:$PATH" run_model >/dev/null 2>&1; then
  printf 'staging failure was accepted\n' >&2
  exit 1
fi
grep -q '^weights$' "$tmp/models/$model/model.onnx"
grep -q '^corrupt-again$' "$tmp/models/$model/model.onnx"

printf 'model installer fixtures passed\n'
