# Validation report

## Mac parity pass

The [comparison plan](wispr-flow-parity.md) lists the outstanding paired trials. The Rust workspace passed 88 tests with local loopback allowed. The native panel, insertion predicate, AppKit library and both simulated notch layouts passed. Tests include abrupt process exit after saving live intent, mismatched recovery metadata, duplicate transcript previews, case-insensitive history search, literal multiline snippet storage, shortcut duplicates, sleep cancellation, and simulated microphone faults.

A synthetic cleanup request returned HTTP 401. The local sentence survived unchanged. Successful live remote cleanup, physical Bluetooth switching, global hotkey delivery, application-specific AX mutation and single-step undo remain unverified. No direct product benchmark was run.


## October 17 reliability implementation

See [implementation progress](implementation-progress.md) for scope, remaining work and test instructions. The workspace passes **75 tests**, strict Clippy and formatting. Offline model-installer fixtures pass. The release bundle builds and its local ad-hoc signature validates. No live microphone, Accessibility insertion or OpenAI request was exercised in this pass.

The official 3.845-second Parakeet fixture returned the expected text: 549 ms model load, 249 ms cold inference, 240 ms warm median and 242 ms p95 over ten warm iterations. This excludes endpointing, cleanup and insertion; it is not an end-to-end or product comparison.

## October 13 live UI prototype

- `scripts/cargo.sh test --workspace --offline`: **46 tests passed** (9 root, 8 CLI, 10 audio, 3 platform, 16 text). Mock HTTP tests require local loopback access.
- Strict workspace Clippy and formatting checks passed. The release app rebuilt, ad-hoc signing succeeded, and Info.plist validation passed.
- New coverage checks live-session finalization versus fallback insertion, blocked-session behavior, empty final drafts, persisted retry eligibility, and compatibility with older recovery JSON. Existing CLI UUID/path validation still passes.
- The microphone-free `preview` process launched. Native notch controls were inspected, and Start/Stop transitioned from listening to cleanup. The preview was closed afterward.
- The window screenshot tool captured the notch but did not capture the separate cursor halo; halo appearance, pointer tracking across displays, and Reduce Motion still require visual device testing.
- Real live AX dictation, selection replacement/cancellation with emoji, focus interference, undo grouping, and rich-text preservation have **not** been verified through this preview. It is simulated UI only and does not insert text.
- OpenAI cleanup remains mock-tested only. The prototype runs final cleanup after stopping, so the previous speculative-latency behavior no longer applies.

## October 12 baseline

Measured on the development Apple Silicon Mac, macOS 27.0.1, Rust 1.99.0, on October 12, 2026. Results are a development baseline, not a comparison against Wispr Flow.

## Automated checks

- `scripts/cargo.sh test --workspace --offline`: **44 tests passed** (including eight CLI subprocess tests).
- `scripts/cargo.sh clippy --workspace --all-targets --offline -- -D warnings`: passed.
- Rust formatting check: passed.
- Release bundle built, ad-hoc code signature applied, Info.plist validated.
- `otool -L`: final executable depends on Apple system libraries/frameworks, with no external Python or ONNX dylib installation required.
- Native app launched; menu-bar process and floating panel reached **Ready** with Parakeet loaded. The rendered timer, Start, Copy, Retry, Cancel, and opacity slider were inspected.

Tests cover API response parsing and request shape, no-call cleanup mode, API timeout/HTTP failure fallback, SQLite promotion rules, Unicode dictionary boundaries, snippet byte preservation, corrections/lists/coding transforms, WAV persistence, recovery path validation, AGC/silence, bandlimited resampling, VAD boundaries, timestamped mixing, and native callback ownership/overflow.

## Local model comparison

MicDrop source build `3d8caf7`, release mode, macOS 27.2.1, MacBook Pro with Apple M5 Pro and 48 GB of memory. Each model ran in its own process with four CPU threads and the same 3.8450625-second English sample. These results describe the CLI benchmark, not the memory use of the menu bar app or the delay from releasing the shortcut to seeing text. No other dictation app was measured.

| Measurement | Parakeet v3 int8 | Whisper Turbo |
| --- | ---: | ---: |
| Model load | 528 ms | 642 ms |
| First transcription | 246 ms | 1,946 ms |
| Warm median | 242 ms | 1,917 ms |
| Warm p95 | 243 ms | 1,942 ms |
| Peak memory footprint (bytes) | 1,167,706,008 | 2,309,343,632 |
| Maximum resident set size (bytes) | 1,185,824,768 | 2,326,937,600 |

