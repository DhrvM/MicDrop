#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
allow_unavailable=0
case "${1:-}" in
    --allow-unavailable) allow_unavailable=1 ;;
    ""|--help)
        if [ "${1:-}" = "--help" ]; then
            cat <<'EOF'
Usage: scripts/tests/composer-cross-process.sh [--allow-unavailable]

Builds a disposable AppKit peer app and launches it as a child process to
exercise composer paste routing with a private named pasteboard. Requires
macOS and existing Accessibility trust; it never requests a permission prompt.
EOF
            exit 0
        fi
        ;;
    *) echo "Unknown argument: $1" >&2; exit 2 ;;
esac

unavailable() {
    echo "UNAVAILABLE: $1" >&2
    if [ "$allow_unavailable" -eq 1 ]; then exit 0; fi
    echo "Pass --allow-unavailable to accept this platform skip." >&2
    exit 1
}

if [ "$(uname -s)" != "Darwin" ]; then unavailable "native cross-process composer test requires macOS"; fi

scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-composer-cross-process.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT HUP INT TERM
app="$scratch/ComposerPeer.app"
mkdir -p "$app/Contents/MacOS"
cat > "$app/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>composer-peer</string>
<key>CFBundleIdentifier</key><string>com.bombaylabs.micdrop.test.composerpeer</string>
<key>CFBundleName</key><string>MicDrop Composer Peer</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><false/>
</dict></plist>
EOF

clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
    "$root/crates/platform/tests/composer_peer.m" -o "$app/Contents/MacOS/composer-peer" \
    -framework AppKit -framework Foundation
clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
    "$root/crates/platform/tests/composer_cross_process.m" -o "$scratch/composer-cross-process" \
    -framework AppKit -framework Foundation -framework ApplicationServices -framework AVFoundation \
    -framework Security -framework Carbon -framework ScreenCaptureKit -framework CoreMedia \
    -framework AudioToolbox
codesign --force --deep --sign - "$app"

"$scratch/composer-cross-process" "$scratch"
