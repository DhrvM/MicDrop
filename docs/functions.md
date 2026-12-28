# Function index

Use this file to find the module that owns a behavior, then open that file. Do not load the whole tree to answer a localized question. Behavioral overviews live in [features](features.md), [audio](audio.md), [text](text.md), [platform](platform.md), and [validation](validation.md). See the [guide](guide.md) for setup and usage.

Crates:

| Crate | Path | Owns |
| --- | --- | --- |
| `micdrop` | `src/` | CLI, dictation session, config, recovery, meeting mix, Ollama summary |
| `micdrop-audio` | `crates/audio/` | Microphone, resampling, VAD, Parakeet/Whisper, diarization, WAV |
| `micdrop-text` | `crates/text/` | Spoken commands, dictionary, snippets, OpenAI cleanup |
| `micdrop-platform` | `crates/platform/` | AppKit panel, hotkey, Accessibility insertion, Keychain, system audio |

`crates/audio/src/lib.rs` and `crates/text/src/lib.rs` only re-export. `crates/platform/src/lib.rs` defines the shared action and update types, then re-exports the macOS bridge. On a non-macOS build the same names exist as failing stubs in `lib.rs`.

## Where to edit

| Change | Open |
| --- | --- |
| Hold Control–Option–Space, live field drafts, final range replacement, fallback insertion | `src/controller.rs` (`control`, `stop_session`, `final_write`, `append_transcript`) |
| A CLI subcommand or flag | `src/main.rs` (`Command`, `run`) |
| OpenAI key placeholder | `.env` (local) and `.env.example` (committed). Loaded by `config::load_project_env` |
| Config fields, defaults, `0700`/`0600` files | `src/config.rs` |
| Interrupted-dictation WAV and `record.json` | `src/recovery.rs` |
| `record` mixing of microphone and system audio | `src/recording.rs` (`Track`, `record`) |
| `meeting` diarized transcript assembly | `src/recording.rs` (`meeting`) plus `crates/audio/src/diarization.rs` |
| Local Ollama summary JSON | `src/summary.rs` |
| Microphone device, callback queue, overflow | `crates/audio/src/capture.rs` |
| 16 kHz resampling or whisper-mode gain | `crates/audio/src/dsp.rs` |
| Utterance endpointing or partial preview audio | `crates/audio/src/vad.rs` |
| Model load, hotwords, `transcribe` | `crates/audio/src/recognizer.rs` |
| WAV read/write used by CLI and recovery | `crates/audio/src/wav.rs` |
| Spoken commands, fillers, lists, casing, file tags, tone | `crates/text/src/transform.rs` |
| SQLite vocabulary, snippets, learned corrections | `crates/text/src/store.rs` |
| OpenAI Responses request, deadline, fallback | `crates/text/src/editor.rs` |
| Notch panel, menu, Carbon hotkey | `crates/platform/native/notch/NotchController.m` (`md_run_ui`, `md_update_ui`). `micdrop preview` opens it without a model. |
| Focus snapshot, AX insert, Unicode fallback, Option–Delete | `crates/platform/native/platform.m` (`md_snapshot_focus`, `md_inject_text`, `md_delete_word`) |
| Keychain item `com.bombaylabs.micdrop.openai` | `crates/platform/native/platform.m` (`md_keychain_*`) |
| ScreenCaptureKit system audio | `crates/platform/native/platform.m` (`md_system_audio_start`) |
| Rust wrappers around those native calls | `crates/platform/src/macos.rs` |

Action codes crossing the Objective-C bridge, defined in `action_callback`: `0` Toggle, `1` Copy, `2` Retry, `3` DeleteWord, `4` Quit, `5` SetOpacity, `6` Cancel, `7` Start, `8` Stop. Carbon key-down sends `7`; key-up sends `8`. The panel button sends `0` and still toggles.

---

## `src/main.rs`

CLI entry. `main` prints errors and exits `1`. `run` loads config, applies global `--config`, `--model-dir`, and `--cleanup`, then dispatches. With no subcommand it launches the app.

| Function | Use | Summary |
| --- | --- | --- |
| `main` | Process entry | Loads a project `.env`, parses `Cli`, and exits nonzero on failure. |
| `runtime` | One-off async work from the CLI | Builds a current-thread Tokio runtime. Also used by `recording::meeting`. |
| `run` | Every CLI invocation | Loads and validates config, then matches `Command`. |
| `output_json` | `benchmark`, `meeting`, `summarize` | Pretty-prints JSON, or writes it with `private_write` when `--output` is set. |
| `open_store` | Dictionary, snippet, and text commands | Ensures the data directory exists and opens `dictionary.sqlite`. |
| `context` | `transcribe --inject` and `recover retry --inject` | Copies bundle id and window title from a focus snapshot into `AppContext`. |
| `cleanup` | `text`, `transcribe --clean`, `recover retry` | Runs `TextEngine`, then optional OpenAI cleanup. Skips the network for snippets, `cleanup = none`, or a missing key. |
| `doctor` | `micdrop doctor` | Prints version, model directory, backend, Accessibility, key presence, cleanup deadline, data dir, and input devices. Does not record. |
| `transcribe_file` | `transcribe` and recovery retry | Reads a WAV, loads the recognizer with hotwords, segments with the default VAD, and joins utterance text. |
| `benchmark` | `micdrop benchmark` | Times model load, one cold pass, and warm median/p95. Scope is STT only. Iterations must be 1–100. |

