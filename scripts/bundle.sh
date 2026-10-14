#!/bin/sh
# Build a native, locally ad-hoc-signed bundle. No credential is copied into it.
set -eu
repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo_root"
if [ -x "$repo_root/.toolchain/cargo/bin/cargo" ]; then
    export CARGO_HOME="$repo_root/.toolchain/cargo"
    export RUSTUP_HOME="$repo_root/.toolchain/rustup"
    export PATH="$CARGO_HOME/bin:$PATH"
fi
cargo build --release --bin micdrop
bundle="$repo_root/dist/MicDrop.app"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp "$repo_root/target/release/micdrop" "$bundle/Contents/MacOS/micdrop"
cp "$repo_root/resources/Info.plist" "$bundle/Contents/Info.plist"
printf 'APPL????' > "$bundle/Contents/PkgInfo"
if [ "${MICDROP_SIGNING_IDENTITY+x}" = x ]; then
    signing_identity=$MICDROP_SIGNING_IDENTITY
else
    signing_identity=-
fi
codesign --force --deep --sign "$signing_identity" "$bundle"
codesign --verify --deep --strict --verbose=2 "$bundle"
plutil -lint "$bundle/Contents/Info.plist"
if [ "$signing_identity" = - ]; then
    printf 'Warning: this ad-hoc rebuild may require renewing Accessibility for %s\n' "$bundle"
fi
printf 'Built %s\n' "$bundle"
printf 'Launch: open "%s"\n' "$bundle"
