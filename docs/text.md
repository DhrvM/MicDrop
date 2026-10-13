# Dictation text behavior

The Rust `micdrop-text` crate transforms the complete raw draft, so speculative
previews can be recomputed without accumulating edits. `DraftBuffer` is an optional
raw segment accumulator. Only the orchestrator decides when to inject a result.

Local commands work without an API key:

| Say | Result |
| --- | --- |
| `scratch that` | Remove the previous clause or sentence from this draft. A clause without punctuation is removed in full. |
| `replace Tuesday with Wednesday` | Replace the last whole-word `Tuesday` earlier in this draft. End the correction with sentence punctuation before continuing. |
| `start numbered list buy milk next point buy tea end list Thanks.` | A two-item numbered Markdown list followed by `Thanks.` |
| `insert snippet signature` | Insert the stored `signature` exactly, including whitespace. The entire draft must be this invocation, with optional terminal punctuation. Skip LLM editing when `snippet_expanded` is true. |
| `camel case user account id end name` | `userAccountId` in a developer/terminal application. |
| `snake case user account id end name` | `user_account_id` in a developer/terminal application. |
| `mention file src/main.rs end file` | `@src/main.rs` in Cursor or Windsurf. The path must already be transcribed literally. |

These are reserved spoken phrases. The parser does not infer arbitrary natural
language corrections or know which files exist. `next point` has no effect outside
an explicitly started numbered list. Corrections edit the current draft, not text
already present in another application. Natural-language correction interpretation
can additionally occur in optional LLM cleanup.

None bypasses filler removal and OpenAI editing, while explicit commands and
vocabulary still apply. Light removes obvious English `um`, `uh`, and `erm` fillers
and asks for minimal punctuation/capitalization fixes. Medium additionally fixes
grammar and repetitions. High allows sentence-flow polishing without adding facts.
The word `like` is kept by deterministic cleanup because it frequently carries
meaning; the LLM is instructed to remove only discourse fillers. Local filler
stripping is skipped in code/terminal contexts to protect code identifiers and
whitespace. Unknown applications use neutral style.

The SQLite `Store` persists manual vocabulary, snippets, and explicit correction
observations locally. Whole-word mappings respect Unicode boundaries and apply in
one pass (a replacement never cascades into another mapping). Three consecutive
matching explicit corrections promote a learned mapping; conflicting observations
reset the evidence. Manual vocabulary takes precedence. LLM output is never used as
training evidence. This is a text override dictionary, not acoustic-model training
or decoder hotword weighting; decoder support is the transcription engine's job.
`extract_corrections(raw)` replays the draft and returns only explicit replacement
commands whose prior phrase matched. The orchestrator may pass these pairs to
`record_correction` once per original completed session; retrying the same cached
audio must not count as another observation.

`OpenAiEditor` uses a reusable connection-pooled HTTP client and the OpenAI Responses
API with `store: false`, no tools, no conversation history, and a configurable model
(default `gpt-4.1-mini`). It receives transcript text and the locally derived tone
profile. Window titles and bundle IDs are not sent. Credentials come from an
explicit constructor argument or `OPENAI_API_KEY`, are sensitive HTTP headers, and
are neither persisted nor logged. `store: false` disables response storage; it is
not a promise that a provider retains no data under its applicable API policy.

The default 1,800 ms total request deadline includes reading the body. API failures,
timeouts, refusals, incomplete responses, empty output, and obviously oversized
output return the local transcript with a short fallback reason. There are no
automatic retries in the latency-critical path. None and empty drafts make no API
call. Drafts over 32 KB retain local cleanup. The code preserves returned code
whitespace exactly; LLM fidelity is prompted but cannot be guaranteed. The caller
should not inject a speculative result until the draft has been finalized.

The Responses wire parser walks typed assistant message content instead of assuming
the first output item contains text. See the official [OpenAI text generation
guide](https://developers.openai.com/api/docs/guides/text) and [Responses migration
guide](https://developers.openai.com/api/docs/guides/migrate-to-responses).

Tests cover cross-segment backtracking, correction boundaries, list activation,
Unicode mappings, literal snippets, code whitespace, correction promotion, typed
API responses, an actual local HTTP mock, rate limits, and deadline fallback.
