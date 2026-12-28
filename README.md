# MicDrop

MicDrop is a native macOS dictation app built with Rust and AppKit. Speech recognition, spoken commands, and text cleanup run on your Mac. The default model is NVIDIA Parakeet v3.

> **Project status:** active experimental software for macOS. The core dictation, recovery, notch UI, personal vocabulary, snippets, and meeting utilities are implemented. Compatibility across editors and reliable punctuation for conversational speech still need broader device testing.

MicDrop is open source under the MIT license. Contributions, bug reports, and recordings of reproducible failures are welcome. Please do not include API keys, private audio, personal transcripts, or generated model files in issues or pull requests.

This is a working developer build, not a claim of feature parity or measured superiority to Wispr Flow. See the [Mac parity plan and acceptance checks](docs/wispr-flow-parity.md). See [feature status](docs/features.md) and [validation](docs/validation.md) for exact limits. [Function index](docs/functions.md) maps each function to the file that owns it.

## Run

Requires macOS 13.3+, Xcode Command Line Tools, and Rust (tested with 1.99 on Apple Silicon). The project-local toolchain, when present, is selected automatically by `scripts/cargo.sh`.

```sh
./scripts/setup.sh
open ./dist/MicDrop.app
```

Once setup has installed the model, dictation works offline. No API key is required.

Open **Permissions & Shortcut** from the menu bar. Allow **Microphone** and **Accessibility**, then click **Test Shortcut**. Keep setup in front and press and release the displayed keys. This test leaves the microphone off. Close setup and click in an editable field. By default, **hold Control–Option–Space while speaking and release to finish**.

If the default shortcut is taken, MicDrop tries **Control–Option–Shift–Space** unless you explicitly chose a shortcut. Check **Permissions & Shortcut** in the menu bar for the active keys. If no shortcut is active, click **Find Shortcut**. MicDrop tries your preferred keys first, then checks the remaining presets, including **Control–Option–D** and **Control–Option–Shift–D**. Press and release the displayed keys to test them. A temporary shortcut leaves your saved choice intact. To switch back, free your preferred shortcut and select it in setup.

To dictate hands-free, choose **Press to start and stop** and press the shortcut once to start and again to finish. The panel’s Start/Stop button also works in either mode.

In hold mode, releasing the shortcut ends only a recording started by that hold. If you started from the panel, click **Stop** there. If macOS misses a release, MicDrop checks the active shortcut’s Space or D key while the shortcut is held. After seeing the key down and then up twice in a row, it processes the release. If the recording indicator stays on, click **Stop** to finish or **Cancel** to discard the take.

A rainbow halo follows the pointer during dictation and processing. It leaves clicks and the system cursor alone.

In fields that support live previews, MicDrop updates the draft in place and cleans up that same range when you stop. Moving the caret, typing or changing focus stops automatic updates. Other fields, including terminals, use the panel preview and final insertion. App compatibility, undo behavior and rich-text formatting still need device testing.

Use **Dictionary** or **Snippets** in the menu bar to manage entries. For a snippet on its own, say “insert snippet” followed by its name. In a sentence, close the name with “finish snippet”. For example, “Meet me at insert snippet office address finish snippet tomorrow” uses the saved office address. Inline expansion is disabled in detected code and terminal contexts. Saved content appears when you finish dictating. Open **Dictation History** to read and copy saved text without triggering another insertion.

In the ChatGPT and Codex desktop apps, stop recording before looking for text. MicDrop requests one paste and checks the draft and cursor when the app exposes them. It never presses Return. If the notch asks you to check the draft, look for your text before pasting again. For a missing draft, click **Copy**, click back in the intended field and press **⌘V**. If only part is missing, use **Dictation History** to select that part.

MicDrop follows the macOS default input unless you set `microphone` in `config.toml`. To use one of two microphones with the same name, remove the `microphone` line, choose the device in **System Settings → Sound → Input**, then restart MicDrop. A configured name must identify a single input.

If the selected input disconnects, the default changes while in use, or audio stops arriving for more than three seconds, MicDrop stops capture. Check the original field for a partial draft. When **Retry** is available, focus the intended field and use it to transcribe the saved portion. Start a fresh dictation to record from the new input.

### Design preview

With Rust and Xcode Command Line Tools installed, run the native preview from the checkout. The first build fetches the normal Rust and native dependencies. You can skip model setup, permission grants, and API keys.

```sh
./scripts/cargo.sh run -- preview --state speaking --display notch
./scripts/cargo.sh run -- preview --loop --display no-notch --reduce-motion
```