The CLI times 21 transcriptions after one warm-up. macOS `/usr/bin/time -l` measures the entire process including startup and model loading. The README uses decimal GB for peak footprint. Both models returned the same words with different punctuation. The [English reading baseline](../evals/english/README.md#first-baseline) measures word errors separately across 30 clips. Results can vary with hardware, speech, background noise and clip length.

To repeat from the repository root with both models installed, run these commands in Bash.

```bash
./scripts/cargo.sh build --release --locked --bin micdrop
export MICDROP_DATA_DIR="$(mktemp -d)"
parakeet="$PWD/models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"
for backend in parakeet whisper; do
  model="$parakeet"
  if [ "$backend" = whisper ]; then model="$PWD/models/sherpa-onnx-whisper-turbo"; fi
  printf 'backend = "%s"\nthreads = 4\n' "$backend" > "$MICDROP_DATA_DIR/$backend.toml"
  /usr/bin/time -l ./target/release/micdrop --config "$MICDROP_DATA_DIR/$backend.toml" \
    --model-dir "$model" benchmark "$parakeet/test_wavs/en.wav" --iterations 21
done
```

## Parakeet measurements

Input: `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/test_wavs/en.wav`, 3.845 seconds of speech, distributed with the official sherpa-onnx model archive. Four CPU threads, quantized model, no hotwords.

| Measurement | Result |
| --- | --- |
| Model load | 577 ms |
| First inference | 262 ms |
| Warm median, 10 iterations | 243 ms |
| Warm p95, 10 iterations | 245 ms |
| Real-time factor | 0.0632 |

Expected and actual text: “Ask not what your country can do for you, ask what you can do for your country.” The full CLI VAD/transcription path also returned this text and token timestamps. A separate hotword-enabled modified-beam smoke test completed at approximately 253 ms. Optional Whisper turbo completed the same English fixture at approximately 1.90 seconds warm. Local diarization produced a valid speaker segment on the fixture.

These measurements exclude microphone capture, endpoint silence, UI scheduling, OpenAI network time, and insertion. A **500 ms end-to-end guarantee has not been established**. Actual dictation records include `first_preview_ms` and `stop_to_insert_ms` to measure those interactions after permissions are granted.

Reproduce:

```sh
./target/release/micdrop \
  --model-dir ./models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8 \
  benchmark ./models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/test_wavs/en.wav \
  --iterations 10
```

## Remaining device validation

- The user confirmed that the timer starts with Control–Option–Space. The initial Command–Shift–Space shortcut conflicted with Siri; this was changed, then the shortcut was changed from toggle to hold-to-talk in response to testing. Key-release stop and final insertion still need user verification.
- ScreenCaptureKit plus microphone meeting capture is compiled and its queue/timeline behavior is tested, but real meeting audio, Bluetooth-device latency and long-session drift are not yet validated.
- Speaker diarization was smoke-tested on a short single-speaker fixture; multi-speaker accuracy and overlapped speech are not benchmarked.
- OpenAI cleanup uses local mock HTTP tests. No live account request was made with the credential shared in chat; rotate that credential and configure it through `micdrop key set`.
- Local Ollama summaries/action items require a separate installed model; no local summary model was available for an end-to-end quality test.
- App is ad-hoc signed for local development, not notarized or tested on Intel Macs/macOS 13.3.

## ChatGPT desktop insertion

MicDrop uses one targeted Command-V on release for the ChatGPT and Codex
desktop bundle IDs. This temporarily writes plain text to the general
pasteboard. The prior items are restored unless clipboard ownership changes.
History marks unconfirmed paste attempts as unverified and blocks replay.
Browser tabs keep their existing insertion behavior.

Run `scripts/tests/composer.sh` in a macOS desktop session. It exercises
preview suppression, selected-text replacement, emoji, tabs and multiline
text, multiple clipboard representations and concurrent copies on a private
pasteboard. The fixture uses NSTextView. It cannot establish that a live
ChatGPT composer accepted a real keyboard event.

## Notch recovery messages

The error preview uses the same unconfirmed paste notice as live dictation.
Run `scripts/cargo.sh run --offline -- preview --state error --display notch`
to inspect it without recording. For native snapshots, set MICDROP_SNAPSHOT_DIR
to an existing directory when running scripts/tests/notch-preview.sh.

The 0.1.3 checks cover a repeated refresh, a narrow panel, long instructions,
permissions, the return to normal controls, clipboard feedback and dismissal.
The Rust workspace passed 100 tests. The macOS preview uses synthetic delivery
states and does not reproduce a live ChatGPT paste.
