# Validation report

Measured on the development Apple Silicon Mac, macOS 27.0.1, Rust 1.99.0, on October 12, 2026. Results are a development baseline, not a comparison against Wispr Flow.

## Automated checks

- `scripts/cargo.sh test --workspace --offline`: **44 tests passed** (including eight CLI subprocess tests).
- `scripts/cargo.sh clippy --workspace --all-targets --offline -- -D warnings`: passed.
- Rust formatting check: passed.
- Release bundle built, ad-hoc code signature applied, Info.plist validated.
- `otool -L`: final executable depends on Apple system libraries/frameworks, with no external Python or ONNX dylib installation required.
- Native app launched; menu-bar process and floating panel reached **Ready** with Parakeet loaded. The rendered timer, Start, Copy, Retry, Cancel, and opacity slider were inspected.

Tests cover API response parsing and request shape, no-call cleanup mode, API timeout/HTTP failure fallback, SQLite promotion rules, Unicode dictionary boundaries, snippet byte preservation, corrections/lists/coding transforms, WAV persistence, recovery path validation, AGC/silence, bandlimited resampling, VAD boundaries, timestamped mixing, and native callback ownership/overflow.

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

- Live microphone capture and insertion into TextEdit/Terminal/Cursor need user-granted TCC permissions and interactive testing. The initial Command–Shift–Space shortcut conflicted with Siri on this Mac; it was changed to Control–Option–Space and the new UI label was verified. User testing is in progress.
- ScreenCaptureKit plus microphone meeting capture is compiled and its queue/timeline behavior is tested, but real meeting audio, Bluetooth-device latency and long-session drift are not yet validated.
- Speaker diarization was smoke-tested on a short single-speaker fixture; multi-speaker accuracy and overlapped speech are not benchmarked.
- OpenAI cleanup uses local mock HTTP tests. No live account request was made with the credential shared in chat; rotate that credential and configure it through `micdrop key set`.
- Local Ollama summaries/action items require a separate installed model; no local summary model was available for an end-to-end quality test.
- App is ad-hoc signed for local development, not notarized or tested on Intel Macs/macOS 13.3.
