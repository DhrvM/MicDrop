#!/bin/bash
# Build a self-contained Apple Silicon DMG for a public GitHub release.
set -euo pipefail
repo_root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$repo_root"
: "${MICDROP_VERSION:=0.1.0}"
model_dir="${MICDROP_MODEL_DIR:-$repo_root/models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8}"
[[ -d "$model_dir" ]] || { printf 'Missing model directory: %s\nRun scripts/download-models.sh parakeet first.\n' "$model_dir" >&2; exit 1; }
MICDROP_SIGNING_IDENTITY="${MICDROP_SIGNING_IDENTITY:--}" ./scripts/bundle.sh
app="$repo_root/dist/MicDrop.app"
resource_model="$app/Contents/Resources/MicDropModel"
rm -rf -- "$resource_model"
cp -R "$model_dir" "$resource_model"
plutil -replace CFBundleShortVersionString -string "$MICDROP_VERSION" "$app/Contents/Info.plist"
plutil -replace CFBundleVersion -string "${GITHUB_RUN_NUMBER:-1}" "$app/Contents/Info.plist"
codesign --force --deep --sign "${MICDROP_SIGNING_IDENTITY:--}" "$app"
codesign --verify --deep --strict "$app"
work="$(mktemp -d "$repo_root/dist/.release.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT
image="$work/image"
mkdir -p "$image"
cp -R "$app" "$image/MicDrop.app"
ln -s /Applications "$image/Applications"
cp LICENSE "$image/LICENSE.txt"
cat > "$image/Getting Started.txt" <<EOF
MicDrop ${MICDROP_VERSION}

1. Drag MicDrop.app to Applications.
2. Open it from Applications.
3. Grant Microphone and Accessibility permissions when macOS asks.
4. Choose Key > Set OpenAI API key for optional text cleanup.
5. Hold Control-Option-Space while speaking, then release to insert text.

Speech recognition runs locally. Optional cleanup sends draft text, not audio.
This release is ad-hoc signed, so macOS may show an unidentified developer
warning. Verify the checksum and choose Open Anyway in Privacy & Security.
EOF
name="MicDrop-${MICDROP_VERSION}-macos-arm64.dmg"
output="$repo_root/dist/$name"
rm -f -- "$output" "$output.sha256"
hdiutil create -quiet -fs HFS+ -format UDZO -volname "MicDrop ${MICDROP_VERSION}" -srcfolder "$image" "$output"
hdiutil verify "$output"
(cd "$repo_root/dist" && shasum -a 256 "$name" > "$name.sha256")
printf 'Built %s\n' "$output"
