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
| `insert snippet signature` | Insert the stored `signature` exactly, including whitespace. The entire draft must be this invocation, with optional terminal punctuation. |
| `camel case user account id end name` | `userAccountId` in a developer/terminal application. |
| `snake case user account id end name` | `user_account_id` in a developer/terminal application. |
| `pascal case user account id end name` | `UserAccountId` in a developer or terminal application. |
| `kebab case user account id end name` | `user-account-id` in a developer or terminal application. |
| `mention file src/main.rs end file` | `@src/main.rs` in Cursor or Windsurf. The path must already be transcribed literally. |

For identifiers, say “end name” to close the command. When the recognizer hears “and name” instead, MicDrop accepts it only at the end of a standalone identifier command with at least two words. It drops a single trailing sentence mark in that case. Inline code requires the explicit ending.

These are reserved spoken phrases. The parser does not infer arbitrary natural
language corrections or know which files exist. `next point` has no effect outside
an explicitly started numbered list. Corrections edit the current draft, not text
already present in another application.

All cleanup is local. None retains fillers. Light, Medium and High remove common English fillers such as `um`, `uh` and `erm` in prose. The engine keeps `like` because it can carry meaning. Code and terminal contexts skip filler removal.

“Um. We should go.” becomes “We should go.” In “The word um is a filler.” the word stays. The same protection applies to recognized quotations, inline code and comments. Speech recognition can omit a literal word before the text engine sees it.

### Spoken corrections

For names that sound alike, say the original name and spell the replacement.
“Call Sarah. Replace Sarah with spelled S A R A.” produces “Call Sara.”
You can also say “Call John. Replace John with letters Juliet Oscar November.”
to get “Call Jon.” These commands operate on the last matching phrase in the
current prose draft. Pause after the command before dictating more text.

Spelling accepts 2–32 English letters, using individual letters or the phonetic
alphabet. The result starts with a capital letter. An all-capital acronym stays
in capitals. Use the Dictionary editor for exact mixed case or accented names.
If the original phrase is missing or an explicit spelling is incomplete, review
the draft before sending. MicDrop can only match the words the recognizer heard.

“Book a room for Monday, replace Monday with Friday, scratch that.” removes
the booking sentence. The discarded change does not count toward a suggestion.

Light, Medium and High recognize short English corrections with “no, I mean” when the words on either side look like dates, times, numbers or capitalized names. For example, “Meet on Tuesday, no, I mean Wednesday.” becomes “Meet on Wednesday.” The command revises the previous word only. To change a longer phrase, use `replace X with Y`.

The recognizer may add sentence breaks inside a correction. “Call Emma. No, I mean Alice tomorrow.” becomes “Call Alice tomorrow.” A dollar sign stays with the corrected amount. During live dictation, the previous preview stays in place while the correction cue or replacement is still provisional.

Medium and High also remove short repeated starts such as “We should we should go.” They preserve common emphasis such as “very very” and grammatical repetition such as “had had”. The recognition rules are conservative heuristics. Use None for verbatim repetitions and review names and numbers before sending.

High additionally checks a small set of English present-tense agreement errors at the beginning of a sentence. “She have two meetings.” becomes “She has two meetings.” and “They is waiting.” becomes “They are waiting.” The agreement check skips questions, recognized quotations, code and terminals.

High also capitalizes common lowercase English sentence starters after cleanup. For example, “Um, could you check the report?” becomes “Could you check the report?” The rule leaves unfamiliar words alone, so a missed proper name may still need a dictionary entry. Existing profiles keep their chosen level.

### Prose formatting

Medium and High recognize spoken and mixed-case email addresses, including
individual letters in usernames and domains. They lowercase addresses and URL
hosts while preserving URL path case. Use a cue such as “visit” before a
spoken web address or “call me at” before a phone number. Ten-digit local
numbers use three groups. Explicit +1 and +91 country codes are supported.

“One lakh fifty thousand rupees” becomes “₹1,50,000”. “Two point five million
dollars” becomes “$2.5 million”. “Twelve point five percent” becomes “12.5%”.
Direct schedule changes such as “Let's meet Monday, actually Wednesday” keep
the revised day. Questions and reported speech keep both days.

For prose of at least 40 words, cleanup fixes punctuation spacing, adds a
missing final period to a trailing word and starts paragraphs at sentence
transitions such as “However” and “Finally”. Longer passages can also break
at sentence boundaries. Explicit line breaks and structured text bypass this
paragraph pass.

### Dictionary

The SQLite `Store` persists manual vocabulary, snippets, and explicit correction
observations locally. Whole-word mappings respect Unicode boundaries and apply in
one pass (a replacement never cascades into another mapping).

The controller collects explicit replacements after verified delivery in prose.
Each spoken key counts at most once per original dictation. Retries, snippets,
automatic edits, and ambiguous correction chains are excluded. After three
matching observations, close spellings, spacing changes and casing corrections
enter the local dictionary automatically. For example, say “Call Sarah.
Replace Sarah with spelled S A R A” in three verified dictations. Future
dictations use “Sara”. Remove the entry in **Dictionary** to clear the rule
and its evidence. This feature does not monitor typing in other apps.

Other changes appear in **Dictionary Suggestions** after three matches.
A different replacement starts a fresh count. Dismiss clears the evidence.
Accept saves a manual entry. Existing dictionary entries always take priority.

Until accepted, suggestions stay out of text replacement and decoder hotwords.
The database stores spoken and written forms and a count locally, even before
the third observation. The separate CLI command `dictionary learn` promotes
three matching manual observations without going through the review window.