Commands handled inside `run`, not separate functions: `config` (`path`, `show`, `init`), `key` (`set`, `clear`, `status`), `dictionary`, `snippet`, `recover` (`list`, `retry`, `purge`), `record`, `meeting`, `summarize`, `preview`. `preview` opens the notch panel with sample states and does not load a model (`src/preview.rs`). `key set` refuses a value that does not start with `sk-` or that has surrounding whitespace, then stores it through Keychain. `recover purge` and `audio_path` require a UUID.

---

## `src/controller.rs`

Dictation session. A controller thread owns the microphone, VAD, journal, and queues. A resident STT thread owns the model. A cleanup thread keeps only the latest draft.

Types private to this file: `EditJob`, `Edited`, `Work`, `SttEvent`, `Session`.

| Function | Use | Summary |
| --- | --- | --- |
| `level` | Map config to the text crate | `"none"`, `"medium"`, `"high"`, otherwise `Light`. |
| `recognizer_options` | Build STT options from config | `backend = whisper` selects Whisper; anything else is Parakeet. Copies model dir, threads, and language. |
| `api_key` | Decide whether remote cleanup is available | `OPENAI_API_KEY` if it is a real key, otherwise the Keychain item. `sk-placeholder` and the other placeholder strings count as unset. |
| `editor` | Construct the cleanup client at worker start | `None` when no key exists or `OpenAiEditor::new` fails. Timeout comes from config; other `OpenAiConfig` fields stay at their defaults. |
| `engine` | Rebuild local transforms | Loads the current vocabulary and snippets into a new `TextEngine`. Called at launch and at each dictation start. |
| `launch` | `micdrop run` and the default command | Spawns the controller thread, runs the AppKit loop on the main thread, then sends `Quit` and joins. |
| `start_stt` | Process lifetime | Loads Parakeet or Whisper once. Reloads only when a job's hotword list differs. Emits `Ready`, `Failed`, or `Text`. Bounded queue of 2. |
| `start_editor` | Process lifetime | Watch channel of `EditJob`. A newer job cancels the in-flight request. Protected snippets, `None`, and empty drafts skip the network. |
| `queue_segment` | Final VAD utterances only | Increments `pending` and enqueues samples. Previews do not use this. |
| `stop_session` | Shortcut release, toggle stop, cancel, max duration, failure | Drops the microphone so callbacks stop, drains queued frames into the journal and VAD, flushes the tail utterance, marks the journal `processing`. |
| `hotwords` | Parakeet decoder bias | Canonical written forms, sorted, deduped, truncated to 512. Drops phrases over 256 bytes or containing NUL, newline, `/`, or `:`. Whisper returns an empty list. |
| `control` | The session state machine | Handles `UserAction`, pumps the mic, requests a preview at most every 700 ms, inserts once when stopped and the latest revision has been edited, records explicit corrections, updates the panel about every 50 ms. |
| `append_transcript` | Join utterance text into the raw draft | Trims, inserts a space, and if the chunk has no terminal punctuation adds `.` at a pause of at least 900 ms or `,` at 350 ms. Callers pass `0` in code, terminal, and `cleanup = none`. |

`control` details worth knowing before editing it:

- `Start` is the hotkey press. `Stop` is the release. `Toggle` is the panel button and menu. `Retry` re-reads the newest recoverable WAV and does not open the microphone.
- Partials update the panel only. They do not consume audio, bump `revision`, or queue cleanup.
- A completed utterance runs local `TextEngine::process`, then posts an `EditJob`. Insertion waits until `pending == 0` and `edited.revision` matches.
- Insertion uses the focus snapshot taken at start. Failure keeps the journal for Copy or Retry.
- Dictionary learning runs `extract_corrections` once per original completed session. Retries set `is_retry` and skip learning.
- Cancel and Quit stop the mic and mark the journal failed so the audio remains retryable.

Test: `pauses_only_fill_missing_punctuation`.

---

## `src/config.rs`

`Config` is the TOML schema (`deny_unknown_fields`). Defaults: Parakeet, 4 threads, light cleanup, `gpt-4.1-mini`, 1500 ms timeout, opacity 0.92, 900 s max dictation, no successful-audio retention, Ollama `http://127.0.0.1:11434` and `qwen3:4b`.

