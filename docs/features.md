# Feature status

Implemented does not mean verified in every macOS app. The bundled smoke tests exercise models and logic; permission-dependent live dictation and meeting capture require device testing.

| Requested feature | Current behavior |
| --- | --- |
| AI editing before insertion | OpenAI Responses cleanup, speculative per completed segment, four levels, timeout fallback |
| Filler removal | Local conservative removal; retains meaningful “like”; LLM also handles prose |
| Backtracking | Draft-local `scratch that` and explicit `replace X with Y` |
| Pause punctuation | Energy VAD, model punctuation, conservative punctuation when missing; no prosody model |
| Numbered lists | Explicit start/next point/end commands |
| Personal dictionary | SQLite, promotion after three matching applied spoken/manual corrections |
| Manual hotwords | Actual Parakeet modified-beam decoder boosts plus whole-word replacement; up to 512 supported phrases |
| Team dictionary/snippets/sync | Skipped as requested |
| Snippets | Exact verbal macro invocation; byte-preserved contents bypass LLM |
| Context-aware style | Local bundle/window-title tone selection; title never leaves Mac |
| Quiet speech | Bounded AGC and silence floor; environment calibration remains necessary |
| Universal fields | AX selected-text insertion, Unicode HID fallback for single-line text; inaccessible/protected fields fail safely |
| Native macOS | Rust with a small AppKit/CoreFoundation/Carbon/AVFoundation/ScreenCaptureKit bridge |
| 100+ languages | Not delivered: Parakeet has 25 languages; optional Whisper offers broader coverage |
| Language detection | Native model automatic detection; no separate 1–2 second routing classifier |
| Code-switching | Models can attempt it; no token-level language router or correctness guarantee |
| 500 ms latency | Target, not an end-to-end guarantee; resident inference and speculative cleanup implemented |
| Coding/CLI syntax | App-specific LLM prompts, deterministic casing commands, no automatic Enter; terminal multiline requires copy |
| Whitespace | Local transforms preserve code, API parser preserves returned whitespace, snippets remain literal |
| Editor file tags | Spoken explicit file reference → @path in Cursor/Windsurf; file existence not resolved via AX |
| Developer vocabulary | Local jargon spellings plus vocabulary/decoder bias; no custom acoustic fine-tuning |
| Virtual microphone | Not implemented; no installed audio output driver |
| Desktop meeting recording | Native system audio plus optional microphone, timestamp alignment, WAV persistence, CLI control |
| Speakers | Real local neural diarization into anonymous labels; no speaker identity recognition |
| Meeting summaries/action items | Local Ollama adapter, structured evidence-bearing JSON; requires separate model/runtime |
| Cleanup levels | None/Light/Medium/High, conservative through polished; temperatures 0.0/0.1/0.2 |
| Failure recovery/retry | Local WAV/JSON journal, startup notice, one-tap retry and CLI |
| Timer/bubble/opacity | Native floating window, timer, amplitude width, opacity slider |
| Whole-word delete | Native Option-Delete through menu command; no global key-repeat acceleration hook |
| Copy last transcript | Native NSPasteboard button/menu and CLI |

The current interaction is start/stop dictation, live preview, then one final insertion. It does not continuously overwrite text in the destination while you speak. This makes same-draft corrections reliable without editing the user's document speculatively.
