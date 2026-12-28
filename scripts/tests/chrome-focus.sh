#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
paste_mode=0
if [ "$#" -gt 1 ] || { [ "$#" -eq 1 ] && [ -z "$1" ]; }; then
  echo "Usage: scripts/tests/chrome-focus.sh [--paste]" >&2
  exit 2
fi
case "${1-}" in
  "") ;;
  --paste)
    paste_mode=1
    ;;
  -h|--help)
    cat <<'HELP'
Usage: scripts/tests/chrome-focus.sh [--paste]

Default mode reads Chrome accessibility focus and selection only.
--paste opts into a real paste check. It may bring the test Chrome window to
the foreground and temporarily use the system clipboard. Use it only when
that focus and clipboard activity is acceptable.
HELP
    exit 0
    ;;
  *) echo "Unknown argument: $1" >&2; echo "Usage: scripts/tests/chrome-focus.sh [--paste]" >&2; exit 2 ;;
esac
if [ "$(uname -s)" != Darwin ]; then echo "UNAVAILABLE: Chrome focus integration requires macOS" >&2; exit 1; fi
chrome="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
if [ ! -x "$chrome" ]; then echo "UNAVAILABLE: Google Chrome was not found in /Applications" >&2; exit 1; fi
scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-chrome-focus.XXXXXX")
cleanup() {
  trap - EXIT HUP INT TERM
  if [ -f "$scratch/.keep-profiles" ]; then
    echo "Chrome did not exit; retaining test profiles at $scratch" >&2
  else
    rm -rf -- "$scratch"
  fi
}
trap cleanup EXIT HUP INT TERM
clang -fobjc-arc -fblocks -mmacosx-version-min=13.3 \
  "$root/crates/platform/tests/chrome_focus.m" -o "$scratch/chrome-focus" \
  -framework AppKit -framework Foundation -framework ApplicationServices -framework AVFoundation \
  -framework Security -framework Carbon -framework ScreenCaptureKit -framework CoreMedia -framework AudioToolbox
python3 - "$chrome" "$scratch" "$paste_mode" <<'PY'
import pathlib, subprocess, sys, time, uuid

chrome, scratch, paste_mode = sys.argv[1], pathlib.Path(sys.argv[2]), sys.argv[3] == "1"
fixtures = {
    "selected": '''<div id="draft" contenteditable="true">Let’s meet on Monday at 3 PM.</div><script>const e=document.querySelector('#draft');e.focus();const i=e.textContent.indexOf('Monday');const r=document.createRange();r.setStart(e.firstChild,i);r.setEnd(e.firstChild,i+6);const s=getSelection();s.removeAllRanges();s.addRange(r);</script>''',
    "empty": '''<textarea id="draft"></textarea><script>document.querySelector('#draft').focus();</script>''',
}
driver = scratch / "chrome-focus"
for fixture, html in fixtures.items():
    fixture_dir = scratch / fixture
    fixture_dir.mkdir()
    page = fixture_dir / f"{fixture}.html"
    marker = str(uuid.uuid4()) if paste_mode else None
    title = f"<title>{marker}</title>" if marker else "<title>MicDrop focus fixture</title>"
    page.write_text(f'<!doctype html><meta charset="utf-8">{title}{html}', encoding="utf-8")
    args = [chrome, f"--user-data-dir={fixture_dir / 'profile'}", "--no-first-run",
            "--no-default-browser-check", "--disable-background-networking", "--disable-sync",
            "--disable-component-update", "--new-window", page.as_uri()]
    (scratch / ".keep-profiles").touch()
    child = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(3)
        if child.poll() is not None:
            raise SystemExit(f"Chrome exited before {fixture} fixture check")
        driver_args = [str(driver), str(child.pid), fixture]
        if paste_mode:
            driver_args.extend(["--paste", marker])
        result = subprocess.run(driver_args, timeout=None if paste_mode else 8, check=False)
        if result.returncode:
            raise SystemExit(result.returncode)
    finally:
        child.terminate()
        try:
            child.wait(timeout=10)
        except subprocess.TimeoutExpired:
            print(f"Chrome PID {child.pid} remains alive; retaining its profile", file=sys.stderr)
            raise
        else:
            (scratch / ".keep-profiles").unlink(missing_ok=True)
PY
