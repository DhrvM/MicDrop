#!/bin/bash
# Build a self-contained Apple Silicon DMG for a public GitHub release.
set -euo pipefail
repo_root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$repo_root"
: "${MICDROP_VERSION:=$(plutil -extract CFBundleShortVersionString raw resources/Info.plist)}"
model_dir="${MICDROP_MODEL_DIR:-$repo_root/models/parakeet-metal}"
[[ -d "$model_dir" ]] || { printf 'Missing model directory: %s\nRun scripts/download-metal.sh first.\n' "$model_dir" >&2; exit 1; }
./scripts/cargo.sh build --locked --release --bin micdrop
mkdir -p "$repo_root/dist"
work="$(mktemp -d "$repo_root/dist/.release.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT
image="$work/image"
mkdir -p "$image/MicDrop.app/Contents/MacOS" "$image/MicDrop.app/Contents/Resources/MicDropModel"
app="$image/MicDrop.app"
cp target/release/micdrop "$app/Contents/MacOS/micdrop"
cp resources/Info.plist "$app/Contents/Info.plist"
./scripts/build-icon.sh "$app/Contents/Resources/MicDrop.icns"
if [[ -f "$model_dir/parakeet.gguf" ]]; then
    cp "$model_dir/parakeet.gguf" "$app/Contents/Resources/MicDropModel/"
else
    cp -R "$model_dir"/. "$app/Contents/Resources/MicDropModel/"
fi
cp docs/metal-licenses.txt docs/third-party.md "$app/Contents/Resources/"
printf 'APPL????' > "$app/Contents/PkgInfo"
plutil -replace CFBundleShortVersionString -string "$MICDROP_VERSION" "$app/Contents/Info.plist"
codesign --force --deep --sign "${MICDROP_SIGNING_IDENTITY:--}" "$app"
codesign --verify --deep --strict "$app"
ln -s /Applications "$image/Applications"
cp LICENSE "$image/LICENSE.txt"
cat > "$image/Getting Started.txt" <<EOF
MicDrop ${MICDROP_VERSION}

1. Drag MicDrop.app to Applications.
2. Open it from Applications.
3. Grant Microphone and Accessibility permissions when macOS asks.
4. Hold Control-Option-Space while speaking, then release to insert text.

Speech recognition and text formatting run locally.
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
