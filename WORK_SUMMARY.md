# MicDrop work handoff

## December 27, 2026 · MicDrop Stress 0.1.30

The voice-tested baseline is commit `3d8caf7` (build 31). Dictation, commands and cleanup run locally with Parakeet as the default speech model. No OpenAI key is required. The main-branch README was preserved during integration.

### Run the tested build

On the test Mac, open `/Applications/MicDrop Stress.app`. It has its own dictionary, settings and recovery history under `~/Library/Application Support/MicDrop Stress`. The regular app was left untouched. The installed Stress build passed its Accessibility check.

Focus a text field, hold **Control + Option + Space**, speak and release. The menu bar’s **Local Cleanup** submenu shows the active level. Medium is the tested default. Medium and High format spoken times, email addresses, arithmetic and contextual product names in prose. Use the personal dictionary for individual name corrections.

### What was verified

- The user confirmed insertion in ChatGPT, Chrome, Outlook, Slack and Grok Bot on 0.1.29. Version 0.1.30 adds formatting and spacing for consecutive dictations. The full app matrix has yet to be repeated on this build.
- Five live voice samples on 0.1.30 produced the intended names, email structure, two clock times and arithmetic expression. The email username retained an initial capital. The name test used a personal dictionary entry.
- All 232 Rust tests passed, along with formatting, Clippy, native insertion and panel tests. The Carbon harness passed 8,000 simulated shortcut cycles across four presets and two modes.
- The signed disk image passed checksum and signature checks. Its executable passed seven text cases at both Medium and High. All 100 parser fixtures matched. Two of 150 recognition replays differed from the prior baseline because the same time was reformatted in both. Another 208 cached outputs were unchanged.

### Next checks

1. Complete 100 physical shortcut holds and releases. Watch for missed starts, stuck recording and duplicate pastes.
2. Repeat the app matrix with focus changes and undo. Check the destination before retrying an unconfirmed paste to avoid duplicates.
3. Test unfamiliar names, spelled addresses and longer natural speech. Decide how to handle email casing without changing intentional spelling.

See [validation details](docs/validation.md) and the [stress checklist](docs/stress-test.txt). Rebuild the local test image with `scripts/package-stress.sh` on a configured Mac. The user tests above do not establish parity with Wispr Flow.

---

<details>
<summary>Historical October notes, including superseded setup and recovery instructions</summary>

## October 17 permission and panel repair

This section supersedes the earlier signing/launch state below. The user reported an enabled Accessibility toggle with a denial in MicDrop, and a panel stuck open. A stable **MicDrop Local Development** identity was installed in the login Keychain with explicit user approval, trusted for code signing only. `scripts/bundle.sh` now selects it automatically and protects the existing bundle during builds. Two rebuilt executables with different hashes retained the same certificate-based designated requirement. Details and diagnostics are in [docs/local-signing.md](docs/local-signing.md).

The user re-added/enabled the signed app, but its permission-only check still returned false. TCC logs proved the saved Accessibility requirement still referenced the old ad-hoc hash. A targeted `tccutil reset Accessibility com.bombaylabs.micdrop` succeeded; the user has been asked to add/enable the exact app again. **Verified after the reset and fresh manual grant:** the bundle's own `permissions` command returned `accessibility_granted: true` for `/Users/dhruv/BombayLabs/MicDrop/dist/MicDrop.app/Contents/MacOS/micdrop`. The permission blocker is resolved; live dictation and field compatibility still require a real TextEdit test. The relevant Settings page on this Mac is labeled “Device Control and Data Access.” No unrelated privacy grants were reset.

Errors now expand the panel for five seconds without each refresh extending the timer. Cancel dismisses them; an intentional Start/Retry re-arms the error. Show can open an idle panel. Native headless regression tests pass against both the current user UI and the selectively committed source. Rust workspace tests (75), strict Clippy, formatting, release signing, and plist verification passed during this repair. The normal app was launched and visually observed collapsed/idle; no microphone capture, text insertion, or live OpenAI call was performed.