| Function | Use | Summary |
| --- | --- | --- |
| `Config::default` | Missing config file | Fills the fields above. Model dir is under the data directory. |
| `data_dir` | Every path under user data | `MICDROP_DATA_DIR`, otherwise `~/Library/Application Support/MicDrop`, otherwise `.runtime`. |
| `default_path` | CLI when `--config` is omitted | `data_dir()/config.toml`. |
| `load_project_env` | Startup, from `main` | Finds `.env` by walking up from the executable, then the working directory. Sets variables that are not already in the environment. `MICDROP_SKIP_DOTENV` skips this. |
| `configured_api_key` | `api_key` | Trims the value and returns `None` for an empty string or a known placeholder such as `sk-placeholder`. |
| `Config::load` | Startup | Parses TOML when the file exists; otherwise uses defaults. Always validates. |
| `Config::validate` | Load, save, and CLI overrides | Backend `parakeet` or `whisper`. Cleanup `none`/`light`/`medium`/`high`. Threads 1–32. Opacity 0.2–1.0. Cleanup timeout 100–30000 ms. Max recording 1–14400 s. |
| `Config::save` | `config init` and opacity slider | Validates, creates a private parent if needed, writes mode `0600`. |
| `private_dir` | New data, recovery, and config directories | No-op for an empty path. Refuses a non-directory. Creates missing directories mode `0700` and does not chmod an existing parent. |
| `private_write` | Config, recovery JSON, meeting JSON, WAV placeholder | Creates or truncates mode `0600` and `sync_all`s. |

Tests: `rejects_invalid_runtime_bounds_and_unknown_keys`, `config_does_not_change_existing_parent_permissions`, `placeholder_api_key_is_unset_and_env_file_parses`.

---

## `src/recovery.rs`

One UUID directory per dictation: `audio.wav` plus atomically replaced `record.json`. `Record` holds status, raw and final text, error, durations, `first_preview_ms`, and `stop_to_insert_ms`. `needs_retry` is true for `recording`, `processing`, or `failed` when `audio_seconds > 0`.

| Function | Use | Summary |
| --- | --- | --- |
| `Record::needs_retry` | Startup notice and the Retry action | Status plus nonzero audio. `completed` and `recovered` are not retryable. |
| `mark_recovered` | After a successful in-app retry | Requires a UUID. Sets status `recovered`, stores the text, clears the error, and deletes audio unless `retain_audio`. |
| `Journal::create` | Start of a dictation or retry | Private session dir, empty WAV upgraded to a 16 kHz PCM16 writer, initial `recording` record. |
| `Journal::append_audio` | Each mic frame and retry audio | Clamps to `i16`, updates `audio_seconds`, and flushes the WAV plus JSON about once per second. |
| `Journal::stop` | After the mic is drained | Finalizes the WAV writer and sets status `processing`. |
| `Journal::persist` | Checkpoints | Writes `record.json.tmp` then renames it over `record.json`. |
| `Journal::fail` | Cancel, crash-style close, capture or insert failure | Stops, sets `failed` and the error string. Audio stays. |
| `Journal::complete` | Successful insert | Stops, sets `completed` and final text, then deletes the WAV unless `retain_audio`. |
| `list` | Startup, Retry, `recover list` | Reads every `record.json`, skips corrupt files, newest `created_at` first. |
| `audio_path` | Retry and `recover retry` | Rejects a non-UUID (including `../`) and a missing WAV. |

Test: `failed_audio_round_trips_and_completion_purges_it`.

---

## `src/recording.rs`

CLI meeting capture and post-hoc transcription. `Track` is a private per-source timeline of mono 16 kHz samples.

| Function | Use | Summary |
| --- | --- | --- |
| `Track::push` | Place one buffer on the shared clock | End timestamp minus length is the start. Gaps of 2 ms or less are snapped. Audio that ends before 0 is dropped. More than 20 ms of lateness, or a gap over 2 seconds, returns an error instead of shifting later speech. |
| `Track::next` | Pull the next output sample | Advances the cursor. Missing samples are silence. |
| `timestamp` | Convert `Instant` to a sample index | Samples relative to recording start, negative if the buffer began before `origin`. |
| `mic_event` | One microphone callback | Frames go to the mic track. Errors and overflows fail the recording. |
| `record` | `micdrop record` | Duration 1–14400 s. Refuses an existing output and `--with-mic` without `--system`. Starts ScreenCaptureKit before the microphone. Mixes with a 250 ms playout delay, writes continuously, and still finalizes the WAV if capture fails. Ctrl-C stops. |
| `write_until` | The mix loop | Sums mic and desktop through `end`. Halves the sum when both sources are active. |
| `meeting` | `micdrop meeting` | Diarizes, transcribes each speaker span in 30 s chunks, writes JSON before the optional summary, and keeps the transcript if Ollama fails. |

Tests: `timestamps_preserve_gaps_and_trim_pre_recording_audio`, `late_audio_is_reported_instead_of_shifting_the_timeline`.

---

## `src/summary.rs`

`MeetingSummary` is `summary`, `decisions`, and `action_items`. `ActionItem` is `task`, nullable `assignee` and `deadline`, and `evidence`.

