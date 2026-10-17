# Implementation progress from the OpenWhispr audit

Updated October 17, 2026 (America/Chicago).

This is the first implemented reliability/performance tranche of `openwhispr-improvement-plan.md`. The full 18-workstream roadmap is not complete. GPT-5.6 Luna subagents implemented audio scheduling, platform delivery, text/config safeguards, model installers, and summary validation; the parent integrated recovery, meeting checkpoints/source tracks, reviewed the code, and verified the build. An interrupted worker run was resumed rather than discarded.

Follow-up repair: a user-approved local signing identity now survives rebuilds, and stale errors no longer keep the panel expanded. The signed app was launched and observed idle/collapsed. A stale TCC code requirement persisted after the user's first re-add; a MicDrop-only Accessibility reset followed by a fresh manual grant resolved it. The app bundle's own permission diagnostic now returns `accessibility_granted: true`. See `local-signing.md` and the latest `WORK_SUMMARY.md` section. Live dictation remains unverified.

## Implemented behavior

- **Delivery and recovery:** Native insertion returns an explicit outcome and method. Final AX writes require value/caret read-back and focus validation; failed AX writes cannot fall through to another insertion method. Posted Unicode events without verification are explicitly unverified, and partial writes are ambiguous. Durable intent precedes GUI final insertion and CLI recovery insertion. Ambiguous/interrupted attempts are Copy-only; successful CLI recovery retires the source. A shared OS instance lock prevents concurrent GUI/recovery-injection processes for one data directory. Corrupt record metadata stays visible with automatic delivery disabled.
- **Local text:** Quoted command phrases, source comments, bounded identifier/list/file commands, and terminal argument case have regression coverage. Scratch-that removes discarded correction evidence, repeated corrections are deduplicated in a draft, and Forget clears accumulated evidence. These are conservative lexical safeguards, not a complete programming-language parser.
- **OpenAI cleanup:** Read at most 1 MiB of response content before parsing, including chunked responses. Reject duplicated output, unexpected code wrappers, and changed protected tokens/literals; preserve the local transcript on failure. Unicode and legitimate repeated input are tested. Journals retain whether cleanup used the LLM and its fallback reason. No live API call was made for this implementation.
- **Speech scheduling:** A shared bounded queue gives FIFO finals priority over one replaceable pending preview. It uses a single condition-variable state lock, rejects work after closure, and cancels queued old generations. Stop drops pending previews while retaining finals. Queue budget is 1,000 seconds of 16 kHz float audio (64 MB), excluding the one in-flight decode, capture buffers, and journal. Overflow fails explicitly with captured audio retained. An already-running native inference cannot be preempted.
- **Pause handling:** Stable segment IDs carry continued silence after the 360 ms decode endpoint. A pause reaching 900 ms upgrades only a comma inserted by MicDrop. Existing model punctuation and code/None modes stay unchanged. A displayed live comma may remain until the next live refresh/final delivery.
- **Persistence:** Private same-directory temporary files, file sync, rename, and best-effort directory sync replace truncating config/metadata writes. Dotenv discovery is limited to an explicit override, current directory and app data directory; only `OPENAI_API_KEY` is imported. No ancestor traversal. Config parsing errors remain errors. Existing credentials were not read into logs or staged.
- **Meetings:** Mixed microphone/system recording also retains aligned `.mic.wav` and `.system.wav` sidecars plus `.tracks.json` metadata. This is source preservation, not echo cancellation. With `meeting --output`, every completed 30-second-or-shorter decode is checkpointed before the next; failed decoding preserves completed chunks and an interrupted status. Existing meeting output is refused rather than overwritten. Action items must cite original span IDs and exact evidence quotes; unsupported owner/deadline tokens fail validation. Reduction preserves complete note objects. Quotes establish provenance, not semantic truth of a generated task, summary, or decision.
- **Model installers:** Validate file manifests against pinned archive identities, verify existing contents, stage repairs, validate tar paths/types before extraction, require expected model files, and serialize installs. Older model directories without manifests require a fresh verified archive. Existing installed models were not changed during this task. Backups remain recoverable after activation; the two renames are not a crash-atomic directory exchange.

## Verification