Commits: `f9d114c` (stable signing/permission diagnostics), `e5169c1` (panel dismissal and native regressions). The user's UI design changes remain unstaged; do not discard them. The installed app already contains the runtime changes. A later build-script-only addition checks again for a running app before replacing the bundle.

## October 17 implementation update

The resumed GPT-5.6 Luna implementation is documented in [docs/implementation-progress.md](docs/implementation-progress.md), including exact scope, validation, remaining roadmap work, and the next device test. This update supersedes older runtime/feature descriptions below. Core changes include delivery receipts and persisted intent, final-priority ASR scheduling, continued pause timing, literal-safe text and bounded cleanup validation, atomic persistence, single-instance ownership, model integrity repair, separate meeting tracks, chunk checkpoints, and action evidence validation. The 18-workstream roadmap is only partially implemented; do not infer all acceptance criteria are met.

75 automated tests, strict lint/format, offline installer fixtures and local release packaging pass. The official English STT fixture measured 240 ms warm median, excluding cleanup/insertion. No live dictation or API call was performed. The app was not launched. User UI work remains unstaged; native backend changes were committed selectively. No key or recording belongs in commits. Continue with the outstanding W03/W04 device/lifecycle tests and W10 microphone work before expanding live-field support or claiming a latency target.

Updated October 13, 2026 (America/Chicago). The user resumed work and requested a barebones rainbow cursor indicator and live text insertion, with Luna and Terra implementing and Astra giving guidance only. The October 12 stopping-point notes below are historical; this update supersedes them.

## October 13 live UI prototype

- Follow-up: user reported repeated privacy prompts despite prior grants. The running app explicitly showed Accessibility denied; inspection found an ad-hoc signature whose designated requirement was its binary cdhash, consistent with a stale grant after rebuilding. No valid signing identities were found on this Mac. Start now prompts only once per denied episode and retries silently; compact errors explain removing/re-adding the current app. `scripts/bundle.sh` supports an explicitly supplied `MICDROP_SIGNING_IDENTITY`, verifies signatures, and warns on ad-hoc builds. No TCC settings, certificates, or grants were changed automatically. User must refresh Accessibility for the rebuilt app; subsequent ad-hoc rebuilds can require it again.
- Preserved the user's uncommitted native notch UI, `preview` command, `.env` loading/placeholder handling, and function index.
- Luna implemented a 34-point click-through, nonactivating rainbow halo around the normal mouse pointer. Multiple colors rotate around the ring with a subtle glow. It follows at 30 Hz during recording and subsequent cleanup, not initial model loading. Reduce Motion freezes the gradient. It never hides the system cursor or steals keyboard focus.
- Terra added native tracked UTF-16 live AX range replacement, wrapper serialization, and controller integration. Compatible fields receive local partial STT previews and completed drafts; final cleanup replaces the same range without a second insertion. Terminals and unsupported fields use existing final-only insertion. The panel shows status rather than duplicate text for supported live fields.
- Local previews retain the existing 700 ms scheduling cadence. For this prototype the remote cleanup request runs once after capture stops, so final network latency is no longer hidden by speculative cleanup. Do not promise sub-500 ms end-to-end behavior.
- Every live mutation verifies the focused target, full expected text and selection, then checks the result. Cancel/quit/failure restore the original selected text only if state still matches. AX operations are not atomic with the target app; app-specific undo/rich-text behavior still needs testing.
- Recovery stores the latest draft and disables automatic retry insertion before live writes, including the source of a retry. This prevents a retained draft from being blindly duplicated after an interrupted/ambiguous write. Safe rollback can re-enable retry; copy-only recovery remains available. Legacy records default to allowing retry.
- Astra reviewed the design and edge cases but wrote no implementation code. Root integrated documentation and validation.
- New tests cover live-finalization routing and persisted recovery eligibility with backward-compatible deserialization. See `docs/validation.md` for the final validation result and manual test boundary.
- Final validation: all 46 workspace tests, strict Clippy, formatting, and release bundle/signature checks passed. The simulated native preview launched and Start/Stop worked. Its test process was closed afterward. The screenshot tool captured the notch rather than the separate halo, so halo visuals and actual AX dictation remain device-test items.
- First interactive check: open a blank TextEdit document, hold Control–Option–Space, speak a sentence long enough to see partial words, release, and check that final text appears exactly once. Then repeat while moving the caret mid-dictation: automatic replacement must stop. Test Cancel on an untouched draft and on an initially selected string, including emoji.
- `micdrop preview` is a simulated UI-only mode: it does not load STT, capture microphone audio, or insert into other apps. Use it to inspect the halo and notch independently of dictation.
- The key shared in chat is not copied into source or this handoff. `.env.example` is a placeholder template; the actual ignored `.env` must never be staged. No live OpenAI request is required to test local dictation.