| Function | Use | Summary |
| --- | --- | --- |
| `summarize` | `summarize` and `meeting --summarize` | Requires a nonempty transcript and a loopback Ollama URL (`localhost`, `127.0.0.1`, or `::1`). Chunks at 12,000 characters, then reduces until one chunk fits. No redirects. 180 s client timeout. |
| `generate` | One Ollama `/api/generate` call | Structured JSON schema, `think: false`, temperature 0.1. The prompt is untrusted transcript text. Parses `response` into `MeetingSummary`. |
| `split_text` | Chunking without dropping characters | Splits on the last space or newline at the limit, or on a character boundary when a token is longer than the limit. |

Test: `splitting_keeps_all_unicode_evidence`.

---

## `crates/audio`

`SAMPLE_RATE` is 16,000. Public re-exports: `input_devices`, `AudioFrame`, `CaptureEvent`, `CaptureOptions`, `Microphone`, `diarize`, `SpeakerSegment`, `resample`, `AutomaticGainControl`, `Backend`, `Recognizer`, `RecognizerOptions`, `Transcript`, `Pause`, `Segmenter`, `Utterance`, `VadConfig`, `read_wav`, `write_wav`.

### `crates/audio/src/capture.rs`

`CaptureOptions` is an optional device name and `whisper_mode`. `AudioFrame` is mono 16 kHz samples, RMS, and `captured_at` at the end of the buffer. `CaptureEvent` is `Frame`, `Error`, or `Overflow`.

| Function | Use | Summary |
| --- | --- | --- |
| `Microphone::start` | Open the default or named input | CPAL callback converts to mono, resamples, optionally applies AGC, and `try_send`s on a 256-slot queue. A full queue counts dropped samples and never blocks the callback. |
| `Microphone::receiver` | Controller and `record` loops | Borrow the event receiver. |
| `Microphone::dropped_samples` | Diagnostics | Cumulative dropped 16 kHz samples. |
| `Microphone::stop` | End of dictation or recording | Drops the stream first, then drains the queue and appends one overflow event if drops were not yet reported. The sinc look-ahead is discarded. |
| `input_devices` | `doctor` | Names from the default CPAL host. |
| `build_stream` | Private callback setup | Supports `f32`, `f64`, `i16`, `i32`, and `u16`. Downmixes, clamps non-finite samples to 0, stamps the buffer end from CoreAudio latency, and reports stream errors without blocking. |

### `crates/audio/src/dsp.rs`

| Function | Use | Summary |
| --- | --- | --- |
| `Resampler::new` | Streaming rate conversion | Windowed sinc, radius 24, cutoff 0.94 of the Nyquist ratio. Equal rates pass through. |
| `Resampler::push` | Each capture callback | Emits samples whose kernel is fully buffered. State persists across callbacks. |
| `resample` | Whole-file conversion, including `read_wav` | One-shot wrapper. Pads the tail and truncates to the expected output length. |
| `rms` | Level meter and VAD | Root-mean-square. Empty input is 0. |
| `AutomaticGainControl::process` | `whisper_mode` only | Targets RMS 0.07, gain 1–12, noise gate under 0.0005, `tanh` limiter. Does not change the acoustic model. |

Tests: `resampling_preserves_duration_and_voice_frequency`, `callback_boundaries_do_not_change_resampling`, `downsampling_rejects_aliases`, `whisper_gain_does_not_amplify_silence`.

### `crates/audio/src/vad.rs`

`VadConfig` defaults: threshold 0.008, 360 ms endpoint, 120 ms short pause, 80 ms minimum speech, 160 ms pre-roll, 12 s maximum utterance. Frames are 20 ms (320 samples). `Utterance` carries samples, trailing `pause_ms`, internal `pauses`, and `forced` for a max-length or manual flush.

| Function | Use | Summary |
| --- | --- | --- |
| `Segmenter::new` | One segmenter per session | Clamps threshold, endpoint, max length, pre-roll, and minimum speech. |
| `Segmenter::is_active` | Whether speech is open | True after two voiced onset frames until `finish`. |
| `Segmenter::preview` | Live hypothesis | Clones the current buffer after 160 ms of voiced audio. Does not consume it. |
| `Segmenter::push` | Incoming 16 kHz audio | Non-finite samples become 0. Returns zero or more completed utterances. |
| `Segmenter::process_frame` | One 20 ms frame | Hysteresis at 0.65× threshold while active. Records short pauses. Ends on endpoint silence or max length. |
| `Segmenter::finish` | Close an utterance | Drops trailing silence except 80 ms. Discards clips shorter than `min_speech_ms`. |
| `Segmenter::flush` | Stop or end of file | Forces the active utterance, including leftover samples. Clears a non-active tail. |

Tests: `preserves_preroll_and_short_pause_until_endpoint`, `ignores_clicks_and_emits_manual_stop`, `partial_preview_does_not_consume_final_audio`, `bounds_long_running_speech`. Helper `speech` builds a synthetic tone.

### `crates/audio/src/wav.rs`

