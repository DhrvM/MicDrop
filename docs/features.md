# Feature status

See the [Wispr Flow comparison and test plan](wispr-flow-parity.md) for remaining release checks.

Implemented does not mean verified in every macOS app. The bundled smoke tests exercise models and logic; permission-dependent live dictation and meeting capture require device testing.

| Requested feature | Current behavior |
| --- | --- |
| AI editing | Local cleanup on live previews; OpenAI Responses final cleanup on release, four levels, bounded responses, literal/duplication validation and timeout fallback |
| Filler removal | Local conservative removal; retains meaningful “like”; LLM also handles prose |
| Backtracking | Draft-local `scratch that` and explicit `replace X with Y`; quoted source commands are protected |
| Pause punctuation | Energy VAD, model punctuation, continued silence upgrades only controller-added punctuation; code/None and model punctuation are preserved |
| Numbered lists | Explicit start/next point/end commands |
| Personal dictionary | Searchable menu-bar editor backed by SQLite, promotion after three matching applied spoken/manual corrections; per-draft deduplication, discarded correction removal and Forget clearing |
| Manual hotwords | Actual Parakeet modified-beam decoder boosts plus whole-word replacement; up to 512 supported phrases |
| Team dictionary/snippets/sync | Skipped as requested |
| Snippets | Searchable menu-bar editor, exact verbal macro invocation; byte-preserved contents bypass LLM |
| Context-aware style | Local bundle/window-title tone selection; title never leaves Mac |
| Microphone changes | A three-second callback watchdog and periodic device checks stop capture on faults. Restart to use a changed input. |
| Quiet speech | Bounded AGC and silence floor; environment calibration remains necessary |
| Universal fields | Tracked live AX text updates in compatible fields; final-only AX/Unicode HID fallback elsewhere; inaccessible/protected fields fail safely |
| Native macOS | Rust with a small AppKit/CoreFoundation/Carbon/AVFoundation/ScreenCaptureKit bridge |
| 100+ languages | Not delivered: Parakeet has 25 languages; optional Whisper offers broader coverage |
| Language detection | Native model automatic detection; no separate 1–2 second routing classifier |
| Code-switching | Models can attempt it; no token-level language router or correctness guarantee |
| 500 ms latency | Target, not an end-to-end guarantee; resident inference, bounded final-priority queue and latest-only queued previews; cleanup starts after release |
| Coding/CLI syntax | App-specific LLM prompts, deterministic casing commands, no automatic Enter; terminal multiline requires copy |
| Whitespace | Local transforms preserve code, API parser preserves returned whitespace, snippets remain literal |
| Editor file tags | Spoken explicit file reference → @path in Cursor/Windsurf; file existence not resolved via AX |
| Developer vocabulary | Local jargon spellings plus vocabulary/decoder bias; no custom acoustic fine-tuning |
| Virtual microphone | Not implemented; no installed audio output driver |
| Desktop meeting recording | Native system audio plus optional microphone, timestamp alignment, separate aligned source WAVs alongside the mix, CLI control |
| Speakers | Real local neural diarization into anonymous labels; no speaker identity recognition |
| Meeting summaries/action items | Local Ollama adapter, action evidence IDs/exact quotes validated against original spans; per-chunk transcript checkpoints with --output; requires separate model/runtime |
| Cleanup levels | None/Light/Medium/High, conservative through polished; temperatures 0.0/0.1/0.2 |
| Failure recovery/retry | Durable delivery intent/outcomes prevent ambiguous replay; local WAV/JSON journal, startup notice, searchable history with copy, one-tap retry and saved-text Copy CLI |
| Timer/bubble/opacity | Native notch panel and timer; click-through animated rainbow cursor halo; opacity slider and amplitude width are absent from the current UI |
| Whole-word delete | Native Option-Delete through menu command; no global key-repeat acceleration hook |
| Copy last transcript | Native NSPasteboard button/menu and CLI |

The live-text prototype writes local STT previews into a tracked range in compatible fields and applies final cleanup to that range without a second insertion. It requires readable text and editable AX text/selection; terminals and unsupported controls retain final-only insertion. Live updates stop when the user changes the field or caret. The halo decorates the existing mouse pointer rather than replacing it system-wide. Neither the new native visuals nor app-specific live mutation are proven by unit tests alone.