## Project and user intent

Build a Wispr Flow-style native macOS dictation app in Rust, using local NVIDIA Parakeet speech recognition and OpenAI text cleanup. The user wants better speed and behavior than the reference product, but this has not been established by comparative testing. Keep the frontend minimal: the user will help design it. Use subagents where useful and make proper Git commits. Team dictionaries, team snippets, and cross-device cloud sync are explicitly out of scope.

Workspace: `/Users/dhruv/BombayLabs/MicDrop`, branch `main`. This started as an empty project. No remote push or PR was performed. See `README.md` for usage, `docs/features.md` for the requested-feature matrix, `docs/validation.md` for measured results and remaining validation, and `docs/functions.md` for the function-to-file index.

## Previous stopping point (October 12)

- The user is testing the actual app on this Mac.
- First feedback: the app reported an inaccessible focused text field, and the original Command–Shift–Space shortcut conflicted with Siri. The shortcut was changed to Control–Option–Space; focus diagnostics and insertion checks were improved. TextEdit initially had its open dialog rather than an editable document; a blank document was created for testing.
- The user then confirmed the timer starts, but expected recording to stop when releasing the shortcut. The running build used toggle behavior.
- Latest change: **hold Control–Option–Space to record; release to stop and finalize**. The floating panel's Start/Stop button still toggles recording for hands-free use. Native Carbon pressed/released events now send separate Start/Stop actions to the Rust controller.
- This latest change is compiled, bundled, tested, and committed as `e02dc95`. It **has not been launched or live-tested**. In particular, release detection, final insertion, and behavior when releasing modifiers before Space still need device verification.
- Before shutdown, the older running app's UI was idle: `Ready`, elapsed `00:11`, and `OpenAI key is not configured; used local cleanup`. This suggests the previous recording finished, but does not by itself verify correct insertion into TextEdit.
- The idle process (PID 61748) was closed with SIGTERM on the user's explicit request. Its launch session exited with status 143 and a process check confirmed it was gone. No active recording was terminated. The app was not relaunched.
- There is no active goal object or scheduled follow-up. The audio/platform/text subagents are no longer running; each hit a usage limit after contributing its implementation. No pending subagent work needs to be harvested.

## Git history

