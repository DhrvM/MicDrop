# MicDrop

A native macOS dictation app written in Rust, with a small Objective-C bridge to AppKit, Accessibility, Keychain, and ScreenCaptureKit. Local NVIDIA Parakeet v3 handles speech; optional OpenAI cleanup edits text before insertion. No browser, Electron, Python inference server, or cloud speech service.

This is a working developer build, not a claim of feature parity or measured superiority to Wispr Flow. The UI is intentionally minimal. See [feature status](docs/features.md) and [validation](docs/validation.md) for exact limits.

## Run

Requires macOS 13.3+, Xcode Command Line Tools, and Rust (tested with 1.99 on Apple Silicon). The project-local toolchain, when present, is selected automatically by `scripts/cargo.sh`.

```sh
./scripts/setup.sh
./dist/MicDrop.app/Contents/MacOS/micdrop key set
open ./dist/MicDrop.app
```

`key set` reads without echo and stores the key in macOS Keychain. `OPENAI_API_KEY` is also supported for terminal launches. Never put a secret in configuration or Git. Rotate any key shared in chat before entering it here.

Focus an editable field, then **hold Control–Option–Space while speaking and release to finish**. The panel's Start/Stop button toggles hands-free recording. Grant MicDrop **Microphone** and **Accessibility** access when macOS requests them, then hold the shortcut again after the first permission dialog. The floating panel shows elapsed time and replaceable text previews; Copy, Retry, Cancel, and opacity are built in. Text is inserted only after you stop. Changing the destination app, text field, cursor, or field contents during dictation holds the result for manual copy.

`setup.sh` downloads about 487 MB of Parakeet models, builds an ad-hoc signed app, and creates configuration pointing to this checkout's model directory. Existing configuration is preserved. Keep the model directory when moving the app. A Developer ID signature/notarization is needed for normal distribution to other Macs.

## Configuration and commands

The default data directory is `~/Library/Application Support/MicDrop`. `MICDROP_DATA_DIR` overrides it, which is useful for isolated development. Settings are in `config.toml`; audio recovery and SQLite dictionaries stay under the same directory.

```sh
BIN=./dist/MicDrop.app/Contents/MacOS/micdrop
"$BIN" doctor
"$BIN" config path
"$BIN" config show
"$BIN" dictionary add 'cube control' kubectl
"$BIN" dictionary add 'n cube' NCube
"$BIN" snippet add signature 'Thanks, Dhruv'
"$BIN" snippet import boilerplate ./example.rs
"$BIN" transcribe ./sample.wav --clean
"$BIN" benchmark ./sample.wav --iterations 10
"$BIN" recover list
"$BIN" recover retry <uuid> --copy
"$BIN" recover purge <uuid>
```

Choose `cleanup = "none"`, `"light"`, `"medium"`, or `"high"`. None makes no cleanup API call. Other levels have distinct prompts and a bounded timeout (default 1,500 ms); failure returns local text. `openai_model` defaults to `gpt-4.1-mini` and is configurable. `whisper_mode = true` enables bounded automatic gain control. Restart to apply settings; dictionary/snippet changes are picked up on the next dictation. Hotword changes reload the speech model once.

Useful spoken commands:

| Say | Result |
| --- | --- |
| `Meet Tuesday. scratch that Meet Wednesday.` | `Meet Wednesday.` |
| `Meet Tuesday. replace Tuesday with Wednesday.` | `Meet Wednesday.` |
| `start numbered list ship it next point test it end list` | Two numbered lines |
| `insert snippet signature` | Verbatim saved snippet |
| `camel case request user end name` | `requestUser` in code/terminal apps |
| `snake case request user end name` | `request_user` in code/terminal apps |
| `mention file src/main.rs end file` | `@src/main.rs` in Cursor/Windsurf |

Parakeet applies canonical vocabulary as decoder hotwords where supported (up to 512 valid phrases); every dictionary entry also participates in whole-word text replacement. Three matching **explicit** corrections promote a learned mapping. Applied spoken replacement commands count once per original successfully inserted dictation; retries and LLM edits do not. `dictionary learn` records a manual observation. Ordinary typing elsewhere is not monitored.

## Additional languages

Parakeet v3 recognizes 25 European languages automatically. An optional local Whisper turbo backend adds broader multilingual coverage; selecting that backend is explicit, rather than an unreliable automatic guess about whether Parakeet supports a language.

```sh
./scripts/download-models.sh whisper
```

Set `backend = "whisper"` and `model_dir` to the printed directory. Omit `language` for detection, or set an explicit language code. This uses sherpa-onnx's Whisper implementation. Token-level language labeling and reliable arbitrary code-switching are not implemented, and 100+ languages are not promised.

## Meetings

```sh
"$BIN" record ./meeting.wav --system --with-mic --seconds 3600
./scripts/download-diarization-models.sh
"$BIN" meeting ./meeting.wav --diarization-models ./models/diarization --output ./meeting.json
"$BIN" summarize ./meeting-transcript.txt --output ./summary.json
```

System audio requires macOS **Screen & System Audio Recording** permission. Recording is explicit, stops at the requested duration or Ctrl-C, and writes a private WAV continuously. Timestamped microphone and system audio share one timeline. There is no virtual microphone output driver, echo cancellation, or clock-drift resampling; use headphones for meetings.

Speaker diarization uses local pyannote segmentation plus 3D-Speaker embeddings. Labels are anonymous clusters, not identified people. `--speakers N` fixes the cluster count. Post-meeting `--summarize` or `summarize` uses a separately installed **local Ollama** model (`qwen3:4b` by default); configure `local_summary_model` and `local_summary_url`. The endpoint must be loopback. Summary JSON contains decisions and action items with evidence, nullable assignees and deadlines. Review generated notes. Ollama is not bundled or downloaded by setup.

## Data and failure behavior

Audio is never sent to OpenAI. Only draft text and a locally chosen style prompt leave the machine; window titles are used locally and omitted from the request. Responses use `store:false` (this is not a claim that all provider retention is disabled). Expanded snippets bypass the LLM. No automatic clipboard replacement occurs during insertion.

Private recovery directories hold interrupted recordings and transcripts. Successful dictation audio is removed unless `retain_audio = true`; transcript history remains until purged. The WAV header is flushed at least once per second, so an abrupt crash can lose up to the last flush interval. Permissions are 0700 for data directories and 0600 for files; files are not separately encrypted. No telemetry or cloud sync is implemented.

## Development

```sh
./scripts/cargo.sh test --workspace
./scripts/cargo.sh clippy --workspace --all-targets -- -D warnings
./scripts/cargo.sh fmt --all --check
./scripts/bundle.sh
```

The controller owns capture/recovery, a resident STT worker owns the native model, and a separate async cleanup worker cancels obsolete drafts. VAD endpoints are 360 ms with a 12-second maximum utterance. While speaking, one replaceable partial hypothesis is requested at most every 700 ms. Final utterances never reuse partial text. Speculative cleanup runs during pauses, allowing an already-cleaned draft to be inserted promptly on stop. Recovery records expose actual first-preview and stop-to-insertion timings; see the benchmark command for isolated STT measurements.

Model weights and third-party engines retain their own licenses: see [third-party notices](docs/third-party.md).