| Function | Use | Summary |
| --- | --- | --- |
| `read_wav` | CLI transcribe, benchmark, meeting, retry | PCM integer or float WAV to mono 16 kHz. Rejects a bad header, a truncated frame, or a non-finite sample. |
| `write_wav` | Standalone PCM16 save | Mono 16 kHz `i16`. Rejects non-finite samples. The recovery journal uses `hound` directly instead. |

Test: `waveform_roundtrip_preserves_pcm`.

### `crates/audio/src/recognizer.rs`

`Backend` is `Parakeet` or `Whisper`. `Transcript` is text, tokens, timestamps, `inference_ms`, `audio_seconds`, and an optional language. Token-level language id is not exposed; only an explicit Whisper language is copied through.

| Function | Use | Summary |
| --- | --- | --- |
| `Recognizer::load` | Benchmark and meeting transcription | `load_with_hotwords` with an empty list, so Parakeet stays on greedy search. |
| `Recognizer::load_with_hotwords` | Resident dictation worker and `transcribe` | CPU provider. Up to 512 hotwords, each ≤256 bytes, no NUL, newline, `/`, or `:`. Nonempty hotwords switch Parakeet to modified beam search, BPE vocab, score 2.5, four active paths. Whisper rejects decoder hotwords. Missing model files fail before native init. |
| `Recognizer::transcribe` | One utterance or benchmark buffer | Empty audio returns empty text. Refuses non-finite samples and buffers longer than 10 minutes. Uses per-call hotwords when the recognizer was loaded with them. |
| `model_file` | Parakeet filenames | First existing candidate, preferring the names passed in order (`*.int8.onnx` before `*.onnx`). |
| `checked_path` | Model paths passed to sherpa-onnx | Requires UTF-8 and rejects NUL. |
| `find_whisper_file` | Whisper encoder, decoder, tokens | Picks `*.int8.onnx` ahead of `*.onnx` for encoder and decoder. |

Test: `missing_models_fail_before_native_initialization`.

### `crates/audio/src/diarization.rs`

`SpeakerSegment` is `start_seconds`, `end_seconds`, and an anonymous 1-based `speaker`.

| Function | Use | Summary |
| --- | --- | --- |
| `diarize` | `meeting` and the `diarize` example | Loads pyannote segmentation and `embedding.onnx` from the model directory. `num_speakers` of `None` asks the clusterer to estimate; `Some` must be 1–100. Requires 16 kHz. Drops non-finite or inverted segments. Labels are cluster ids, not names. |

### Examples

| Function | File | Summary |
| --- | --- | --- |
| `main` | `crates/audio/examples/transcribe.rs` | `MODEL_DIR AUDIO.wav [whisper]`. Optional `MICDROP_HOTWORDS`. Prints text and two inference passes. |
| `main` | `crates/audio/examples/diarize.rs` | `DIARIZATION_MODEL_DIR AUDIO.wav [NUM_SPEAKERS]`. Prints anonymous speaker spans. |

---

## `crates/text`

Public surface: `EditOutcome`, `OpenAiConfig`, `OpenAiEditor`, `Snippet`, `Store`, `VocabularyEntry`, `extract_corrections`, `AppContext`, `CleanupLevel`, `DraftBuffer`, `ProcessedText`, `TextEngine`, `Tone`, `Error`, `Result`.

`CleanupLevel` is `None`, `Light`, `Medium` (default for the enum), `High`. The app config default is the string `"light"`, mapped in `controller::level`. `Tone` is `Plain`, `Chat`, `Email`, `Code`, `Terminal`.

### `crates/text/src/transform.rs`

`AppContext` is bundle id plus window title. `ProcessedText` is the transformed string and `snippet_expanded`. `DraftBuffer` is an optional raw accumulator; the controller keeps its own `Session.raw` and does not use this type.

