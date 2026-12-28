#!/bin/sh
# Build a native bundle with stable local signing when configured. No credential is copied into it.
set -eu
repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo_root"
if [ -x "$repo_root/.toolchain/cargo/bin/cargo" ]; then
    export CARGO_HOME="$repo_root/.toolchain/cargo"
    export RUSTUP_HOME="$repo_root/.toolchain/rustup"
    export PATH="$CARGO_HOME/bin:$PATH"
fi
bundle="$repo_root/dist/MicDrop.app"
if [ "${MICDROP_SIGNING_IDENTITY+x}" = x ]; then
    signing_identity=$MICDROP_SIGNING_IDENTITY
else
    signing_identity=$(security find-identity -v -p codesigning | awk '/"MicDrop Local Development"/ {print $2; exit}')
    if [ -z "$signing_identity" ]; then
        signing_identity=-
    fi
fi
# Do not silently replace a stable identity with a new ad-hoc identity.
if [ "$signing_identity" = - ] && [ -d "$bundle" ] && codesign -dv "$bundle" 2>&1 | grep -q '^Authority='; then
    printf 'Refusing to replace the signed app with an ad-hoc build. Restore its signing identity or set MICDROP_SIGNING_IDENTITY.\n' >&2
    exit 1
fi
if ps -axo comm= | grep -Fxq "$bundle/Contents/MacOS/micdrop"; then
    printf 'Quit the running MicDrop app before rebuilding its bundle, then relaunch after the build.\n' >&2
    exit 1
fi
./scripts/cargo.sh build --release --bin micdrop
mkdir -p "$repo_root/dist"
staging_root=$(mktemp -d "$repo_root/dist/.micdrop-build.XXXXXX")
cleanup() { rm -rf -- "$staging_root"; }
trap cleanup EXIT
trap 'exit 130' INT TERM
staged="$staging_root/MicDrop.app"
mkdir -p "$staged/Contents/MacOS" "$staged/Contents/Resources"
cp "$repo_root/target/release/micdrop" "$staged/Contents/MacOS/micdrop"
cp docs/metal-licenses.txt docs/third-party.md "$staged/Contents/Resources/"
cp "$repo_root/resources/Info.plist" "$staged/Contents/Info.plist"
if [ "${MICDROP_SKIP_ICON:-0}" = 1 ]; then
    printf 'Skipping icon rasterization for this build.\n' >&2
else
    "$repo_root/scripts/build-icon.sh" "$staged/Contents/Resources/MicDrop.icns"
fi
printf 'APPL????' > "$staged/Contents/PkgInfo"
codesign --force --deep --sign "$signing_identity" "$staged"
codesign --verify --deep --strict --verbose=2 "$staged"
plutil -lint "$staged/Contents/Info.plist"
# The user may have launched the app while compilation was in progress.
if ps -axo comm= | grep -Fxq "$bundle/Contents/MacOS/micdrop"; then
    printf 'MicDrop was launched during the build. Quit it and rerun before replacing the bundle.\n' >&2
    exit 1
fi
# Keep the old app intact if compilation, signing or verification fails.
previous="$repo_root/dist/.MicDrop.previous.app"
if [ -e "$previous" ]; then
    printf 'A previous bundle backup exists at %s; inspect it before retrying.\n' "$previous" >&2
    exit 1
fi
if [ -d "$bundle" ]; then mv "$bundle" "$previous"; fi
if ! mv "$staged" "$bundle"; then
    if [ -d "$previous" ]; then mv "$previous" "$bundle"; fi
    exit 1
fi
if [ -d "$previous" ]; then rm -rf -- "$previous"; fi
if [ "$signing_identity" = - ]; then
    printf 'Warning: ad-hoc rebuilds change the app identity and can invalidate Accessibility grants.\n'
    printf 'For stable local identity, explicitly install it once with scripts/setup-local-signing.sh --install, then rebuild.\n'
fi
printf 'Built %s\n' "$bundle"
printf 'Launch: open "%s"\n' "$bundle"