1. `417f8de` — `feat: build native macOS dictation with local Parakeet and OpenAI cleanup`
2. `3ad4082` — `feat: preview live speech and harden dictation recovery`
3. `5f200bc` — `fix: avoid Siri shortcut conflict and guard changed text selections`
4. `db3855f` — `test: add CLI coverage and document setup and measured performance`
5. `e02dc95` — `fix: stop dictation when the shortcut is released`
6. `f84d617` — `feat: add live field dictation and rainbow cursor feedback` (includes the user's notch UI and local environment setup changes)

This summary is saved in a subsequent documentation commit. Git uses the existing automatically inferred local identity; global Git configuration was not changed.

## Setup and artifacts already on this Mac

- Apple Silicon, macOS 27.0.1; Xcode Command Line Tools available.
- A project-local Rust 1.99.0 toolchain, including rustfmt and Clippy, is installed under `.toolchain/`. Use `scripts/cargo.sh` to select it; do not assume plain `cargo` is on PATH.
- Latest built app: `/Users/dhruv/BombayLabs/MicDrop/dist/MicDrop.app`.
- Binary: `/Users/dhruv/BombayLabs/MicDrop/dist/MicDrop.app/Contents/MacOS/micdrop`.
- The release executable is approximately 33 MB, ad-hoc signed, with validated Info.plist. It uses Apple system libraries/frameworks and statically bundled inference support; no Python inference server or separately installed ONNX dylib is required.
- Models already downloaded under `models/`: `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8`, `sherpa-onnx-whisper-turbo`, and `diarization`. Together approximately 2.7 GB. Download scripts use pinned hashes and official sherpa-onnx model releases; third-party licenses are documented.
- `.toolchain/`, `target/`, `dist/`, `models/`, `.runtime/`, secrets, WAV files, and SQLite files are ignored by Git. These are retained locally, not included in the source commits. Another machine will need setup/downloads again.
- `scripts/setup.sh` downloads Parakeet, builds the bundle, and initializes configuration if absent. Existing config is preserved. Do not rerun downloads unnecessarily on this Mac.
- Both `.runtime/config.toml` and `/Users/dhruv/Library/Application Support/MicDrop/config.toml` exist and point to the model directory in this checkout. Moving/deleting this checkout will break that model path.
- The interactive app tests used `MICDROP_DATA_DIR="$PWD/.runtime"`. Their dictionaries, transcripts, recovery audio, and meeting smoke artifact are in `.runtime/`; do not delete them. Opening the app normally uses the separate default Application Support directory.
- Preserve all private runtime data as-is. It has not been copied into this handoff or Git.

## OpenAI credential status

The user supplied a live API key in chat and explicitly authorized saving it. **Do not copy that key into this document, source, configuration, commands, Git, or logs.** It was not saved by the agent. Two attempts to enter it into the hidden `micdrop key set` prompt were rejected by automatic approval review, which stated that credential entry must be performed directly by the user even with authorization. The prompts were canceled. Do not retry through an indirect route or bypass that decision.

The user can configure a key themselves with:

```sh
/Users/dhruv/BombayLabs/MicDrop/dist/MicDrop.app/Contents/MacOS/micdrop key set
```

The CLI reads without echo and stores the key in macOS Keychain, service `com.bombaylabs.micdrop.openai`, account `api-key`. `OPENAI_API_KEY` is also supported. A key shared in chat should be rotated before use; the user was already advised of this. At shutdown, the app still reported that no key was configured. There has been **no live OpenAI account request**. Cleanup has local mock-server tests and local-only fallback. Restart the app after configuring a key because its editor is initialized at launch.

## Implemented architecture

### Runtime and persistence

- Root Rust binary (`src/main.rs`) provides native app launch and CLI commands: doctor, config, key, transcribe, text, dictionary, snippet, recover, benchmark, record, meeting, summarize.
- `src/controller.rs` owns the dictation session, target snapshot, microphone, VAD, journal, and queues. A resident worker owns the STT model. A separate asynchronous cleanup worker processes the latest draft and cancels obsolete work. Generation/revision checks prevent stale results from being inserted.
- During speech, one replaceable partial STT preview is requested at most every 700 ms. Partial hypotheses never consume or commit final audio. Completed VAD utterances build a full draft and trigger speculative cleanup. After stopping and draining microphone callbacks, the app waits for final results and inserts **once**. It does not continuously modify the destination document while speaking.
- `src/config.rs`: validated TOML, new private directories mode 0700 and files mode 0600. Existing parent permissions are preserved. Default Parakeet, four threads, light cleanup, `gpt-4.1-mini`, 1500 ms cleanup timeout, 900-second dictation maximum, no successful-audio retention. Restart applies configuration changes.
- `src/recovery.rs`: UUID session directories, continuously written 16 kHz PCM WAV with periodic header flush, atomic JSON metadata, raw/final text, errors, and preview/insertion timing. Interrupted sessions are retryable. Successful audio is removed by default; transcript metadata stays. Retry resolves the original recovery record and avoids duplicate dictionary learning. Cancel saves recoverable audio. No transcript/audio purge was performed during shutdown.

### Audio (`crates/audio`)

- CPAL microphone capture, bounded nonblocking callback queues, mono conversion, bandlimited sinc resampling to 16 kHz, and optional bounded AGC for quiet speech.
- Energy VAD: 20 ms frames, 0.008 threshold with hysteresis, 160 ms pre-roll, 80 ms minimum speech, 360 ms endpoint silence, 12-second maximum utterance.
- sherpa-onnx 1.13.8 Parakeet TDT v3 quantized local recognition, CPU inference. Optional Whisper turbo backend with automatic or configured language. Models stay resident.
- Parakeet hotwords use modified-beam decoding and reconstructed BPE vocabulary; up to 512 valid canonical phrases. Whisper uses dictionary text replacements, without claiming decoder hotword support.
- Real local speaker diarization uses pyannote segmentation and 3D-Speaker embeddings, producing anonymous labels. No named-speaker recognition.

### Text (`crates/text`)

- Conservative filler removal retaining meaningful uses of “like”; draft-level `scratch that`; explicit `replace X with Y`; numbered-list commands; bounded camelCase/snake_case commands; Cursor/Windsurf `mention file … end file` references; developer jargon normalization.
- SQLite vocabulary and literal snippets. Exact `insert snippet NAME` bypasses the LLM and preserves bytes. Three matching explicit applied spoken/manual corrections promote learned entries. No passive monitoring of user typing; LLM rewrites do not train the dictionary.
- App bundle/window title are used locally to select prose/email/code/terminal style. Window titles are not sent to OpenAI.
- OpenAI Responses client with pooled HTTP, `store:false`, None/Light/Medium/High cleanup, strict deadline, and local fallback. Response parsing preserves code whitespace and rejects unusable/incomplete results. Audio is never uploaded. Expanded snippets bypass remote cleanup.

### Native platform (`crates/platform`)

- Rust FFI plus `native/platform.m`, a small Objective-C bridge for AppKit, Carbon, Accessibility, AVFoundation, Keychain, CoreGraphics, and ScreenCaptureKit. Minimum target macOS 13.3.
- Menu-bar app and nonactivating floating panel with timer, text preview, amplitude-driven width, opacity slider, Start/Stop, Copy, Retry, Cancel. Keep UI minimal until the user supplies design direction.
- Control–Option–Space hold/release shortcut; menu and button still toggle. Whole-word delete posts Option–Delete from the menu.
- Target capture via AX focused element plus frontmost process/bundle/title. Secure fields are refused. The app verifies the target, original text, and typed NSRange selection before insertion, so intervening typing/cursor changes do not overwrite user edits.
- AX selected-text insertion preferred; Unicode HID fallback for suitable single-line text. Inaccessible/protected fields fail safely. No automatic Return or clipboard replacement. Terminal multiline or unsafe multiline/tab fallback requires manual copy.
- Keychain key storage and native clipboard copying. Microphone and Accessibility permissions are required; Screen & System Audio Recording permission is required for meeting system audio. Do not silently grant privacy permissions for the user.

### Meetings (`src/recording.rs`, `src/summary.rs`)

- CLI system audio capture using ScreenCaptureKit, optionally mixed with microphone on a timestamp-aligned timeline; bounded queues, 250 ms playout, explicit late-audio failures, continuously persisted WAV. This is not a virtual microphone driver.
- Post-recording diarization and segmented STT write JSON. Optional summary failure preserves the completed transcript.
- Loopback-only Ollama summary adapter, structured decisions/action items with evidence, nullable assignees/deadlines, chunking and reduction. Default `qwen3:4b` at `http://127.0.0.1:11434`. Ollama/model are not installed or bundled here, and end-to-end summary quality is untested.

## Verification already completed

The latest hold-to-talk code passed all of the following immediately before pausing:

```sh
./scripts/cargo.sh fmt --all
./scripts/cargo.sh test --workspace --offline
./scripts/cargo.sh clippy --workspace --all-targets --offline -- -D warnings
./scripts/bundle.sh
git diff --check
```

**44 tests passed:** 7 root, 8 CLI subprocess, 10 audio, 3 platform, 16 text. Tests cover mock API behavior/deadlines/fallback, dictionary learning, snippets, corrections/list/code transforms, CLI persistence/errors, WAV/recovery safety, resampling, VAD, bounded callbacks, and timestamp mixing. No failures or Clippy warnings remain. Native UI was inspected and reached Ready on the preceding build. The latest shortcut change needs live testing.

Measured Parakeet result on the bundled 3.845-second English fixture, four CPU threads: 577 ms load, 262 ms first inference, 243 ms warm median across ten iterations, 245 ms warm p95, real-time factor 0.0632. Exact expected text was produced: “Ask not what your country can do for you, ask what you can do for your country.” Full CLI VAD transcription also succeeded. A hotword smoke test was approximately 253 ms. Optional Whisper turbo was approximately 1.90 seconds warm. Local diarization produced a valid segment on the short single-speaker fixture; `.runtime/meeting-smoke.json` exists.

These are isolated inference measurements, not microphone-to-insertion latency or a Wispr Flow comparison. Recovery records provide `first_preview_ms` and `stop_to_insert_ms` for actual device testing.

## Known limitations and follow-up priorities

1. First, live-test hold/release in a blank TextEdit document, then verify the final text lands in the intended field exactly once. Test releasing Space first and releasing modifiers first. The reported stuck timer prompted the latest fix but is not yet confirmed resolved on-device.
2. Verify focus safety and supported insertion in TextEdit, browser fields, Terminal/iTerm, and code editors. The initial inaccessible-field report may include real app compatibility gaps; do not assume every field supports AX.
3. After the user manually configures a key and the app is restarted, test real OpenAI cleanup, fallback, and elapsed stop-to-insertion time. Do not claim live API validation from mock tests.
4. Measure actual preview and final latency, hotword accuracy, whisper-mode capture, and code/list/correction commands with spoken input. No 500 ms end-to-end guarantee or measured superiority to Wispr Flow exists yet.
5. Validate actual meeting system+mic capture, long-session drift, Bluetooth latency, and multi-speaker/overlap diarization. No echo cancellation or clock-drift resampling exists. No virtual audio driver is implemented.
6. Language scope: Parakeet supports 25 languages; optional Whisper broadens coverage. The requested 100+ language guarantee, separate 1–2 second language router, and token-level code-switching are not implemented.
7. Pause punctuation is conservative model/VAD-based behavior, not a prosody model. The controller's 900 ms missing-period branch needs review because normal VAD endpointing occurs at 360 ms. Do not claim full acoustic punctuation support.
8. Whole-word deletion is a native menu action, without the requested accelerated global repeat hook. Editor file tags are syntactic `@path` transforms, without AX file-existence resolution. Developer jargon uses vocabulary/decoder bias, without acoustic fine-tuning.
9. No automatic retry/background dictation while paused. No notarization, Intel Mac validation, or broad macOS-version validation has been done.

## How to resume when asked

Read this file, `README.md`, `docs/features.md`, `docs/validation.md`, and `docs/functions.md`; inspect `git status` before editing. Use the function index to open only the file that owns the behavior. Do not rebuild/re-download everything just to restore context. The current bundle already contains the committed hold-to-talk change.

To reproduce the same development data environment, after the user requests resumption:

```sh
cd /Users/dhruv/BombayLabs/MicDrop
MICDROP_DATA_DIR="$PWD/.runtime" ./dist/MicDrop.app/Contents/MacOS/micdrop run
```

For normal app launch instead, `open /Users/dhruv/BombayLabs/MicDrop/dist/MicDrop.app` uses Application Support data. Make the chosen environment clear so previous recovery records are not mistaken for missing data. Source-only handoff recipients should run setup on their own Mac.

Use short progress updates and avoid unnecessary permission questions. Preserve the user's minimal-UI preference. Continue making focused Git commits, and distinguish implementation, automated verification, and actual device validation in reports.

</details>