- Full workspace: **75 tests passed** (23 root, 8 CLI, 18 audio, 4 platform, 22 text).
- Strict workspace Clippy and formatting: passed.
- Release app and ad-hoc signature/Info.plist checks: passed. The app was not launched, and no microphone capture or text injection was performed by these tests.
- Backend-only native patch also compiled separately from the user's uncommitted UI source.
- Offline installer fixtures cover install/reuse, corrupted contents, rejected unsafe archives, missing required models, failed activation preservation, and diarization installation. No real downloads were run.
- Parakeet official English fixture (3.8450625 s, four threads, 10 warm iterations): model load 549 ms, cold decode 249 ms, warm median 240 ms, p95 242 ms, real-time factor 0.0624. Exact expected text returned. This measures STT only; it proves neither sub-500 ms end-to-end delivery nor superiority to Wispr Flow. Prior median was 243 ms; that small difference is not a demonstrated speed improvement.

## What remains from the roadmap

| Workstream | Status / remaining work |
| --- | --- |
| W01 replay and performance harness | Fault/regression coverage expanded; broad audio corpus, controller simulation and end-to-end percentile tracing remain. |
| W02 delivery coordinator | Core receipts/intents/retry guards implemented; automated real native-host faults and power-loss testing remain. |
| W03 target qualification | AX request timeouts and read-back added; serialized background AX worker, per-field live qualification, rich-text/undo/IME tests remain. |
| W04 lifecycle/shortcut/readiness | Single-instance guard added; explicit reducer, configurable hold/toggle chords, sleep/lock recovery and 100 real hold/release cycles remain. |
| W05 literal-safe grammar | Reproduced defects and lexical protection fixed; separate literal mode, source-span provenance and complete grammar remain. |
| W06 cleanup | Response bounds/validation and basic metadata implemented; credential/config refresh, cleanup-only retry and expanded failure classes remain. |
| W07 dictionary/snippets | Surviving correction deduplication and Forget fixed; scoped/versioned provenance, relevance ranking, inline snippets and hotword A/B evaluation remain. |
| W08 scheduling/pauses | Final-priority queue and continued pause events implemented; internal-pause alignment, safe forced-cut overlap, 30-minute slow-decoder replay and preview cost caps remain. |
| W09 durability/recovery | Atomic files, intents, saved-text Copy and corrupt-record visibility implemented; background journal worker, WAV crash repair, history UI and full power-loss tests remain. |
| W10 microphone lifecycle | Device UID/hotplug recovery, callback offloading and stall diagnostics remain. |
| W11 model management | Installer integrity/repair implemented; resumable downloads, progress UI, backend capability registry and model migration remain. |
| W12 speculative cleanup | Deferred until fidelity and full pipeline timings are measured. Cleanup currently starts after release. |
| W13 native UI behavior | User's current UI preserved; Show and error-dismissal state repaired with native regression tests. RMS/opacity and compact readiness controls remain for design integration. |
| W14 languages | No new language router or expanded support claim; multilingual/codeswitch corpus remains. |
| W15 meeting capture | Separate tracks implemented; AEC, capture watchdogs and hardware validation remain. |
| W16 meeting processing | Chunk checkpoints and action evidence validation implemented; full-file diarization still uses whole-file memory, no resume-from-checkpoint command yet; model quality evaluation remains. |
| W17 release | Stable local signing identity installed and verified across two builds; notarization, clean-machine and Intel/minimum-OS validation remain. |
| W18 advanced projects | Virtual microphone and token routing remain separate projects; team/cloud sync stays excluded. |

## Try this build

1. Open `dist/MicDrop.app`, then click inside a blank TextEdit document. Verify its Accessibility grant using `local-signing.md` if access is denied. This build now uses a stable local signing identity.
2. Hold Control–Option–Space, speak, release. Confirm recording stops and the final text appears once. Try both modifier release orders.
3. Dictate a short phrase, pause longer than one second, then continue. Check punctuation and that words are not repeated.
4. Move the caret while a draft is present. The app must stop automatic edits and preserve Copy; it must not insert a second version elsewhere. Test Cancel with an untouched draft separately.
5. Test `git checkout rust` in terminal context and quoted `scratch that` in code context. Avoid using a real command submission as the first test.

For retained text without retranscription: `micdrop recover copy UUID`. CLI `recover retry UUID --inject` requires the GUI to be closed because they share delivery ownership. Copy/retranscription without injection may run independently. Do not automatically retry a record marked ambiguous; inspect its destination and use Copy.

User UI changes in `crates/platform/native/platform.m`, `docs/functions.md`, `docs/platform.md`, `experiments/`, and the three logo/animation resources were preserved and remain unstaged. Only the native backend changes are included in implementation commits. No secrets, models, recordings, or generated app bundles are committed.
