# MicDrop guide for source builds

A native macOS dictation app written in Rust, with a small Objective-C bridge to AppKit, Accessibility, Keychain, and ScreenCaptureKit. Local NVIDIA Parakeet v3 handles speech; optional OpenAI cleanup edits text before insertion. No browser, Electron, Python inference server, or cloud speech service.

> **Project status:** active experimental software for macOS. The core dictation, recovery, notch UI, personal vocabulary, snippets, and meeting utilities are implemented. Compatibility across editors and reliable punctuation for conversational speech still need broader device testing.

MicDrop is open source under the MIT license. Contributions, bug reports, and recordings of reproducible failures are welcome. Please do not include API keys, private audio, personal transcripts, or generated model files in issues or pull requests.

This is a working developer build, not a claim of feature parity or measured superiority to Wispr Flow. See the [Mac parity plan and acceptance checks](wispr-flow-parity.md). See [feature status](features.md) and [validation](validation.md) for exact limits. [Function index](functions.md) maps each function to the file that owns it.

## Build from source

Requires macOS 13.3+, Xcode Command Line Tools, and Rust (tested with 1.99 on Apple Silicon). The project-local toolchain, when present, is selected automatically by `scripts/cargo.sh`.

```sh
./scripts/setup.sh
./dist/MicDrop.app/Contents/MacOS/micdrop key set
open ./dist/MicDrop.app
```

`key set` reads without echo and stores the key in macOS Keychain. The app also reads `OPENAI_API_KEY` from a project `.env` file when the variable is not already set. The environment takes precedence over `.env`, then Keychain. Restart after changing credentials. Never commit a real key. Rotate any key shared in chat before entering it here.

Focus an editable field, then **hold Control–Option–Space while speaking and release to finish**. The panel's Start/Stop button toggles hands-free recording. Grant MicDrop **Microphone** and **Accessibility** access when macOS requests them, then hold the shortcut again after the first permission dialog. A subtle animated rainbow halo follows the normal mouse pointer during dictation and finishing. It does not intercept clicks or replace the system cursor.

In fields exposing a readable value and editable Accessibility text/selection, local speech previews appear directly in the field. Final cleanup revises that same dictation range on release. Moving the caret, typing, or changing focus stops automatic updates. Unsupported fields, including terminals, retain the final-insertion workflow and panel preview. The notch panel retains Start/Stop, Copy, Retry, and Cancel; the current UI has no opacity slider. This is a barebones live-text prototype: app compatibility, undo behavior, and rich-text formatting still need device testing.

Use **Dictionary** or **Snippets** in the menu bar to manage entries. Say “insert snippet” followed by its name. Open **Dictation History** to read and copy saved text without triggering another insertion. **Inserted · Local cleanup** means the field accepted the local version after remote cleanup was unavailable. Hover over the notch for the reason.

If the input changes or stops delivering audio for more than three seconds, capture stops. Check the input, then use Retry for the captured portion if offered. Start a fresh dictation to use the new default microphone.

### Design preview

With Rust and Xcode Command Line Tools installed, run the native preview from the checkout. The first build fetches the normal Rust and native dependencies. You can skip model setup, permission grants, and API keys.

```sh
./scripts/cargo.sh run -- preview --state speaking --display notch
./scripts/cargo.sh run -- preview --loop --display no-notch --reduce-motion
```

See the [design guide](../design/README.md) for artwork, motion settings and native UI tests. Use the left and right arrows in the preview window to step through loading, idle, listening, speaking, transcribing, cleaning, success, and error. Drag the width slider to inspect the expanded panel. Omit `--display` for your actual screen geometry. The simulator uses synthetic levels, skips configuration and the global shortcut, and never writes into an editor. Use Quit in the preview window to exit.

`setup.sh` downloads about 487 MB of Parakeet models, builds an ad-hoc signed app, and creates configuration pointing to this checkout's model directory. Existing configuration is preserved. Keep the model directory when moving the app. A Developer ID signature/notarization is needed for normal distribution to other Macs.

### Download a release DMG

The [Releases page](https://github.com/DhrvM/MicDrop/releases) contains self-contained Apple Silicon DMGs built from `main` release tags. Drag `MicDrop.app` to Applications, open it, and grant Microphone and Accessibility permissions. The release includes the verified Parakeet model, so no model download or Rust installation is required. Choose **Key > Set OpenAI API key** only for optional text cleanup. Speech recognition remains local and microphone audio is not sent to OpenAI.

Initial public releases are ad-hoc signed. macOS may show an unidentified developer warning. Verify the `.sha256` file, move the app to Applications, open it once, then use **System Settings > Privacy & Security > Open Anyway** if macOS blocks it. If a runner cannot rasterize the optional app icon, the release remains functional and the source artwork is unchanged.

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

The controller owns capture/recovery, a resident STT worker owns the native model, and a separate async worker handles cleanup. VAD endpoints are 360 ms with a 12-second maximum utterance. While speaking, one replaceable partial hypothesis is requested at most every 700 ms. Final utterances never reuse partial text. In the live-text prototype, local previews appear while speaking and remote cleanup runs once after stopping; that final network request can add latency. Recovery records expose actual first-preview and stop-to-insertion timings; see the benchmark command for isolated STT measurements.

Model weights and third-party engines retain their own licenses: see [third-party notices](third-party.md).

## Evaluation

The repository includes a reproducible English evaluation with 30 public-domain reader recordings, specialist vocabulary, command cases, parser safety cases, and seeded-noise runs. It measures recognition and command handling separately so an editor regression is not hidden by a transcription error.

```sh
python3 -B -m unittest discover -s evals/english
python3 -B evals/english/run.py --backend both
```

See the [evaluation README](../evals/english/README.md) and [command reliability plan](../evals/english/command-reliability.md). Additional human command recordings must be opt-in and follow the [recording guide](../evals/english/recording-guide.md).

## Contributing

1. Open an issue describing the macOS version, MicDrop build, target application, input device, backend, and exact reproduction steps.
2. Run the workspace tests, clippy, and formatter before opening a pull request.
3. Add a focused regression test for behavior changes. Keep user audio and machine-specific paths out of commits.
4. Explain permission, privacy, accessibility, or model changes in the pull request description.

The project uses the default branch for integrated work. Small changes are easier to review when they have one purpose and include their tests and documentation.

## Privacy and security

MicDrop can process audio locally. Optional cleanup sends draft text to the configured OpenAI endpoint. Audio is not sent to that endpoint. Never commit `.env` files, API keys, recovery recordings, dictionary databases, or model weights. If you discover a security issue, avoid posting credentials or private transcripts in a public issue and contact the maintainer through the GitHub repository's private contact options.
