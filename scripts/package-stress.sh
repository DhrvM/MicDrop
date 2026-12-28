#!/bin/bash
# Build a standalone local test app without replacing the regular signed app.
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/cargo.sh build --release --offline --bin micdrop
mkdir -p dist
work=$(mktemp -d "$PWD/dist/.stress.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
root="$work/image"
app="$root/MicDrop Stress.app"
resources="$app/Contents/Resources"
model=models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8
mkdir -p "$app/Contents/MacOS" "$resources/MicDropStress"
cp target/release/micdrop "$app/Contents/MacOS/micdrop"
cp resources/Info.plist "$app/Contents/"
plist="$app/Contents/Info.plist"
plutil -replace CFBundleIdentifier -string com.bombaylabs.micdrop.stress "$plist"
for key in CFBundleName CFBundleDisplayName; do
    plutil -replace "$key" -string 'MicDrop Stress' "$plist"
done
version=$(plutil -extract CFBundleShortVersionString raw "$plist")
plutil -lint "$plist"
scripts/build-icon.sh "$resources/MicDrop.icns"
if [[ -f models/parakeet-metal/parakeet.gguf ]]; then
    metal_dir=$(scripts/download-metal.sh)
    cp "$metal_dir/parakeet.gguf" "$resources/MicDropStress/"
else
    for file in encoder.int8.onnx decoder.int8.onnx joiner.int8.onnx tokens.txt bpe.vocab; do
        cp "$model/$file" "$resources/MicDropStress/"
    done
fi
cp LICENSE docs/third-party.md docs/metal-licenses.txt "$resources/"
cp docs/stress-test.txt "$root/Start Here.txt"
ln -s /Applications "$root/Applications"
identity=${MICDROP_SIGNING_IDENTITY:-"MicDrop Local Development"}
codesign --force --sign "$identity" "$app"
codesign --verify --deep --strict --verbose=2 "$app"
bin="$app/Contents/MacOS/micdrop"
"$bin" config path | grep -F '/MicDrop Stress/config.toml'
"$bin" --config "$work/smoke.toml" config show | grep -F '/Contents/Resources/MicDropStress'
"$bin" --config "$work/smoke.toml" benchmark "$model/test_wavs/en.wav" --iterations 5 | tee "$work/smoke.json"
grep -Fiq 'ask not what your country can do for you' "$work/smoke.json"
if [[ -f "$resources/MicDropStress/parakeet.gguf" ]]; then
    grep -q '"device": "MTL' "$work/smoke.json"
    version="$version-metal"
fi
name="MicDrop-Stress-$version-arm64.dmg"
if [[ "$identity" == "-" ]]; then name="MicDrop-Stress-$version-arm64-adhoc.dmg"; fi
hdiutil create -quiet -fs HFS+ -format UDZO -volname 'MicDrop Stress' -srcfolder "$root" "$work/$name"
hdiutil verify "$work/$name"
mv "$work/$name" dist/
(cd dist && shasum -a 256 "$name" > "$name.sha256" && shasum -a 256 -c "$name.sha256")
