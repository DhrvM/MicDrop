# MicDrop reliability, speed, and feature completion plan

Date: October 16, 2026. This is an implementation plan, not a claim that the proposed improvements have shipped.

## 1. Recommendation

Keep MicDrop's Rust/native macOS architecture, local Parakeet default, OpenAI cleanup, and the user's notch/logo/cursor-halo design. The next milestone should be dependable daily dictation: reliably start and stop, preserve intended text, deliver into the correct field once, and retain recoverable output when delivery is uncertain. More models and meeting features should follow those foundations.

OpenWhispr is most useful as a collection of engineering lessons and regression scenarios. Its lifecycle handling, microphone recovery, model management, cleanup validation, and meeting pipeline provide concrete references. Its Electron frontend, cloud services, multi-provider breadth, and agent features are not prerequisites for our application. Its source is not evidence that it is faster or more accurate on this Mac.

Three decisions guide the plan:

1. **Treat transcription, cleanup, and delivery as separate outcomes.** A successful decode does not prove a successful insertion. An unsuccessful insertion can still have modified the document.
2. **Make live dictation a qualified capability.** Preserve the existing live-range implementation, but enable it only where range ownership, selection behavior, and cancellation are proven. Offer polished final insertion and copy-only behavior elsewhere.
3. **Optimize measured delay without sacrificing fidelity.** Fix queueing, repeated decoding, and release-only cleanup costs before assuming a different model or transport will achieve 500 ms.

## 2. Audit baseline and boundaries

### Sources inspected