| Function | Use | Summary |
| --- | --- | --- |
| `AppContext::tone` | Style selection | Terminal, then code editors, then mail or a Gmail title, then chat apps, otherwise plain. Matching is a lowercase substring of the bundle id. |
| `AppContext::preserves_whitespace` | Pause punctuation and filler policy | True for code and terminal. |
| `DraftBuffer::append` | Optional raw accumulation | Inserts a space only between non-whitespace boundaries. |
| `DraftBuffer::raw` / `clear` | Read or reset that buffer | No transforms. |
| `TextEngine::new` | Build from the store | Drops empty spoken keys, sorts longest-first, compiles one alternation regex. |
| `TextEngine::process` | Every preview and final draft | Replays the whole raw string. Exact `insert snippet NAME` returns the body and sets `snippet_expanded`. Otherwise: backtrack, numbered lists, vocabulary, then code/terminal identifier commands or filler removal. |
| `strip_prefix_ascii` | Snippet invocation | Case-insensitive ASCII prefix, without requiring the remainder to be empty. |
| `commands` | `scratch that` and `replace X with Y` | Cached regex. Replace phrases stop at `.!?` or newline. |
| `backtrack` | Apply those commands | Returns only the rewritten text. |
| `extract_corrections` | Learning after a successful insert | Explicit replacements whose prior phrase matched a whole word. Call on raw STT text, once per original session. |
| `replay_commands` | Shared by backtrack and extract | `scratch that` deletes the previous clause. A replace that does not match is left as spoken text and is not learned. |
| `list_commands` / `format_numbered_list` | `start numbered list`, `next point`, `end list` | `next point` and `end list` do nothing outside an open list. |
| `trim_spaces_end` | List item boundaries | Drops trailing spaces and tabs before inserting a newline. |
| `has_word_boundaries` | Vocabulary and replacements | Unicode word characters, not ASCII-only edges. |
| `replace_mappings` | One vocabulary pass | A replacement is not scanned again, so mappings do not cascade. |
| `remove_fillers` | Light cleanup outside code | Removes `um`, `uh`, and `erm`. Keeps `like`. |
| `format_identifiers` | Code and terminal only | `camel case … end name` and `snake case … end name`. |
| `developer_jargon` | Code and terminal prose | Fixed spellings for Kubernetes, Neovim, Rust, TypeScript, JavaScript, PostgreSQL, and GitHub. Skipped when the draft already contains code punctuation. |
| `file_tags` | Cursor and Windsurf only | `mention file PATH end file` becomes `@PATH`. Does not check that the file exists. |

Tests cover filler removal, scratch-that, whole-word replace, learning evidence, lists, Unicode vocabulary, literal snippets, identifier commands, and tone routing. `plain` is the test helper.

### `crates/text/src/store.rs`

SQLite tables `vocabulary` (`manual` or `learned`), `snippets`, and `corrections`. File mode `0600` on Unix. No credentials belong here.

| Function | Use | Summary |
| --- | --- | --- |
| `Store::open` | App and CLI | Creates the parent if needed, forces `0600`, then `initialize`. |
| `Store::in_memory` | Tests | Same schema without a file. |
| `Store::initialize` | Both openers | WAL, 2 s busy timeout, create tables. |
| `set_vocabulary` | `dictionary add` | Upserts a manual mapping. Manual wins over later learned updates. |
| `remove_vocabulary` | `dictionary remove` | True if a row was deleted. |
| `vocabulary` | Engine rebuild and hotwords | Longest spoken form first. |
| `set_snippet` | `snippet add` and `snippet import` | Upserts the body, including whitespace. |
| `remove_snippet` / `snippets` | `snippet remove` and `snippet list` | Delete by normalized trigger, or list in trigger order. |
| `record_correction` | `dictionary learn` and successful insert | Three matching observations promote a learned row. A conflicting corrected value deletes the old streak. Returns whether the vocabulary row changed. Identical spoken and written is a no-op. |
| `normalized_key` | Spoken forms and snippet names | Trim, require 1–512 bytes, lowercase. |
| `validate_value` | Written forms and snippet bodies | 1–1,000,000 bytes. Not trimmed, so snippet whitespace survives. |

Tests: `promotes_only_repeated_explicit_corrections_and_respects_manual_entries`, `conflicting_correction_resets_evidence`, `snippets_round_trip_whitespace_and_quotes`.

### `crates/text/src/editor.rs`

`OpenAiConfig` defaults: `gpt-4.1-mini`, 1800 ms timeout, 4096 max output tokens. The controller overrides the timeout from config (default 1500 ms) and leaves the token cap at 4096. `EditOutcome` is text, `used_llm`, `fallback_reason`, and `elapsed_ms`.

| Function | Use | Summary |
| --- | --- | --- |
| `OpenAiEditor::new` | Cleanup worker and tests | Bearer header marked sensitive. No redirects. Endpoint `https://api.openai.com/v1/responses`. |
| `OpenAiEditor::from_env` | Direct env construction | Reads `OPENAI_API_KEY`. The app uses `controller::api_key` instead, so Keychain works. |
| `OpenAiEditor::cleanup` | One draft revision | No call for `None`, empty text, or drafts over 32 KB. `store: false`, no tools, no history. Sends the derived tone instructions and the transcript, not the window title or bundle id. Timeouts, HTTP errors, refusals, incomplete or empty output, and expansions over 4× plus 256 bytes return the local text with a reason. |
| `instructions` | The system prompt | Level-specific edit policy plus tone. Tells the model the input is untrusted dictated text. |
| `parse_response` | Responses API body | Requires `status == completed`, walks `output` for assistant `output_text`, and rejects refusals. Does not trim, so code whitespace stays. |

Tests: `parses_typed_output_without_trimming_code_or_assuming_first_item`, `api_uses_store_false_and_does_not_send_window_title`, `deadline_and_http_failures_preserve_local_transcript`, `none_skips_network_completely`. `mock_server` is the local HTTP fixture.

---

## `crates/platform`

`UserAction`: `Toggle`, `Start`, `Stop`, `Copy`, `Retry`, `DeleteWord`, `Quit`, `Cancel`, `SetOpacity(f64)`.