See the [design guide](design/README.md) for artwork, motion settings and native UI tests. Use the left and right arrows in the preview window to step through loading, idle, listening, speaking, transcribing, cleaning, success, and error. Drag the width slider to inspect the expanded panel. Omit `--display` for your actual screen geometry. The simulator uses synthetic levels, skips configuration and the global shortcut, and never writes into an editor. Use Quit in the preview window to exit.

`setup.sh` downloads about 487 MB of Parakeet models, builds an ad-hoc signed app, and creates configuration pointing to this checkout's model directory. Existing configuration is preserved. Keep the model directory when moving the app. A Developer ID signature/notarization is needed for normal distribution to other Macs.

### Download a release DMG

The [Releases page](https://github.com/DhrvM/MicDrop/releases) contains self-contained Apple Silicon DMGs built from `main` release tags. Drag `MicDrop.app` to Applications, open it, and grant Microphone and Accessibility permissions. The release includes the verified Parakeet model, so no model download or Rust installation is required. Check the release notes for older builds, which may include optional cloud cleanup.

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

Choose **Local Cleanup** from the menu bar while MicDrop is idle. Your choice applies to the next dictation and is saved in the current profile. New profiles start on Medium. [Local autocorrect](docs/text.md) runs on your Mac.

| Level | What changes in prose |
| --- | --- |
| None | Keeps fillers and repetitions. Explicit commands still work. |
| Light | Removes common hesitations and handles short “no, I mean” corrections. |
| Medium | Also removes repeated starts and handles short corrections with “sorry, I mean” and “make that”. |
| High | Also checks English capitalization and subject–verb agreement, recognizes final “actually” time corrections and recovers some phonetic spellings. |

The corresponding config values are `none`, `light`, `medium` and `high`. Restart after editing the config file directly. Dictionary and snippet changes apply on the next dictation. Hotword changes reload the speech model once. Set `whisper_mode = true` for bounded automatic gain control. The legacy `--remote` flag has no effect. Use `micdrop key clear` to remove a credential from an earlier build.

See [spoken formatting](docs/spoken-formatting.md) for punctuation and line breaks. The following commands also work locally.

| Say | Result |
| --- | --- |
| `Meet Tuesday. scratch that Meet Wednesday.` | `Meet Wednesday.` |
| `Meet on Tuesday, no, I mean Wednesday.` | `Meet on Wednesday.` |
| `Meet Friday, no, I mean Saturday, no, I mean Sunday.` | `Meet Sunday.` |
| `Call Alex, actually make that Jordan.` | `Call Jordan.` in Medium or High |
| `Meet at 3:30 PM. Actually 4:15 PM.` | `Meet at 4:15 PM.` in High |
| `Meet Monday at three PM, actually make that Wednesday at four PM.` | `Meet Wednesday at 4 PM.` in High |
| `We leave Tuesday morning, make that Thursday afternoon.` | `We leave Thursday afternoon.` in High |
| `Call me by two thirty PM, actually three fifteen PM.` | `Call me by 3:15 PM.` in High |
| `Schedule a meeting for three thirty PM, actually four fifteen PM.` | `Schedule a meeting for 4:15 PM.` in High |
| `It costs $20, make that $30.` | `It costs $30.` in Medium or High |
| `Meet Tuesday. replace Tuesday with Wednesday.` | `Meet Wednesday.` |
| `Call Sarah. Replace Sarah with spelled S A R A.` | `Call Sara.` |
| `Meet on Monday. Change the last word to Friday.` | `Meet on Friday.` |
| `We should leave. Replace the last word with stay.` | `We should stay.` |
| `Call Sarah. Replace the last word with spelled S A R A.` | `Call Sara.` |
| `Email John, replace last word with letters Juliet Oscar November.` | `Email Jon.` |
| `Call John. Replace John with letters Juliet Oscar November.` | `Call Jon.` |
| `start numbered list ship it next point test it end list` | Two numbered lines |
| `start bullet list pack socks next bullet bring water end list` | Two lines beginning with • |
| `insert snippet signature` | Verbatim saved snippet |
| `Send it to insert snippet work email finish snippet today.` | Send it to avery@example.org today. (with that address saved as “work email”) |
| `camel case request user end name` | `requestUser` in code/terminal apps |
| `snake case request user end name` | `request_user` in code/terminal apps |
| `pascal case request user end name` | `RequestUser` in code/terminal apps |
| `kebab case request user end name` | `request-user` in code/terminal apps |
| `mention file src/main.rs end file` | `@src/main.rs` in Cursor/Windsurf |

### Review repeated corrections

To correct one word, pause after the draft and say “change the last word to” followed by the new word. Keep recording until you finish the edit. The command only works within the current dictation.

If MicDrop misheard a name, say “replace the last word with spelled” and spell it out. You can also say “letters” followed by phonetic alphabet words. MicDrop skips dictionary learning for dictations with positional edits.

In High, “Call Sarah. Replace Sarah with letters Sierra Alpha Romeo Alpha” can still produce “Call Sara.” if the recognizer hears “Sierra” as “C era” or “Zierra”. This requires an exact match for the original word and a close spelling. MicDrop leaves these inferred changes out of dictionary learning.

For a time correction with “actually”, say AM or PM for both times and finish the dictation after the second time. High accepts times written as words or digits, including “eight oh five AM” and “8.05 AM”. Try “meet at”, “book a call for”, “set my alarm for” or “move our meeting to”. You can also use “make that”, “no I mean” or “sorry I mean”.

When Parakeet hears a clipped “actually” between two times, High may
listen to the same short segment once more on your Mac. This adds one
recognition pass to affected segments. The second transcript must
contain “actually” and agree with the words and time information already
recognized. If the first pass missed the new hour, check the recovered
hour before sending. Live previews and raw WAV transcription skip this step.

“Replace Tuesday with Wednesday” edits the current draft. After three matching replacements in separate verified dictations, open **Dictionary Suggestions** in the menu bar. Choose **Dismiss** for a one-off change or **Add to Dictionary** to reuse a spelling in future dictations. New suggestions stay local and have no effect until accepted. Existing entries remain active and can be removed in **Dictionary**.

The dictionary applies whole-word text replacements. Where supported, Parakeet also uses up to 512 written phrases as decoder hotwords. The CLI command `dictionary learn` still promotes a mapping after three matching explicit observations. MicDrop does not monitor ordinary typing in other apps.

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

MicDrop processes audio and draft text locally. The app you dictate into may transmit inserted text under its own privacy settings. Some fields require a temporary clipboard paste.

Private recovery directories hold interrupted recordings and transcripts. Successful dictation audio is removed unless `retain_audio = true`; transcript history remains until purged. The WAV header is flushed at least once per second, so an abrupt crash can lose up to the last flush interval. Permissions are 0700 for data directories and 0600 for files; files are not separately encrypted. No telemetry or cloud sync is implemented.

## Development

```sh
./scripts/cargo.sh test --workspace
./scripts/cargo.sh clippy --workspace --all-targets -- -D warnings
./scripts/cargo.sh fmt --all --check
./scripts/bundle.sh
```

The controller owns capture/recovery, a resident STT worker owns the native model and cleanup runs locally. VAD endpoints are 360 ms with a 12-second maximum utterance. While speaking, one replaceable partial hypothesis is requested at most every 700 ms. Final utterances never reuse partial text. Recovery records expose actual first-preview and stop-to-insertion timings; see the benchmark command for isolated STT measurements.

Model weights and third-party engines retain their own licenses: see [third-party notices](docs/third-party.md).

## Evaluation

The repository includes a reproducible English evaluation with 30 public-domain reader recordings, specialist vocabulary, command cases, parser safety cases, and seeded-noise runs. It measures recognition and command handling separately so an editor regression is not hidden by a transcription error.

```sh
python3 -B -m unittest discover -s evals/english
python3 -B evals/english/run.py --backend both
```

See the [evaluation README](evals/english/README.md) and [command reliability plan](evals/english/command-reliability.md). Additional human command recordings must be opt-in and follow the [recording guide](evals/english/recording-guide.md).

To test local autocorrect on macOS, install the Parakeet model and run the following commands. The script uses installed macOS voices and a temporary profile. It compares fixed recognizer outputs with their expected edits, then measures exact results from audio separately.

```sh
scripts/cargo.sh build --locked --offline --release --bin micdrop
scripts/tests/spoken-edits.sh
```

Use `--strict` to fail on any end-to-end mismatch. Parser failures, missing clips, and processing errors always fail the run. Use `--audio-dir DIR` to supply previously generated clips named as in [the fixture file](tests/spoken-edits.json).

## Contributing

1. Open an issue describing the macOS version, MicDrop build, target application, input device, backend, and exact reproduction steps.
2. Run the workspace tests, clippy, and formatter before opening a pull request.
3. Add a focused regression test for behavior changes. Keep user audio and machine-specific paths out of commits.
4. Explain permission, privacy, accessibility, or model changes in the pull request description.

The project uses the default branch for integrated work. Small changes are easier to review when they have one purpose and include their tests and documentation.

## Privacy and security

Dictation runs locally, including cleanup and retry. Never commit `.env` files, API keys, recovery recordings, dictionary databases, or model weights. If you discover a security issue, avoid posting credentials or private transcripts in a public issue and contact the maintainer through the GitHub repository's private contact options.
