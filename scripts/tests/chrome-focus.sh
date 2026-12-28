#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
if [ "$(uname -s)" != Darwin ]; then echo "UNAVAILABLE: Chrome focus integration requires macOS" >&2; exit 1; fi
chrome="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
if [ ! -x "$chrome" ]; then echo "UNAVAILABLE: Google Chrome was not found in /Applications" >&2; exit 1; fi
scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-chrome-focus.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT HUP INT TERM
clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
  "$root/crates/platform/tests/chrome_focus.m" -o "$scratch/chrome-focus" \
  -framework AppKit -framework Foundation -framework ApplicationServices -framework AVFoundation \
  -framework Security -framework Carbon -framework ScreenCaptureKit -framework CoreMedia -framework AudioToolbox
python3 - "$chrome" "$scratch" <<'PY'
import pathlib, subprocess, sys, time

chrome, scratch = sys.argv[1], pathlib.Path(sys.argv[2])
fixtures = {
    "selected": '''<!doctype html><meta charset="utf-8"><div id="draft" contenteditable="true">Let’s meet on Monday at 3 PM.</div><script>const e=document.querySelector('#draft');e.focus();const i=e.textContent.indexOf('Monday');const r=document.createRange();r.setStart(e.firstChild,i);r.setEnd(e.firstChild,i+6);const s=getSelection();s.removeAllRanges();s.addRange(r);</script>''',
    "empty": '''<!doctype html><meta charset="utf-8"><textarea id="draft"></textarea><script>document.querySelector('#draft').focus();</script>''',
}
driver = scratch / "chrome-focus"
for fixture, html in fixtures.items():
    fixture_dir = scratch / fixture
    fixture_dir.mkdir()
    page = fixture_dir / f"{fixture}.html"
    page.write_text(html, encoding="utf-8")
    args = [chrome, f"--user-data-dir={fixture_dir / 'profile'}", "--no-first-run",
            "--no-default-browser-check", "--disable-background-networking", "--disable-sync",
            "--disable-component-update", "--new-window", page.as_uri()]
    child = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(3)
        if child.poll() is not None:
            raise SystemExit(f"Chrome exited before {fixture} fixture check")
        result = subprocess.run([str(driver), str(child.pid), fixture], timeout=8, check=False)
        if result.returncode:
            raise SystemExit(result.returncode)
    finally:
        child.terminate()
        child.wait()
PY