`UiUpdate`: `recording`, `busy`, `elapsed_seconds`, `rms`, optional `transcript`, optional `error`, optional `opacity`. `None` transcript or error leaves that control unchanged on the native side only when the pointer is null; the controller usually sends a full state. `SystemAudioFrame` is mono samples plus `captured_at`.

On macOS, `lib.rs` re-exports `macos.rs`. Elsewhere, `run_ui`, `snapshot_focus`, `inject_text`, `delete_word`, `copy_to_clipboard`, `keychain_*`, `request_microphone_permission`, and `SystemAudioCapture` return an error, and `accessibility_granted` is false. `unsupported` is that shared error.

### `crates/platform/src/macos.rs`

Rust side of the bridge. `TargetSnapshot` is pid, bundle id, window title, and a retained native AX target. `run_ui` must be called once on the main thread.

| Function | Use | Summary |
| --- | --- | --- |
| `take_string` | C string returns | Copies and `md_free`s. Null becomes empty. |
| `native_result` | Map `0`/`1` plus an error string | Failure with an empty message becomes "Native macOS operation failed". |
| `cstring` | Text sent into C | Rejects an embedded NUL. |
| `action_callback` | UI and hotkey into Rust | Decodes the integer action codes listed at the top. Swallows a closed channel. |
| `poll_callback` | 50 ms AppKit timer | Applies at most 128 queued `UiUpdate`s per tick so the meter cannot stall the run loop. |
| `run_ui` | `controller::launch` | Blocks in `md_run_ui` until Quit. |
| `snapshot_focus` | Start of dictation, inject, delete-word | Captures the focused element before audio work begins. |
| `inject_text` | The single final insert | Empty text is success. Otherwise `md_inject_text`. |
| `delete_word` | Menu command | Option–Delete after the native target check. |
| `copy_to_clipboard` | Copy button, menu, and CLI `--copy` | General pasteboard. |
| `accessibility_granted` | `doctor` and dictation start | `prompt` shows the system dialog when true. |
| `request_microphone_permission` | Before opening the mic | `1` granted, `0` denied, negative with an error string on timeout or a missing usage description. |
| `keychain_set_api_key` / `get` / `delete` | `micdrop key` and `api_key` | Generic password, service `com.bombaylabs.micdrop.openai`, account `api-key`. Get returns `Ok(None)` when absent. |
| `system_audio_frames` | ScreenCaptureKit callback | Copies samples out of the native buffer. Drops empty, oversized, or non-finite timestamps. A full queue reports missing audio and does not block. |
| `system_audio_failure` | Native stream errors | Forwards the C string on the error channel. |
| `SystemAudioCapture::start` | `record --system` | Requests the OS permission prompt via the native side. Queues: 512 frames, 16 errors. |
| `take_receiver` / `take_error_receiver` | Once each, before the mix loop | Error if called twice. |
| `SystemAudioCapture::stop` | End of recording, and `Drop` | Idempotent. Drains callbacks before the Rust context is freed. |

Tests: `audio_callback_owns_samples_after_native_buffer_is_reused`, `audio_queue_overflow_is_reported_without_blocking_callback`, `foreign_callbacks_ignore_empty_or_invalid_buffers`.

`crates/platform/build.rs` `main` compiles `native/platform.m` and the controller and waveform in `native/notch/` with ARC, blocks, and macOS 13.3, then links AppKit, Foundation, ApplicationServices, AVFoundation, Security, Carbon, ScreenCaptureKit, CoreMedia, and AudioToolbox.

### `crates/platform/native/platform.m`

Objective-C bridge. Rust should call the `md_*` entry points rather than duplicate AppKit code.

Panel and hotkey in `native/notch/NotchController.m` (drawing in `WaveformView.m`)

| Function | Use | Summary |
| --- | --- | --- |
| `fail` | Every native error | `strdup`s a message into the caller's `char **`. |
| `md_free` | Release strings and pointers returned to Rust | `free`. |
| `MDPanel canBecomeKeyWindow` / `canBecomeMainWindow` | Keep the HUD from stealing focus | Both return `NO`. |
| `hotkeyHandler` | Control–Option–Space | Key code 49 with control and option. Pressed calls action `7`, released calls action `8`. Ignores other hotkey ids. |
| `label` / `button` | Panel construction | Non-editable text field, or a rounded button. |
| `applicationDidFinishLaunching:` | Menu bar and notch chrome | Status item, dictation menu, pure black side wings, white audio mark on the menu-bar text line, dropdown only while active, 50 ms poll timer. |
| `tick:` | Poll Rust | Calls the poll function. |
| `toggle:` `copy:` `retry:` `cancel:` `deleteWord:` | Panel and menu | Actions 0, 1, 2, 6, 3. |
| `showPanel:` | Show / hide menu item | Local only. Does not notify Rust. |
| `resizePreview:` | Preview width slider | Resizes the detailed panel for this preview session only. |
| `quit:` | Quit menu | Action `4`, then stops NSApp. |
| `md_run_ui` | Start the shell | Must be the main thread. Accessory activation policy. Only production registers the hotkey. Preview uses a dedicated control window. Runs NSApp, then tears down the timer, panel, status item, and hotkey. |
| `md_update_ui` | Apply `UiUpdate` | Status, timer, preview, and button enablement. Keeps activity compact until hover, manual expansion or a fresh error. Respects hidden chrome. |

