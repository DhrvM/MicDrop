#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
allow_unavailable=0
case "${1:-}" in
    --allow-unavailable) allow_unavailable=1 ;;
    ""|--help)
        if [ "${1:-}" = "--help" ]; then
            cat <<'EOF'
Usage: scripts/tests/web-composer.sh [--allow-unavailable]

Builds a disposable native macOS app and exercises a local inline WebKit
contenteditable. This uses WebKit execCommand("insertText"), not paste: WebKit's
public paste action reads the general pasteboard. The test never changes the
general clipboard or posts global keyboard events. On unsupported platforms,
skipping is an error unless --allow-unavailable is explicit.
EOF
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

if [ "$(uname -s)" != "Darwin" ]; then
    unavailable "native WebKit composer test requires macOS"
fi

scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-web-composer.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT HUP INT TERM
app="$scratch/WebComposerTest.app"
mkdir -p "$app/Contents/MacOS"
cat > "$app/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>web-composer</string>
<key>CFBundleIdentifier</key><string>local.bombaylabs.micdrop.web-composer-test</string>
<key>CFBundleName</key><string>MicDrop Web Composer Test</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><true/>
</dict></plist>
EOF
if ! clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
    "$root/crates/platform/tests/web-composer.m" -o "$app/Contents/MacOS/web-composer" \
    -framework AppKit -framework Foundation -framework WebKit \
    -framework ApplicationServices -framework AVFoundation -framework Security \
    -framework Carbon -framework ScreenCaptureKit -framework CoreMedia -framework AudioToolbox; then
    unavailable "could not compile the native AppKit/WebKit test"
fi
codesign --force --deep --sign - "$app"

"$app/Contents/MacOS/web-composer"