- MicDrop commit `225d612`, full SHA `225d612ec0d081b7ac1a4b3fb93bd23e98494fb2`, plus the working-tree changes present during this review.
- OpenWhispr [commit `3577e5c`](https://github.com/OpenWhispr/openwhispr/commit/3577e5c9b2b06f7667a4b9d489935addba488341), full SHA `3577e5c9b2b06f7667a4b9d489935addba488341`, dated October 16, 2026. Upstream references below are pinned to this revision.
- Three read-only audits covered platform/delivery, audio/meetings, and text/cleanup. Upstream was inspected as source; its application, installers, and tests were not executed.

The working tree includes user changes in `crates/platform/native/platform.m`, `docs/platform.md`, and `docs/functions.md`, plus an `experiments/` directory and logo/animation assets. Those are existing work, not changes made by this review. They must be preserved and reconciled deliberately when implementation starts.

### Checks performed for this plan

- Current workspace: **46 tests passed**: 9 root, 8 CLI, 10 audio, 3 platform, 16 text.
- Strict workspace Clippy and formatting checks passed. Mock HTTP tests ran with loopback access; they made no live OpenAI call.
- Two deterministic text defects were reproduced through the current debug CLI using an isolated temporary data directory, without microphone capture, insertion, or remote cleanup:

| Context | Input | Actual output |
| --- | --- | --- |
| Terminal | `git checkout rust` | `git checkout Rust` |
| VS Code | `let message = "scratch that";` | `";` |

- No live dictation, new native visuals, actual meeting capture, credential setup, or live OpenAI cleanup was verified during this audit.
- The earlier Parakeet result remains a useful baseline: 243 ms warm median for one 3.845-second English fixture. It excludes microphone startup, preview scheduling, endpointing, cleanup, and delivery. It is neither a representative accuracy benchmark nor a Wispr Flow comparison.

### Important changes since the original handoff

The current controller writes locally processed STT previews into compatible AX fields. It no longer waits until the end for every insertion. OpenAI cleanup now runs once after release and after final STT jobs complete (`src/controller.rs:847`). Therefore the original claims of speculative cleanup do not describe the current execution path. Native UI preview mode is simulated and proves neither speech recognition nor live document mutation.

Use these evidence categories throughout implementation:

- **Reproduced defect:** observed with a deterministic test or actual device interaction.
- **Confirmed code-path gap:** directly present in the implementation, but real-world frequency is not measured.
- **Validation gap:** implemented behavior whose correctness has not been demonstrated on real targets.
- **Proposed improvement:** a design to evaluate, not a discovered defect.

## 3. What to preserve

- Resident local recognizer; no Python server or cloud speech dependency.
- Generation/revision checks that reject stale STT and cleanup results.
- Bounded capture channel, explicit overflow reporting, and stop/drain ordering.
- Tracked AX field/range checks, secure-field rejection, no automatic Return, and terminal multiline safeguards.
- Local audio journal, atomic transcript JSON replacement, explicit Copy, and safe live-session rollback rules.
- Exact snippets that bypass the LLM and preserve whitespace.
- Longest-first, noncascading dictionary replacement; manual vocabulary precedence.
- Pooled OpenAI client, sensitive authorization header, bounded deadline, redirects disabled, `store:false`, and local fallback. Audio and window titles remain outside cleanup requests.
- Timestamp-aware meeting capture and preservation of completed transcripts when summaries fail.
- Hash-pinned model archives and explicit signing identity support.
- The user's native visuals. This plan asks for behavioral fixes and small controls, not a frontend rewrite.

## 4. Main findings and priority

Priority P0 means possible text corruption, duplicate delivery, or loss of recoverability. P1 is daily-use reliability and performance. P2 completes useful capabilities after the core is dependable. P3 is a separate advanced project.

| ID | Priority / evidence | Finding | Current source |
| --- | --- | --- | --- |
| F01 | P0 / code path | Final Unicode injection posts batches, then can fail after a batch. The journal can still permit Retry, risking duplicate text. | `platform.m:1047`; `controller.rs:920` |
| F02 | P0 / code path | CLI recovery injection neither records delivery intent nor retires its source after success. | `src/main.rs:325` |
| F03 | P0 / code path | Final AX insertion accepts setter success without read-back; a failed setter immediately falls through to keyboard events even if mutation was ambiguous. | `platform.m:1038` |
| F04 | P0 / reproduced | Command parsing modifies quoted source, and developer jargon casing alters terminal arguments. | `crates/text/src/transform.rs:167` |
| F05 | P0 / validation gap | Real live AX mutation, undo, rich text, cancellation, and focus interference are not covered by the current controller decision tests. | `platform.m:850`; `docs/validation.md` |
| F06 | P1 / code path | Correction evidence survives later scratch-that deletion; repeated observations need session provenance; removing a mapping leaves evidence that can promote it again. | `transform.rs:239`; `store.rs:76`, `:141` |
| F07 | P1 / code path | Nonempty LLM output under a generous size ratio is accepted without protected-literal, duplicated-output, or semantic fidelity validation. | `crates/text/src/editor.rs:147` |
| F08 | P1 / code path | Normal VAD closes at 360 ms; the punctuation branch requiring 900 ms does not see subsequent silence. Internal pause positions are discarded. | `crates/audio/src/vad.rs:20`, `:126`; `controller.rs:955` |
| F09 | P1 / code path | Previews repeatedly decode growing audio offline. A serial inference queue can put final work behind obsolete preview work; the outer final-job deque has no audio budget. | `recognizer.rs:150`; `controller.rs:188`, `:607` |
| F10 | P1 / measured behavior pending | Capture callbacks allocate and run resampling/AGC; controller-side synchronous AX and journal work can delay capture supervision. No measured dropout is asserted. | `capture.rs:184`; `controller.rs:573`, `:687` |
| F11 | P1 / code path | Device selection uses names, with no stable-ID hotplug/reconnect state machine or silent-stall diagnosis. | `capture.rs:46`, `:225` |
| F12 | P1 / code path | Cleanup starts only after release; credentials/config are captured at worker startup, and some configuration/Keychain errors become “key missing.” | `controller.rs:43`, `:235`, `:847` |
| F13 | P1 / code path | `.env` discovery searches ancestor directories and imports every parsed variable; config saves truncate in place. | `src/config.rs:58`, `:99`, `:184` |
| F14 | P1 / code path | Existing model directories bypass integrity checking; model storage is tied to checkout paths in this setup. | `scripts/download-models.sh:19`; `scripts/setup.sh` |
| F15 | P1 / UI code path | Non-notched idle displays lack a visible hover surface; Show only toggles hidden state. Opacity/RMS reach FFI but native update does not consume them. | `platform.m:587`, `:606`, `:656`, `:707` |
| F16 | P2 / code path | Meetings destroy source separation by mixing mic/system to mono, lack AEC/watchdogs, process whole audio in memory, and save transcription late. | `src/recording.rs:124`, `:218`, `:241` |
| F17 | P2 / code path | Summary evidence is prompt-requested text, not validated against original transcript spans; reduction can lose provenance. | `src/summary.rs:37`, `:71` |
| F18 | P2 / missing capability | No genuine online ASR adapter, token-language router, virtual microphone, or accelerated deletion hook; optional Whisper has broader coverage but no verified 100+ language promise. | `recognizer.rs:54`, `:91`; `docs/features.md` |

Line numbers refer to the audit snapshot, including uncommitted native UI changes. Re-resolve them before coding.

## 5. Specific lessons from OpenWhispr

| Reference | What we learned | MicDrop adaptation / boundary |
| --- | --- | --- |
| [Lifecycle and readiness][O1], [preparation/stop handling][O2] | Explicit preparation/recording/processing rules and deferred stop prevent flag drift. | Small Rust reducer, request-scoped generations, event-sequence tests; no renderer/main-process architecture required. |
| [Hotkey capability checks][O3], [repeat gate][O4] | Hold-to-talk needs reliable release events; autorepeat is a distinct input. | Keep Carbon for the existing chord, make mode/chord configurable, test release permutations and interrupted sessions. |
| [Clipboard coordination][O5], [macOS paste helper][O6] | Serialization, format preservation, and restoration ownership matter; paste shortcuts depend on keyboard layout. | Optional clipboard fallback with `NSPasteboard.changeCount` and target checks. Do not copy automatic retry after ambiguous paste, or treat event posting as proof of insertion. |
| [Recording spool][O7], [paste recovery tests][O8] | Captured audio and final text need survival independent of later UI/delivery errors. | Native append-only audio journal and separate processing/delivery states. Persistent Copy/recovery actions. |
| [Active microphone recovery][O9] | Device disappearance, mute, default changes, and stale reacquisition callbacks need explicit policies. | CoreAudio UID selection and generation-safe recovery; distinguish system-default following from pinned device. |
| [Cleanup output validation][O10] | Detecting obvious whole-output repetition is useful and testable across languages. | Add this narrow guard, then protected-span and fidelity tests. Upstream's guard is not a general semantic correctness solution. |
| [Snippet matching][O11], [dictionary hint budgeting][O12] | Unicode boundaries, explicit trigger spans, and bounded relevant hints improve predictability. | Keep literal snippets; protect inline expansions; budget by backend capability, not copied cloud limits. |
| [Correction extraction][O13] | Typed edits can provide evidence, but fuzzy alignment is heuristic. | Prefer owned-range, explicit corrections with session provenance. Defer passive typed-edit learning; never inspect unrelated typing. |
| [Online/offline registry][O14], [stream finishing][O15] | Model streaming capability is explicit; finishing, partial/final IDs, and truncation are contracts. | Direct Rust backend adapters. Do not call offline Parakeet preview “native streaming” or add WebSockets solely to imitate upstream. |
| [Pause-aware segmentation][O16], [Whisper VAD policy][O17] | Quiet boundaries and context-specific VAD policies matter. Neural VAD is not automatically better for short dictation. | Compare energy/adaptive/neural modes on our corpus, preserving pause-heavy speech. |
| [Downloads][O18], [model status][O19] | Cancellation, resumable transfers, phase progress, and single-owner downloads are product behavior. | Keep pinned hashes; add registry, repair, atomic activation, and explicit status. |
| [AEC processing][O20], [source-aware diarization input][O21] | Echo cancellation needs separate reverse/system and capture/mic streams. | Preserve raw source tracks and metadata; add optional AEC after capture correctness. |
| [Meeting watchdog][O22], [timeline recovery][O23] | Quiet audio differs from no packets; restarts must preserve timeline and ignore stale callbacks. | Adapt to ScreenCaptureKit behavior, not upstream timeout constants. |
| [Permission recovery][O24] | Recheck OS state and keep recovery actions available when insertion is blocked. | Small native readiness window/menu, accurate error codes, final text preserved. |

OpenWhispr is [MIT-licensed][O25]. If later work copies substantial code, retain its copyright/license notice and record provenance in `docs/third-party.md`. This plan borrows design lessons; it does not introduce upstream code or dependencies. Model and native dependency licenses still require their own inventory.

## 6. Target architecture and contracts

Extract boundaries incrementally; do not rewrite the application before fixing F01–F04.

```mermaid
flowchart LR
    H[Hotkey and panel actions] --> C[Session coordinator]
    A[Bounded native audio callback] --> P[Audio processing worker]
    P --> J[Durable session journal]
    P --> V[VAD and timed segment events]
    V --> S[ASR scheduler: final priority / latest preview]
    S --> D[Revisioned transcript and command spans]
    D --> L[Validated cleanup candidate]
    D --> T[Delivery coordinator]
    L --> T
    T --> X[Serialized native target adapter]
    T --> J
    C --> P
    C --> S
    C --> T
    C --> U[Native UI state]
```

### Session state

Proposed states: `Loading`, `Ready`, `Preparing`, `Recording`, `Stopping`, `Finalizing`, `Completed`, `RecoverableFailure`. Model availability and delivery outcome are separate state fields, not additional combinations of UI booleans. Events carry a session/generation ID. Stop during preparation is latched; Cancel invalidates work; repeated Start/Stop is idempotent. Microphone supervision must remain responsive when AX, disk, model, or network work stalls.

### Audio and transcription

`AudioFrame` carries source ID, sequence/sample offset, native rate, monotonic timestamp, and explicit discontinuity. A segment carries sample/time bounds and boundary reason. `TranscriptRevision` distinguishes finalized segments from a replaceable hypothesis, with optional timestamps/language/confidence only where the backend actually provides them. Never fabricate confidence or token-level language from an auto-mode setting.

An offline Parakeet adapter can continue producing incremental previews through bounded re-decoding. A genuine online adapter must implement feed/finish/cancel and segment identity explicitly. In-process channels remain the default transport.

### Text and cleanup

Represent transcript interpretation as typed spans and edits: literal text, explicit command, protected snippet, canonical vocabulary, and prose eligible for cleanup. A cleanup request is immutable and identified by session, draft hash, context profile, dictionary version, cleanup policy, and model/config revision. A result can only commit against the matching revision and owned range.

### Delivery and recovery

Replace boolean success with a receipt such as `NotAttempted`, `Verified`, `AttemptedUnverified`, `PartialOrAmbiguous`, or `CopyRequired`, including method and attempt ID. Persist intent before the first possible document mutation. Persist verification afterward where available. An interrupted or unreadable write must not be automatically replayed.

There is no atomic transaction spanning a third-party application and MicDrop's journal. Therefore do not promise exactly-once delivery across crashes. Aim for one verified delivery when possible, and no automatic duplicate attempt when the outcome is uncertain. A user can still copy saved text deliberately.

## 7. Ordered implementation workstreams

### W01 — Reproducible baseline, traces, and regression harness (P0)

**Files:** new `tests/fixtures/`, replay tests, platform test host; `src/controller.rs`, `src/recovery.rs`, benchmark CLI. **Dependencies:** none.

Create a synthetic/consented fixture corpus with expected text, commands, languages, source timings, and protected literals. Keep private recordings outside Git. Add a fake clock, fake recognizer, fake editor, and injectable platform interface so stop, cancellation, stale results, and partial writes can be exercised without a real microphone.

Add per-session timing spans for key down/up, mic start/first sample, first voiced frame, segment closure, queue wait, decode, first preview, cleanup, validation, delivery intent, and delivery outcome. Record model/hash, configuration version, queue budget, and failure code. General diagnostic traces contain no transcript, full title, credentials, or raw audio. Timing/history storage is local with bounded retention.

**Acceptance:** baseline JSON is reproducible; tests separate synthetic/mock/real-device results; both reproduced code defects become failing regression cases; missing timing values remain unknown rather than zero. Baseline comparison reports accuracy and delay together. Do not count the upstream test suite as our verification.

### W02 — Delivery receipts and replay-safe recovery (P0)

**Files:** `crates/platform/src/lib.rs`, `macos.rs`, `native/platform.m`, new delivery coordinator, `src/controller.rs`, `src/recovery.rs`, `src/main.rs`. **Dependencies:** W01 harness; can begin immediately.

Persist delivery intent for live AX, final AX, Unicode fallback, and CLI retry. Verify final AX text/caret when readable. If an AX setter might have modified content, stop rather than immediately trying another method. Track partial Unicode posting and report unverified results honestly. Prevent reinsertion following ambiguous outcomes, including restart and retry. Route GUI and CLI recovery through the same rules; retire a successfully recovered source.

Separate “retranscribe audio,” “retry cleanup,” “copy saved text,” and “deliver to a selected target.” A failed paste does not require another ASR pass. Keep processing status independent of delivery status and audio retention. Learning occurs only after a qualifying accepted result, not because an event was merely posted.

**Acceptance:** failures before any mutation remain safely retryable; failure after batch one does not; AX mutation followed by error cannot trigger duplicate HID fallback; repeated CLI retry cannot silently replay a completed delivery; crashes before/after every intent/result write preserve an honest status. No duplicate or wrong-target writes in the fault harness.

### W03 — Native target qualification and responsive AX worker (P0)

**Files:** platform bridge, new target adapter/test host, controller delivery interface. **Dependencies:** W02 receipts.

Set bounded AX messaging timeouts and move serialized target operations away from capture draining. Coalesce queued live updates; a final or canceled revision supersedes older drafts. Introduce per-target capabilities: readable value, readable/writable selection, selected-text insertion, verified live replacement, and final-only fallback. Use a conservative per-app/field qualification policy and manual override; do not infer all editors are equivalent from their bundle ID.

Preserve full-value/caret checks and original selected text. Never overwrite an entire document to work around a missing selected-text API. Test undo grouping and rich-text styles; if live replacement cannot preserve them reliably, use final-only insertion for that field. Retain the user's ability to select live behavior where qualified.

**Acceptance:** selected range, middle-of-document insertion, emoji/surrogates, combining marks, RTL, IME composition, tabs, rich text, undo, target disappearance, secure fields, same-app field switch, manual typing, caret movement, and cancellation all have explicit outcomes. A hung target cannot indefinitely hold the microphone open. Unsupported fields retain Copy. Device testing is required before expanding the live allowlist.

### W04 — Session lifecycle, configurable shortcut, and readiness (P1)

**Files:** controller state reducer, config, native hotkey bridge, `doctor`, minimal native readiness UI. **Dependencies:** W01; integrates W02/W03.

Replace scattered lifecycle flags with a tested transition model. Add hold/toggle mode and configurable supported chords. Validate conflicts and release-event capability; keep Control–Option–Space as the existing default. Track press ownership so autorepeat and unrelated releases cannot start/stop a new generation. Explicitly handle release during mic initialization, missed key-up, sleep/lock, long-hold limit, quit, and device failure. Forced stop should hold text for review if trigger state is uncertain.

Add a single-instance guard for the GUI while allowing independent read-only CLI commands. Show model, microphone, Accessibility, hotkey, and cleanup readiness independently. Preserve the recent once-per-denied-episode permission prompting fix. User grants remain user actions. Support stable signing and explain actual build identity rather than repeatedly requesting unrelated permissions.

**Acceptance:** both modifier-release orders, fast taps, repeated presses, stop during permission/startup, press while finalizing, denied/revoked permission, grant while open, sleep/wake, second app launch, and 100 consecutive real hold/release cycles. No indefinitely stuck recording state; failed preparation always returns to an actionable state.

### W05 — Literal-safe command grammar and text fidelity (P0)

**Files:** `crates/text/src/transform.rs`, new parser/span modules, corpus tests, config. **Dependencies:** W01; independent of W02 implementation.

Separate interpretation mode from cleanup intensity. Define prose, developer dictation, terminal dictation, and literal input behavior. Commands need explicit bounded grammar and an escape/literal mechanism; a quotation mentioning “scratch that” must not erase code. Disable automatic jargon capitalization inside terminal arguments, paths, flags, identifiers, and protected literals. Preserve explicit spoken casing and CLI syntax commands.

Replace repeated whole-string regex rewrites with source-aware command operations over the draft. Preserve command boundaries across partial/final STT segments. Scratch-that should operate on a documented unit and remove any correction evidence attached to discarded text. Specify `None`: no LLM/filler/punctuation rewrite; command interpretation is a separate setting so users can request truly literal text.

**Acceptance:** the two reproduced inputs remain exact; quoted command phrases, comments, code fences, URLs, paths, branches, and capitalization survive. Existing deliberate list/backtracking/identifier commands remain supported. Reprocessing a hypothesis does not apply a command twice. Every transform has before/after provenance suitable for tests and review.

### W06 — Cleanup validation, failure classes, and credential lifecycle (P1)

**Files:** `crates/text/src/editor.rs`, controller cleanup worker, config, recovery metadata. **Dependencies:** W05 protected spans; basic guards can ship earlier.

Use one validator for CLI and GUI. Reject clear duplicated-output failures, missing protected snippets/literals, changed protected URLs/numbers/identifiers, unexpected wrappers, truncation, and malformed responses. Preserve legitimate repetition, multilingual output, negation, and deliberate code whitespace. Semantic comparisons beyond hard invariants are evaluation signals, not a claim that a heuristic proves meaning. Conservative fallback keeps local text.

Bound response bytes before JSON parsing. Classify missing credentials, denied/locked Keychain, invalid config, authentication, rate limit, timeout, unavailable service, refusal, and invalid output. Persist `used_llm`, fallback reason, model/config version, and timings without secrets. Permit cleanup-only retry on retained text; delivery still follows W02.

Load a new immutable editor/config snapshot between sessions so changing the key or model does not require restarting. Keep a total deadline; any transient retry must fit it. Preserve user-configured model choice and benchmark candidates before changing defaults. Keep audio local, omit window titles, and treat dictated instructions as content.

**Acceptance:** mocks cover 401/429/5xx, slow headers/body, oversized body, missing/empty/incomplete output, refusal, duplicated transcript, and stale result cancellation. A consented live test proves real authentication and fidelity separately. Changing settings during a request cannot alter that request's policy. Failure never discards the local transcript or silently changes the destination.

### W07 — Dictionary learning, context, and protected snippets (P1)

**Files:** `crates/text/src/store.rs`, transform/span modules, controller hotwords, editor prompt data. **Dependencies:** W05, W06; schema migration requires W09 durability conventions.

Add versioned dictionary metadata: manual/learned origin, locale, app/project scope, confidence, distinct-session observations, last use, enabled/suppressed state, and optional boost. Preserve manual precedence. Deduplicate evidence per session; only surviving explicit corrections qualify. A Forget action clears or suppresses evidence so a removed term does not immediately return.

Rank relevant terms rather than taking the first 512 alphabetically. Include snippet triggers in decoder hints; report invalid/omitted entries and backend limitations. Pass a bounded set of canonical spellings as untrusted cleanup data and validate protected occurrences afterward. Profile whether hotword updates can change per-session context without reloading unchanged model weights.

Keep whole-utterance snippet invocation as the default. Add optional explicit inline `insert snippet NAME end snippet` spans, preserving original snippet bytes through cleanup. Normalize trigger keys consistently and test Unicode matching. Context rules should use exact bundles and optional field/title rules, with manual overrides; source code, editor terminal, and editor assistant chat are distinct profiles.

**Acceptance:** correct-then-scratch learns nothing; same correction repeated in one session counts once; retries/LLM edits count zero; Forget persists; manual spelling survives cleanup. More than 512 entries select deterministically by relevance. Inline snippets retain tabs/trailing newline and do not expand ordinary mentions. Hotword A/B tests include both desired proper nouns and unrelated speech to detect over-bias.

### W08 — Fast local previews, final-job priority, and real pause events (P1)

**Files:** controller ASR worker/scheduler, `crates/audio/src/vad.rs`, recognizer interface, timing tests. **Dependencies:** W01; preserve W02/W03 revision contract.

Separate final jobs from a latest-only preview slot. On release, discard queued previews and prioritize final audio. If native inference cannot be interrupted, cap preview audio/work and measure the remaining blocking time. Bound final backlog in audio seconds/bytes; reduce preview frequency under load and spill durable work references rather than accumulating unbounded sample vectors. Never drop final speech silently.

Continue measuring silence after a decode endpoint. Emit sample-indexed speech/silence/forced-boundary events and retain internal pauses. This allows ASR to start at approximately the existing endpoint while punctuation can later recognize a longer pause. Respect existing model punctuation and disable acoustic punctuation in literal/code modes. Do not simply increase all endpoint waits to 900 ms.

Search for quiet forced boundaries; where none exist, use bounded overlap and timestamp/token reconciliation. Do not deduplicate real repeated phrases by naïve string matching.

**Acceptance:** 360 ms and 1,200 ms pauses produce intended distinct punctuation without delaying decode start to 1,200 ms; final jobs precede queued previews; stale generations never mutate text. Split-word fixtures across 12/30-second cuts retain each reference word once. A 30-minute slow-recognizer replay stays within a defined memory budget and preserves recoverable audio.

### W09 — Durable journal, safe config, and practical recovery (P1)

**Files:** recovery/config modules, journal worker, CLI, small history/recovery view. **Dependencies:** W02 delivery schema; can be developed alongside W04/W08.

Move bounded audio/persistence work off capture supervision. Define durability points for audio chunks, raw/final transcript, cleanup metadata, delivery intent/outcome, and source retirement. Test whether WAV header repair is needed after abrupt termination; do not equate buffered flush with guaranteed power-loss durability. Isolate malformed records and preserve salvageable audio.

Add schema versions and migration tests. Config writes use private temporary files, flush/sync and atomic rename, with last-known-good recovery. Narrow `.env` to an explicit project path or `--env-file` and documented allowlisted keys; packaged launch should not walk unrelated ancestor directories. Keep environment/Keychain precedence explicit and expose only credential source/status. Do not move or reproduce any existing secret during this work.

Provide a minimal recovery list with selected-session Copy, retranscribe, re-clean, and delivery eligibility. Add configurable age/size retention and storage-full behavior. Never silently delete interrupted sessions to satisfy a quota. Preserve the current `.runtime` and default Application Support data during migration.

**Acceptance:** crash during capture, cleanup, intent, result save, config save, and retry source retirement; disk-full/permission error; one corrupt JSON among good records; missing WAV; old schema; interrupted migration. Recovery never blindly inserts. Save failure preserves the previous complete config. Diagnostics and `config show` never expose credentials.

### W10 — Microphone processing, quiet speech, and device recovery (P1)

**Files:** audio capture/DSP/VAD, new CoreAudio device service, controller events. **Dependencies:** W04 lifecycle, W08 event model, W09 journal.

Reduce the real-time callback to bounded copy into preallocated storage plus sample/timestamp accounting. Move mono conversion, resampling, AGC, and VAD to a processing worker. Latch errors independently of full frame queues. Preserve resampler continuity and flush the final tail deliberately.

Use persistent CoreAudio device UIDs, not transient AudioObjectID values, with explicit system-default-follow and pinned-device policies. Handle unplug, route change, temporary mute, sample-rate change, sleep/wake, and reacquisition with generation guards. Show the actual selected microphone. Any gap becomes explicit metadata and a recoverable status.

Evaluate adaptive energy VAD and an optional neural VAD behind the same interface. Use separate dictation/meeting profiles and bounded AGC; do not claim acoustic whisper fine-tuning from gain alone. Avoid continuous idle microphone capture by default merely to save startup time.

**Acceptance:** 44.1/48/96 kHz, variable callback sizes, clipping, silence, quiet speech, keyboard/fan noise, stop at arbitrary callback boundaries, USB unplug, AirPods/default changes, and sleep/wake. Target zero callback allocations after initialization and callback p99 below 10% of its buffer duration on qualified hardware; validate rather than assume those targets. No invented transcript on silence fixtures.

### W11 — Model registry, installation, and backend capability lifecycle (P1/P2)

**Files:** new model catalog/manager, recognizer adapters, download scripts, setup/doctor. **Dependencies:** W01 diagnostics and W09 atomic storage.

Describe each model's exact files/hashes, version/license, languages, architecture/OS/runtime requirements, estimated storage/RAM, timestamps, hotwords, and online/offline behavior. Check installed contents, not just directory existence. Support resumable downloads, size/free-space checks, cancellation, staging extraction, integrity verification, and atomic activation only after successful model load. Retain the old usable model on failure.

Store models in stable app-managed storage, while continuing to support explicit custom paths. Offer deliberate migration from checkout paths without deleting the user's existing models. Expose warming/ready/failed state and sleep recovery. Preserve pinned checksums; a downloaded manifest alone is insufficient integrity proof.

Keep offline Parakeet as the baseline. Upstream's genuine online registry entries include distinct NVIDIA Nemotron models with nominal 560 ms acoustic chunks; this does not make Parakeet v3 online or guarantee a first preview below 500 ms. Prototype true sherpa online support behind a separate capability adapter, with feed/finish/cancel, final acknowledgments, segment IDs, and truncated-result semantics. Evaluate supported Apple-accelerated Whisper runtimes independently. Do not assume arbitrary ONNX exports gain GPU/ANE acceleration or inherit OpenWhispr's model-specific OS minimums; qualify our actual binaries.

**Acceptance:** corrupted existing file, interrupted download/extract, cancel, insufficient disk, wrong runtime, missing tokenizer, failed activation, moved app, and sleep/wake. Previous model remains usable. Adapter tests cover duplicate/late final messages, feed after finish, repeated finish, tail padding, cancellation, and explicit incomplete output. Change defaults only after accuracy/latency/memory/energy evaluation.

### W12 — Measured cleanup latency and optional speculation (P2)

**Files:** cleanup worker/scheduler, immutable request keys, trace export and evaluation tools. **Dependencies:** W02, W05, W06, W08.

First measure the current release-only path. Then test speculative cleanup of stable completed segments during pauses. Cache candidates by the entire request identity, not a revision counter alone. Reuse only when final text, context, dictionary, and policy match. Keep speculative output out of the document until validation and range checks succeed. Cancel obsolete requests and cap request/token cost per session.

Response streaming may improve a preview, but incomplete LLM output must not become a committed replacement. Maintain a bounded fallback deadline; a network-dependent path cannot honestly promise 500 ms under arbitrary conditions. Provide two clear behaviors: polished final insertion (cleanup before delivery), and qualified live local draft with final cleanup. This makes the original cleanup-before-insertion requirement explicit alongside the newer live-field feature.

**Acceptance:** stale candidates after corrections, dictionary/config changes, same text in different context, cancellation, slow network, and repeated pauses. Report p50/p95/p99 plus fallback rate and requests/tokens per dictation. Ship speculation only if it improves measured delay without fidelity regressions or uncontrolled request growth.

### W13 — Finish the user's UI behavior and app compatibility (P1/P2)

**Files:** current native views in `platform.m`, UI state bridge, limited settings/readiness/history surfaces. **Dependencies:** stable states from W04 and recovery actions from W09.

Preserve notch wings, the seven-bar logo, rainbow animation, and click-through pointer halo. Fix menu Show so it actually reveals controls on a non-notched display. Define active-display policy for multiple displays and clamshell mode. The visual state must reflect loading, preparing, recording, finalizing, held-for-copy, and failure accurately.

Keep the dictation HUD nonactivating. Provide keyboard/VoiceOver access through appropriately accessible controls; intentionally activated settings/history surfaces suspend live delivery and require destination revalidation afterward. Expose readable error details outside the truncated preview. Disable Retry with an explanation when no safe recovery exists. Apply a supported opacity preference or explicitly migrate/remove it; do not leave a silent no-op. If amplitude response is retained, smooth RMS into the user's animation rather than replacing the design. Respect Reduce Motion and avoid idle animation work.

Optional clipboard delivery is a compatibility policy, not an unconditional new default: serialize it, snapshot all safely materializable pasteboard types/items, decline automatic temporary overwrite when promised/lazy/unreadable formats cannot be preserved, track ownership with changeCount, wait boundedly for held modifiers, preserve a newer user copy, and never automatically replay uncertain paste. Do not attempt terminal multiline execution. Keep manual Copy as the reliable fallback.

**Acceptance:** notch/non-notch, external-only, clamshell, scaled and negative-origin displays, fullscreen Spaces, menu-bar auto-hide, hotplug, Reduce Motion, VoiceOver, dark/light appearances, and no focus stealing. Measure idle CPU/wakeups and active animation cost. Qualify each insertion method per app rather than claiming universal compatibility.

### W14 — Multilingual behavior and language routing (P2)

**Files:** model capability catalog, ASR session metadata, context/punctuation/tokenization modules, multilingual fixtures. **Dependencies:** W05, W08, W11.

Make supported languages explicit for each installed model. Keep an explicit multilingual Whisper route for languages outside Parakeet's coverage. Treat unknown detection as unknown; do not infer a trustworthy language probability from current `Transcript.language`. Add an optional language classifier/router only after measurement demonstrates benefit, with confidence/duration thresholds, hysteresis, and no repeated cold loads.

For code-switching, prefer a multilingual decoder that can keep the whole utterance, preserving original language through cleanup. Evaluate utterance-boundary routing before attempting token-level switching; that latter capability is a separate research task. Localize filler/command behavior deliberately, preserving scripts and Unicode boundaries.

**Acceptance:** language cohorts include short/long/accented clips, non-Latin scripts, mixed technical terms, and bilingual transitions. Report WER/CER by language and pair, unsupported-language behavior, language detection errors, latency, and warm memory. No “100+ supported” claim until the selected model/runtime's scope and product evaluation are documented. No silent fallback to English or automatic translation.

### W15 — Reliable meeting capture with source separation and AEC (P2)

**Files:** `src/recording.rs`, platform system capture, new meeting session/source-health modules, optional AEC dependency. **Dependencies:** W09/W10; dictionary and dictation shipping need not wait for this.

Persist mic and system as separate timestamped tracks plus a manifest; mixed playback is derived. Preserve source rates, gaps, device IDs, and sample clocks. Distinguish no packets from legitimate silence before adding bounded watchdog/restart behavior. Detect and correct measured long-run clock drift while retaining original timing metadata; avoid compressing gaps.

Add optional WebRTC AEC3 with system output as the reverse reference and microphone as capture. Test double-talk, speaker leakage, headphones, and delay alignment. Keep raw tracks according to the user's retention policy. ScreenCaptureKit already supplies meeting system audio; a virtual microphone driver is not required for this work.

**Acceptance:** 60–120-minute captures with headphones/speakers, source disconnect, permission revocation, system-audio stall, sleep/wake, and disk pressure. No silent loss; gaps are explicit; source amplitude is not halved merely because the other source is quiet. Measure echo leakage/ERLE and near-end word retention. Agree drift/error thresholds from a controlled baseline before claiming meeting reliability.

### W16 — Incremental meeting transcripts, diarization, and grounded summaries (P2)

**Files:** recording/diarization/summary modules, meeting storage schema, small review/export surface. **Dependencies:** W11 model capabilities and W15 source manifest; basic checkpointing can ship first.

Stream or chunk processing with bounded memory and checkpoint finalized transcript segments before the whole meeting finishes. Preserve stable segment IDs/time spans/source IDs. Diarization can refine anonymous speaker clusters after capture; provide unknown/overlap states and explicit user relabel/merge. Preserve labels independently from inferred real identities. Resume from completed phases after crashes instead of rerunning the entire WAV.

Summaries/actions reference transcript segment IDs and exact quote offsets. Validate evidence against original text and preserve those references through map/reduce. Unsupported quotes are rejected or flagged; unstated owners/deadlines stay null. Summary failure never invalidates transcription. Keep local Ollama as an optional capability with health/model checks, cancellation, and independent checkpoints.

**Acceptance:** long files remain within a documented memory budget; crash/restart resumes completed segments; split boundaries preserve speech; multi-speaker/overlap fixtures report DER/JER and transcription accuracy separately. Every accepted action item maps to valid original evidence. Missing Ollama, timeout, invalid JSON, or unsupported evidence leaves the transcript usable. Export plain text, timestamped JSON, and optional subtitle formats from the same segment store.

### W17 — Packaging, upgrade stability, and honest feature documentation (P1/P2)

**Files:** bundle/setup scripts, Info.plist, CI, docs, migration tooling. **Dependencies:** W04 readiness, W09 migrations, W11 model storage.

Provide repeatable stable development signing and, for distribution, a separate Developer ID/hardened-runtime/notarization workflow using the developer's credentials. Validate permission behavior across rebuilds/upgrades and keep bundle identity/path consistent. Do not reset the user's global privacy database. Add macOS CI for formatting, Clippy, tests, native compilation, artifact integrity, and dependency/license review.

Keep a supported OS/architecture/runtime matrix based on actual checks; current deployment target alone does not prove the bundled model runtime supports every target. Document every feature as implemented, automatically tested, device-verified, or experimental. Reconcile stale speculation/opacity/streaming claims and update the handoff after each milestone. Commit implementation in focused changes, preserving separate user design work.

**Acceptance:** fresh install without Rust, missing models, upgrade with existing data/config, stable signing rebuild, ad-hoc rebuild diagnostics, uninstall/reinstall data behavior, and successful recovery after migration. No secret/model/runtime artifacts in Git. Release notes match the shipped paths.

### W18 — Explicitly separate advanced or out-of-scope work (P3)

- **Virtual microphone:** separate macOS audio-device project with its own deployment/signing, routing/feedback, uninstall, security, and OS compatibility evaluation. Start only after an actual input-routing use case is established; not a blocker for meeting capture.
- **Accelerated word deletion:** add explicit key/button behavior after focus-safe delivery, with bounded repeat and immediate release cancellation. Do not install broad keyboard surveillance merely to match a checkbox.
- **Token-level language routing / acoustic fine-tuning:** research tracks requiring data, model support, and accuracy evaluation. Dictionary bias is not acoustic training.
- **Team dictionary, team snippets, cloud syncing:** remain skipped as requested.
- **Cloud STT, screenshots, autonomous voice agents, calendars, shared notes, translation:** available in parts of upstream but not prerequisites or implied additions to MicDrop's scope.

## 8. Coverage of the original requested features

| Feature | Current state | Completion/improvement path |
| --- | --- | --- |
| AI editing before keystroke insertion | Final cleanup exists; live draft precedes LLM | W02/W06/W12: explicit polished-final versus live-local modes |
| Filler removal | Conservative English rules | W05/W14: mode/language-aware fidelity fixtures |
| Backtracking / scratch that | Implemented; literal corruption reproduced | W05 parser and surviving-span provenance |
| Pause punctuation | Long-silence branch disconnected from normal endpoint | W08 timed silence events |
| Voice numbered lists | Implemented | W05 grammar, partial-hypothesis and literal-mention tests |
| Auto-learning dictionary | Explicit corrections; provenance/forget gaps | W07 distinct-session evidence and review |
| Manual vocabulary / hotwords | Real Parakeet bias + replacements | W07 relevance/budgets; W11 capability status |
| Shared team dictionary | Skipped | Remains out of scope |
| Voice snippets | Exact full-draft macros | W07 protected optional inline expansion |
| Shared team snippets | Skipped | Remains out of scope |
| Context-aware tone | Bundle/title heuristics | W07 exact rules and field-profile distinction |
| Whisper/low-volume capture | AGC + energy VAD | W10 noise/quiet-speech evaluation; no fine-tuning claim |
| Universal text fields | AX/live + limited HID | W02/W03/W13 qualified compatibility and optional safe paste |
| Cross-device syncing | Skipped | Remains out of scope |
| Native Rust macOS architecture | Implemented | Preserve; W04/W17 lifecycle and distribution |
| 100+ languages | Not verified/delivered | W11/W14 model-specific supported-language matrix |
| Automatic language detection | Model auto modes, limited exposed metadata | W14 calibrated routing only where evidence exists |
| Mid-sentence code-switching | No explicit router | W14 multilingual evaluation; advanced router separate |
| 500 ms processing | Short isolated STT benchmark only | W01/W08/W12 staged latency gates |
| Coding syntax | Partial commands; unsafe literals | W05 protected grammar |
| Code whitespace | Snippets protected; other transforms can alter text | W05/W06 span/byte invariants |
| Terminal CLI parsing | Partial; argument capitalization bug | W05 exact terminal semantics; never submit commands |
| Cursor/Windsurf file tags | Explicit `@path` syntax | W07 profile-aware command grammar; optional scoped path validation later |
| Developer jargon | Replacement/bias, not acoustic training | W07 curated bias tests and literal protection |
| Virtual microphone | Missing | W18 separate project |
| Meeting recorder | CLI implementation, device validation pending | W15 + minimal lifecycle controls |
| Speaker labels | Local diarization smoke-tested | W16 multi-speaker evaluation and relabeling |
| Local meeting summaries | Ollama adapter, unverified quality | W16 checked evidence and capability readiness |
| Meeting action items | Structured output, prompt-only evidence | W16 stable source references and validation |
| Four cleanup levels | Implemented | W05/W06 clear semantics and level-specific corpus |
| Recovery alerts | Journals/alerts exist | W02/W09 delivery-aware, corruption-tolerant recovery |
| One-tap retry | Exists, unsafe final-only cases | W02 separate reprocess from redelivery |
| Live timer | Implemented | W04 true lifecycle; W13 accessible current design |
| Accelerated whole-word backspace | Menu Option–Delete only | W18 bounded optional acceleration |
| Amplitude-responsive UI | Current animation is recording-state driven | W13 optional smoothed RMS within user's design |
| Opacity slider | Absent; setting no-op in current native update | W13 explicit support or migration/removal decision |
| Instant Copy | Implemented | W09 selectable history; W13 clear confirmation |

## 9. Acceptance matrix and performance gates

### Document safety matrix

Test TextEdit plain/rich text; Safari and Chrome textarea/contenteditable; VS Code, Cursor, Windsurf source/chat/terminal surfaces; Terminal and iTerm; Mail and Slack when available. Record OS/app version, AX capabilities, delivery mode, undo behavior, and result. Availability on the test machine is not assumed.

For every qualified field: empty/middle/selected text; emoji/combining/RTL; long and multiline text; caret move; user typing; same-app field switch; app switch; target close; slow AX; secure field; cancel; retry; stale cleanup; and crash around delivery. Zero wrong-target and automatic duplicate writes is the release gate in this controlled matrix. This is not a universal guarantee about every third-party app.

### Text/audio evaluation corpus

Start with at least 100 short synthetic/consented cases covering ordinary prose, names/jargon, code/CLI literals, lists/corrections, snippets, numbers/negation, whispers/noise, pauses, and mixed-language speech. Expand language cohorts separately; do not infer broad coverage from one English recording. Keep audio-level recognition evaluation separate from text-only transform tests.

Measure WER/CER, exact protected-literal match, command precision/recall, false command activation, manual-word survival, cleanup meaning errors, repetition/hallucination, and fallback rate. Hard invariants such as changed terminal arguments or modified snippet bytes must have zero failures in the regression corpus. Statistical accuracy targets are set from baseline distributions, not invented from a single fixture.

### Proposed latency gates, not achieved measurements

| Metric | Initial target / reporting rule |
| --- | --- |
| Hotkey feedback | p95 ≤100 ms on warmed supported hardware |
| Release to capture stopped | p95 ≤100 ms, including stalled-target fault test; otherwise document the actual bound and fix supervision |
| First useful local preview | p50 ≤500 ms and p95 ≤900 ms from first voiced sample for the eligible short-speech cohort; current 700 ms cadence needs improvement; report model-specific acoustic chunk limits and do not imply every online model can meet this |
| Release to validated local final delivery | p50 ≤500 ms, p95 ≤900 ms for warm 1–15-second dictation; exclude neither final queueing nor AX work |
| OpenAI cleanup path | Report separately: p50/p95/p99, fallback rate, total deadline, network condition and model; no universal sub-500 ms promise |
| Long sessions | 30-minute dictation replay and 60–120-minute meetings with bounded queues/memory and explicit loss/gaps |
| Idle/active resource use | Record CPU, RSS, wakeups, audio callback time, and energy; compare before/after on the same Mac |

When measuring against Wispr Flow or OpenWhispr, use the same audio, language, app target, hardware, warm/cold conditions, and cleanup policy. Report quality and failure rate alongside latency. Prefer p95 and sample counts over a best-case demo. Do not claim a benchmark against an application we have not run.

### Crash and failure injection

Inject failure at every journal transition; after an AX selection but before replacement; after first HID batch; during model load/decode; before/after cleanup completion; during source reconnect; and during config/model activation. Also test no network, expired credentials, denied permissions, disk full, corrupt model, corrupt one history record, and full queues. Recovery must report what is known and preserve the most useful surviving artifact.

## 10. Milestones, dependencies, and parallel implementation

| Milestone | Work | Exit gate |
| --- | --- | --- |
| M0: trustworthy baseline | W01 + small reproductions for F01–F04 | Current failures captured; metrics/data boundaries documented |
| M1: safe daily dictation | W02, W03, W04, W05, essential W09 | No unsafe replay; literal corpus passes; real TextEdit/browser hold/release and focus tests pass |
| M2: dependable cleanup and speed | W06, W07, W08, W10, W12 evaluation | Fidelity corpus passes; device recovery and latency distributions measured; live API test recorded |
| M3: installable native alpha | W11 installation, W13, W17 | User UI preserved; stable model paths; accurate readiness; fresh-machine/upgrade test |
| M4: qualified multilingual use | W11 backend experiments + W14 | Published supported-language and code-switch matrix, not a marketing count |
| M5: useful meeting workflow | W15, W16 | Long meeting capture/recovery, multi-speaker quality, and evidence-valid summaries |
| M6: optional advanced work | W18 | Separate requirements and success criteria per feature |

The critical path is **baseline → delivery receipts → native field qualification → reliable lifecycle → fidelity → measured speed**. Meeting work does not block the daily dictation alpha. True streaming model work does not block fixing the existing offline pipeline.

With three implementation workers plus an integrator:

- **Platform lane:** delivery adapter, native target harness, hotkeys/readiness, then user UI behavior.
- **Audio lane:** replay/scheduler, timed VAD, callback/device recovery, then model/meeting infrastructure.
- **Text lane:** literal parser, cleanup validation, dictionary/snippets, then context/language fixtures.
- **Integrator:** owns controller/state contracts, journal schema/migrations, shared config, acceptance runs, docs, and commits.

Agree event types and ownership first. Avoid concurrent edits to the current thousand-line controller or shared Objective-C file; split owned modules or serialize integration. Each change ships with its targeted regression evidence. Keep the user's uncommitted visuals separate from reliability fixes until deliberately integrated. Do not create parallel agents whose overlapping edits require broad file replacement.

Suggested focused commit sequence:

1. `test: capture delivery and literal text regressions`
2. `fix: persist delivery intent and prevent ambiguous replay`
3. `fix: unify CLI and GUI recovery delivery outcomes`
4. `test: add native target contract harness`
5. `refactor: model dictation lifecycle and deferred stop`
6. `fix: preserve literal code and terminal arguments`
7. `feat: validate cleanup and report typed fallback outcomes`
8. `fix: track correction provenance and persistent forget`
9. `perf: prioritize final audio and coalesce preview work`
10. `fix: carry pause timing beyond ASR endpoints`
11. `feat: recover microphone routes with bounded capture processing`
12. `feat: add durable recovery history and atomic configuration`
13. `feat: manage verified model installs and activation`
14. `fix: qualify native UI and delivery across display layouts`
15. `perf: reuse validated cleanup for unchanged stable drafts` — only after measured approval gates
16. `feat: checkpoint source-separated meeting transcripts`
17. `feat: ground meeting summaries in verified transcript spans`

These are reviewable scopes, not instructions to implement everything in one commit. Split further when needed; do not append unreviewed UI changes to an unrelated fix.

## 11. First implementation session

1. Snapshot `git status`; preserve and identify the user's pending native visuals/assets. Read the current handoff and re-resolve source references.
2. Add the literal corruption reproductions and fake partial-delivery tests before broad refactoring.
3. Implement delivery receipts and journal intent for final-only GUI and CLI paths; block fallback/replay after possible mutation.
4. Fix literal/terminal interpretation independently, keeping deliberate commands covered.
5. Build the current bundle and run a narrow user-assisted TextEdit hold/release/focus test. Record exact app/build/permission state and result, including anything still unverified.
6. Update validation and handoff, make focused commits, then proceed to lifecycle and scheduler work.

No application implementation changes were made as part of writing this plan. No key was read or saved, no app was launched, and existing UI modifications were preserved.

All upstream links above resolve to the pinned review revision, not a moving branch. The reference definitions below keep those links consistent.

[O1]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/dictationLifecycle.js
[O2]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/hooks/useAudioRecording.js#L256
[O3]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/hotkeyManager.js#L467
[O4]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/hotkeyRepeatGate.js
[O5]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/clipboard.js#L851
[O6]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/resources/macos-fast-paste.swift
[O7]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/recordingSpool.js
[O8]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/test/helpers/useAudioRecordingPasteRecovery.test.js#L128
[O9]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/activeMicRecovery.js
[O10]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/utils/cleanupOutput.ts#L19
[O11]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/utils/snippets.ts
[O12]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/utils/dictionaryPromptCap.js
[O13]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/utils/correctionLearner.js
[O14]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/models/modelRegistryData.json
[O15]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/parakeetWsServer.js#L452
[O16]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/parakeetSegmentation.js
[O17]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/whisperVadConfig.js
[O18]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/downloadUtils.js
[O19]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/localModelDownloadStatus.js
[O20]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/native/meeting-aec-helper/src/aec_processor.cc
[O21]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/meetingDiarizationInput.js
[O22]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/meetingSystemAudioWatchdog.js
[O23]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/helpers/meetingAudioTimeline.js
[O24]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/src/hooks/usePermissions.ts#L274
[O25]: https://github.com/OpenWhispr/openwhispr/blob/3577e5c9b2b06f7667a4b9d489935addba488341/LICENSE