Focus and insertion. `MDTarget` retains the AX element, pid, bundle, selection range, and original field value.

| Function | Use | Summary |
| --- | --- | --- |
| `attribute` | Read one AX attribute | Nil on failure. |
| `selectedRange` | Capture and re-check the caret | Reads `AXSelectedTextRange`. |
| `secureElement` | Password and protected content | Role, subrole, or `AXProtectedContent`. |
| `focusedElement` | Focused control of a pid | The focused UI element, or NULL. |
| `validateTarget` | Before every insert or delete | Accessibility must be trusted, the frontmost app and bundle must match, and the same element must still be focused and non-secure. |
| `md_snapshot_focus` | Rust `snapshot_focus` | Refuses self-focus, a missing text-like element, and secure fields. Accepts text field, text area, combo box, a settable selected-text attribute, or a readable selection. Copies pid, bundle, and window title. |
| `md_release_snapshot` | `Drop` for `NativeSnapshot` | `CFRelease`. |
| `terminalTarget` | Multiline guard | Terminal, iTerm, Warp, Alacritty, Kitty, Ghostty, WezTerm. |
| `md_inject_text` | Final insert | Revalidates focus. If the selection or field value changed since capture, refuses. Multiline terminals are refused. Control characters other than newline, CR, and tab are refused. Prefers `AXSelectedText`. Otherwise posts modifier-free Unicode HID events in chunks of at most 20 UTF-16 units, rechecking the target each chunk. No Return key. Multiline or tabbed text without AX is left for Copy. |
| `md_delete_word` | Menu "Delete previous word" | Validates, then posts Delete (key code 51) with the Option flag. |
| `md_copy_text` | Clipboard | Clears the general pasteboard and writes a string. |
| `md_accessibility_granted` | Trust check | `AXIsProcessTrustedWithOptions`. Nonzero `prompt` may show the system prompt. |
| `md_microphone_permission` | AVFoundation auth | Returns 1, 0, or -1. Prompts only when `NSMicrophoneUsageDescription` is present. 120 s timeout. |
| `keyQuery` / `keychainError` | Shared Keychain query | Service and account above. Errors include the OSStatus string. |
| `md_keychain_set` | Store or replace the key | Update, or add with `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly` if missing. |
| `md_keychain_get` | Read the key | NULL and no error when the item is absent. |
| `md_keychain_delete` | `key clear` | Success if the item is already gone. |

System audio. `MDAudioCapture` is the `SCStream` delegate.

| Function | Use | Summary |
| --- | --- | --- |
| `stream:didStopWithError:` | Unexpected stream end | Forwards the localized error unless stop already cancelled the capture. |
| `stream:didOutputSampleBuffer:ofType:` | Audio buffers | Requires mono float32 at 16 kHz. Converts the host-clock presentation time to a delivery lag and calls the frames callback. |
| `md_system_audio_start` | Begin system capture | Calls `CGRequestScreenCaptureAccess` when not yet allowed. Captures the first display's audio, excludes this process, 16 kHz mono, tiny video frame because the API is display-based. 30 s start timeout. This is not a virtual microphone. |
| `md_system_audio_stop` | End system capture | Nulls callbacks on the serial queue before returning, even if stop times out at 10 s. |

---

## `tests/cli.rs`

Subprocess tests. Each case gets `MICDROP_DATA_DIR` under a temp `Sandbox` and no `OPENAI_API_KEY`. They do not touch Keychain, the network, the microphone, the clipboard, Accessibility, or a real model.

| Function | Summary |
| --- | --- |
| `Sandbox::new` / `run` / `success` / `json` | Isolated data dir and CLI invocation. `Drop` deletes the temp root. |
| `config_commands_initialize_an_isolated_private_configuration` | `config init`, `path`, and `show`. |
| `global_cleanup_flags_work_on_either_side_of_the_text_subcommand` | Global `--cleanup` ordering. |
| `vocabulary_survives_process_boundaries_and_respects_word_boundaries` | Dictionary add/list across processes. |
| `explicit_learning_accumulates_across_cli_invocations` | `dictionary learn` promotion. |
| `imported_snippets_keep_literal_code_and_expand_only_by_exact_invocation` | `snippet import` and the text command. |
| `local_command_examples_backtrack_format_lists_and_handle_editor_identifiers` | Spoken commands through `text`. |
| `recovery_is_initially_empty_and_rejects_path_traversal` | `recover list` and a non-UUID purge. |
| `transcribe_with_missing_models_fails_gracefully_without_partial_json` | Missing model directory. |
