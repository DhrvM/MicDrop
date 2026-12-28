# Validation report

## Local dictation and commands

### Repeating the shortcut stress test

Run `sh scripts/tests/carbon-handler.sh` on macOS. For each of the four
shortcut presets, the test sends 1,000 hold cycles and 1,000 hands-free
cycles directly to MicDrop's Carbon handler. It checks action counts after
each press, repeat and release. It also exercises stale events, incorrect
registration IDs and recovery after a lost release.

The test uses synthetic events and a simulated primary key. It never registers
a system shortcut or starts the microphone. Physical shortcut delivery and
text insertion in the intended app remain separate checks.

### Manual recovery after a missing release in 0.1.29

The headless shortcut test simulates a hold whose first physical key sample
arrives late, followed by a lost Carbon release. The controller leaves the
recording alone until the user clicks Stop or Cancel. After that action, a
release with the primary key up or two consecutive key-up samples clear the
old hold without sending another stop. A fresh hold can then start normally.
The timer already runs every 50 ms. No additional keyboard monitoring is used.

This recovery requires a user action when the key was never observed down.
The case where MicDrop actually sees the key down still uses automatic
release recovery. See `sh scripts/tests/panel-state.sh` for both cases.

### Replayed shortcut presses in 0.1.28

On 0.1.27, replaying a timestamped press after its release emitted a second
start and left the shortcut down. The new regression failed against that
controller. In 0.1.28, a known press timestamp must be newer than the last
accepted edge. Equal-time releases can still finish a tap. An ignored
repeat cannot suppress a delayed release. Unknown timestamps retain the
existing behavior.

Run `sh scripts/tests/panel-state.sh` to exercise those cases, including
recovery by key sampling, reset and hands-free mode. This is a simulation.
If a press arrives after the physical key is up, the key is never observed
down and the release event is lost, the next press can still merge with the
previous hold. The timer cannot distinguish that case from unavailable key
state during a long recording. Physical quick taps and long holds still need
testing.

### Chrome focus and insertion in 0.1.27

In two new Chrome profiles, looking up the focused element returned
`kAXErrorNoValue` for both a selected word in a contenteditable document
and an empty textarea. Reading the application role first made both fields
available. MicDrop now reads that role for Chrome, Slack, Grok Bot and
Codex, then briefly retries missing focus while the same app stays active.
It does not change accessibility settings.

Run `sh scripts/tests/chrome-focus.sh` on a logged-in Mac with Google Chrome
in Applications and Accessibility granted to the runner. It opens two
disposable profiles in sequence. The check passed for both the empty field
and the six-character Monday selection. It checks the proposed replacement
in memory. It does not type, paste or send anything in Chrome.

For a real paste, run `sh scripts/tests/chrome-focus.sh --paste` between
dictations. Both modes bring the disposable windows to the foreground.
The paste mode temporarily replaces the system clipboard, so save anything
important first. It uses the same delivery path as the app and checks the
resulting text and caret. Both pages are local and have no submit action.
This check does not exercise the microphone, shortcut or third-party sites.

### Presses during startup and delivery in 0.1.26

The native callback timestamps start and toggle requests before putting them
on the controller queue. The controller compares them with the completion
time of the previous take. A press queued during a blocking paste cannot
start a new recording afterward. A fresh press after completion is eligible.
The notch explains a missed start for up to three seconds, while recording,
success and delivery problems take precedence.

The workspace passed 222 Rust tests, formatting and Clippy. All nine native
suites passed, including shortcut registration with Stress 0.1.25 running.
The busy and ready notices fit the floating and notch previews, followed by
the compact recording indicator. Both local engines produced unchanged
cleanup results on 208 cached recognitions. The timing checks use simulated
press times. A physical rapid restart during a live ChatGPT paste remains
a manual check.

### Shortcut release and ChatGPT insertion in 0.1.25

The native panel test drives 100 simulated holds per preset (400 total).
Each hold includes a transient false sample and a missed release. Separate
cases exercise stale timestamps, rapid taps, modifier-first release,
hands-free toggles and sleep cancellation. The permissions suite routes
synthetic Carbon events through the registered handler and timer with
mock key state. The controller checks that releasing a shortcut cannot
stop a manually started take.

The composer tests cover missing selection ranges and visible placeholders.
The WebKit test uses a private pasteboard and verifies text, caret, Undo
and no submit. The installed ChatGPT app on this Mac reports bundle ID
`com.openai.codex`. A read-only check on version 26.1218.51550 found a
focused AXTextArea with a readable string and valid selection range. The
check recorded no draft text. Physical key events and live voice delivery
in that app require a separate check.

The workspace passed 216 Rust tests, formatting and Clippy. All nine
native suites passed. The separate permissions and panel tests also
passed three consecutive runs.

### Weekday and time corrections in 0.1.24

With High cleanup, test a change of both weekday and time in one correction.
For example, “Meet Monday at three PM. Actually make that Wednesday at
four PM.” should keep just Wednesday at 4 PM. Check that a partial time
doesn't replace the original and that “Monday at three PM and Wednesday
at four PM” preserves both appointments.

Three macOS voices (Samantha, Daniel and Karen) each read four compound
corrections, three controls and one weekday-only correction. The new rule
was developed against these synthetic examples, including decimal clock
punctuation from local Parakeet. The set measures command handling on those
examples. A live microphone and a paired Wispr Flow trial remain separate
checks.

The 0.1.24 release kept the intended schedule in 12/12 compound examples,
up from 0/12 on 0.1.23. Eleven sentences matched exactly. In the remaining
one, Parakeet heard “Scheduled a meeting” for “Schedule the meeting”.
Both versions preserved all nine controls and handled the three weekday-only
corrections. All 24 raw recognitions matched across builds. The 69 additional
text checks, 215 Rust tests and nine native suites passed. Cleanup output
was unchanged on 208 cached English recognitions.

### Inline snippets in 0.1.23

On this Mac, Samantha, Daniel and Karen each read three intended commands
(address, email and multiline sign-off) and three controls (negation, question
and plain mention). Local Parakeet decoded “end snippet” as “and snippet” in
all nine intended commands. The parser leaves “and snippet” literal. With
“finish snippet”, 0.1.23 produced 9/9 exact expansions versus 0/9 when
replaying the same recognition text on 0.1.22. Both kept 9/9 controls
unchanged. These synthetic examples guided command design. They do not
measure human speech accuracy or delivery into ChatGPT.

The workspace passed 209 Rust tests, formatting, Clippy and nine native
suites. Cleanup stayed unchanged on 208 cached English results. The mounted
Stress app passed signature verification and its executable matched 150
recognition replays and 100 parser fixtures. Real shortcut presses,
Bluetooth changes and live ChatGPT delivery still need hands-on checks.

### Shortcut discovery in 0.1.22

MicDrop asks macOS to register the preferred shortcut even if another
MicDrop build is running. An implicit default can fall back to
Control–Option–Shift–Space at launch. A shortcut explicitly chosen in
setup stays preferred. If it's unavailable, **Find Shortcut** searches
the four presets for this session. Select a shortcut yourself to save it.

Run `scripts/tests/permissions.sh` with MicDrop Stress closed. The test
uses a separate preferences suite, real shortcut registrations and
app-local press and release events. Check that an occupied shortcut
stays with its owner, a temporary choice leaves the preference intact
and a relaunch recovers the original choice once it becomes available.
An armed test must consume both events even if setup loses focus. Closing
setup before pressing the keys cancels the test.

The test simulates permission status. It cannot establish physical key
delivery, microphone access or dictation into a separate app. Use the
[stress checklist](stress-test.txt) for those steps.

### Local audio review in 0.1.20

We replayed the same WAV files through the 0.1.19 and 0.1.20 release
binaries using local Parakeet and `transcribe --clean --cleanup high`.
The first group contains the development clips from 0.1.19. The second
uses four new requests and three controls each from Samantha, Daniel
and Karen. Each count compares the full sentence to the intended text.

| Clip group | 0.1.19 exact | 0.1.20 exact | 0.1.19 ignoring final periods | 0.1.20 ignoring final periods |
| --- | ---: | ---: | ---: | ---: |
| Original correction clips | 10/15 | 14/15 | 11/15 | 15/15 |
| New correction clips | 10/12 | 10/12 | 11/12 | 11/12 |

All 24 controls produced the same raw and cleaned text across builds.
On the four improved clips, the recognition time reported by the CLI
increased by 287–322 ms, with a median increase of 319.5 ms. This is a
single paired run on this Mac and excludes insertion and endpoint delay.
Raw and Medium transcription preserved the original recognition results
on all four clips.

One new alarm request lost the entire second time. The first transcript
ended in “Actual a.m.” and had no replacement minute to check, so MicDrop
kept the original. Two other outputs lacked a final period. The benefit
was confined to the original development clips. No human voice or live
editor was involved in this comparison.

### Scheduling requests in 0.1.19

On this Mac, five time corrections and five ordinary sentences were
synthesized with each of Moira, Rishi and Tessa. Both builds processed
the same 30 local Parakeet transcripts with High cleanup. The corrections
covered scheduling a meeting, booking a time, moving an appointment,
setting an alarm and rescheduling a call.

| Result | 0.1.18 | 0.1.19 |
| --- | ---: | ---: |
| Exact corrected sentence | 0/15 | 10/15 |
| Match ignoring final periods | 0/15 | 11/15 |
| Ordinary transcripts preserved | 15/15 | 15/15 |

In four clips the recognizer returned “Actu” or “Actual” in place of
“actually”. Two of those also lost part of the time. Cleanup left those
transcripts alone. These development clips exercise a specific command.
They do not estimate accuracy on spontaneous speech.

The [scheduling tests](../crates/text/tests/scheduled_time_corrections.rs)
cover explicit clocks, participant names, reported speech, questions
and trailing prose. Preview tests check that an incomplete time does
not overwrite the previous draft.

### Microphone recovery in 0.1.18

The audio tests simulate two inputs with the same name, a full event
queue and a pending microphone error at shutdown. A controller test
writes three groups of samples around a simulated fault and overflow,
then reopens the recovery WAV and checks that all 560 buffered samples
were saved. Samples lost before they entered the queue cannot be recovered.

Notice tests check the actions shown after a stall, lost audio, an unsafe
live rollback or a failed recovery write. The nine native suites passed,
including shortcut transitions and paste verification in a private WebKit
editor. Physical Bluetooth switching, real speech and the ChatGPT editor
still need hands-on testing.

### Spoken clocks and live previews in 0.1.17

High cleanup now accepts English words, digit pairs and dotted times in
an explicit AM/PM correction. The [clock tests](../crates/text/tests/spoken_clock_corrections.rs)
exercise each of the 720 hour and minute combinations once, rotating
through six cue forms. All passed. A separate CLI check preserved 288
controls, including ambiguous questions, invalid times and trailing prose.
Preview tests cover incomplete targets and the transition to a complete
time. They simulate recognition boundaries without a live microphone.

Moira, Tessa and Rishi read six additional prompts each at 165 words per
minute. The first three asked for a final time of 9:45 AM, 10:15 PM or
2:50 PM. The other three described opening hours, added a request to
bring copies or gave a time range. We compared both versions on the
same recognized text and checked the intended times independently of
sentence punctuation.

| Synthetic speech inputs | 0.1.16 | 0.1.17 |
| --- | --- | --- |
| Earlier time edits | 4/6 | 5/6 |
| Additional time edits | 6/9 | 8/9 |
| Ordinary speech unchanged relative to 0.1.16 | — | 15/15 |

The remaining two misses contained “leave as” or “Actu” in place of
“leave at” or “actually”. These development examples helped refine the
parser. The broader 150-clip suite is separate. Replaying its saved
transcripts left all 150 outputs unchanged at 109 exact matches. All
100 parser outputs and 208 cached English results also stayed the same.

### High cleanup in 0.1.16

The paired comparison uses the same 150 Parakeet clips as 0.1.13. The
0.1.15 executable reproduced all earlier High results from the saved
transcripts before the comparison. Three High parser expectations changed
to reflect the intended edits. The audio expectations and Medium fixtures
are unchanged.

High matched **109/150** audio drafts exactly, up from **106/150**.
All recognized transcripts were identical between runs. Three final drafts
improved and none regressed. The spelling group rose from 8/12 to 10/12
with the corrections to Sara and Stephen. Time and other backtracks rose
from 28/48 to 29/48 with the change to 4:15 PM. All 100 parser cases and
five literal checks passed. Strict audio scoring still fails on 41 clips.

To check the time rule separately, Moira, Tessa and Rishi each spoke four
prompts at 165 words per minute. These clips helped refine the rule.

| Prompt | Outcome in High |
| --- | --- |
| Leave at eight AM. Actually nine AM. | 2/3 kept only 9 AM. One transcript said “leave as”. |
| Call me by two thirty PM. Actually three fifteen PM. | 2/3 kept only 3:15 PM. One transcript used number words throughout. |
| We close at five PM. Actually six PM is when the doors lock. | 3/3 retained both times. |
| Meet at seven AM. Actually, bring the notes. | 3/3 preserved the request. |

Replaying two cached English runs through both binaries left all 208 High
outputs unchanged. The runs include reader and command transcripts from
both Parakeet and Whisper. These are repeated observations of the same
prompts. They do not establish accuracy with live microphones.

### Shortcut checks in 0.1.15

Run `scripts/tests/permissions.sh` in a logged-in Mac session with
MicDrop Stress closed. The fixture registers shortcuts with macOS,
simulates permission states and setup focus, and delivers events directly
to the test app. Physical key delivery and focus still need a manual check.

For a physical test, open Permissions & Shortcut and press the displayed
keys. Check for confirmation on both press and release. The microphone
should stay off. Close setup, focus a disposable TextEdit document and
try both modes. In hands-free mode, release the keys, speak a sentence
and press again to finish. Check for one draft and a stopped microphone.
Repeat after relaunch to verify the saved choice. See the
[stress checklist](stress-test.txt) for longer trials.

### Last-word edits in 0.1.13

In one dictation, pause after “Meet Thursday” and say “replace the last
word with Friday”. The draft should read “Meet Friday.” The new command
also accepts “change the last word to Friday”. It requires a recognized
pause marked by punctuation and a single replacement word. Questions
such as “How do I change the last word to Friday?” should stay intact.

The [positional suite](../tests/spoken-positional.json) adds eight
prompts, each recorded with Samantha, Daniel and Karen. On the same
recordings, the four new editing prompts went from 0/12 exact drafts in
0.1.12 to 12/12 in 0.1.13. All 12 controls preserved the recognized
words. One voice omitted “last word” from the discussion prompt, so
11/12 controls matched the intended draft exactly.

Three additional voices (Moira, Rishi and Tessa) produced eight exact
edits in nine trials. One voice yielded “sweeter” for “sweater”.
Both discussion prompts were preserved across all three voices.

Run `scripts/tests/spoken-edits.sh --lists --positional --corrections --backtracks --cleanup high --strict`.
The combined suite passed 100/100 supplied transcripts and 5/5 literal
checks. Strict scoring still fails with 106/150 exact audio drafts.
The synthetic results measure these particular prompts and voices.

### Correcting dates and times in 0.1.12

The last eight prompts in [the correction suite](../tests/spoken-backtracks.json)
add 24 clips from Samantha, Daniel and Karen. The same recordings were used
for both releases. At High, exact matches rose from 0/24 to 8/24. A manual
review separates missed corrections from differences in written form.

| New prompts | Intended behavior in 0.1.12 | Exact drafts |
| --- | --- | --- |
| Replace a time | 7/9 | 7/9 |
| Replace a date | 6/6 | 1/6 |
| Preserve quotes and ordinary speech | 9/9 | 0/9 |

In two recordings, the recognizer dropped “make that” or heard “make the”.
Both drafts kept the original wording. Five corrected dates used forms
such as “April 15th” or “the 15th of April” where the target was “April 15”.
The nine controls preserved the recognized text exactly. Their capitalization,
punctuation or date style differed from the fixed audio targets.

The [calendar test](../crates/text/tests/date_correction_boundaries.rs)
checks seven targets for each month in both Medium and High. A bare day
can replace the day at the end of a draft. Additional words such as
“23 dollars” keep the correction literal. With no year, February 29 is
allowed. Replaying 120 clean and noisy reader transcripts through both
levels gave the same drafts as 0.1.11.

Run `scripts/tests/spoken-edits.sh --lists --positional --corrections --backtracks --cleanup high --strict`.
The combined run passed 89/89 supplied transcripts and 5/5 literal checks.
Strict scoring still fails with 83/126 exact audio drafts. These synthetic
voices and development prompts do not establish live dictation accuracy.

### Changing your mind while speaking

Run `scripts/tests/spoken-edits.sh --backtracks --cleanup high --strict`
after building the release binary. Repeat with `--cleanup medium`. To
replay recordings, pass `--audio-dir` with the base clips at its root and
the [additional prompts](../tests/spoken-backtracks.json) in `backtracks/`.
The original 24 clips below use Samantha, Daniel and Karen at 160 words per minute.

| Prompt group | High in 0.1.10 | High in 0.1.11 |
| --- | --- | --- |
| Change a weekday twice | 0/3 | 3/3 |
| “Sorry, I mean” with a weekday | 0/3 | 1/3 |
| “Make that” with a price | 0/3 | 3/3 |
| “Actually make that” with a contact | 0/3 | 2/3 |
| Ordinary speech and reported examples | 9/9 | 9/9 |
| Subject–verb agreement after a hesitation | 0/3 | 2/3 |

High matched 20 of 24 intended drafts, up from 9. Medium matched 20,
up from 11. The grammar prompt has different targets because Medium
removes the hesitation and leaves the original grammar intact. The four
misses included two instances of “Meet” becoming “Me”, a misheard contact
command, and “Come” in place of “Um”. Strict scoring still fails.

In a separate check with Moira, Rishi and Tessa, all three voices
produced the intended final weekday after two corrections and preserved
“We can make that decision in June.” One voice transcribed “chairs” as
“charas” and the parser left that word unchanged. These development
checks used synthetic speech. Live accuracy still needs measurement.

For a check on ordinary prose, replaying 30 reader clips with two
recognizers in clean and noisy conditions gave 120 transcripts. In both
Medium and High the resulting drafts matched 0.1.10 on all 120 inputs.
These are repeated readings of the same material, so this check cannot
establish a general false correction rate.

### Spoken lists

Run `scripts/tests/spoken-edits.sh --lists --cleanup high --strict` with the
release binary. The [list fixtures](../tests/spoken-lists.json) use the same
expected draft for Samantha, Daniel and Karen at 160 words per minute.
Adding `--corrections --positional` runs the other command groups too.

| Prompt group | 0.1.9 exact drafts | 0.1.10 exact drafts |
| --- | --- | --- |
| Bullet lists | 0/9 | 6/9 |
| Numbered lists | 2/3 | 2/3 |
| Discussing list commands | 3/3 | 3/3 |

Three of the four misses used a comma after the heading where the prompt
had a period. One voice produced “next points and update” for “next point
send update”. The parser kept that phrase in one item. Strict scoring
counts all four as misses.

Three more synthetic voices (Moira, Rishi and Tessa at 165 words per minute)
produced the expected bullet counts in all nine additional list trials.
All three preserved “The guide says start bullet list before adding items.”
The item counts measure structure only. All three voices yielded “by snacks”
for “buy snacks”, for example.

### Correcting the last word

Run `scripts/tests/spoken-edits.sh --positional --cleanup high` with the
release binary. The [last-word fixtures](../tests/spoken-positional.json)
originally included four spelling prompts and a discussion of the command. Each was
spoken by Samantha, Daniel and Karen at 160 words per minute.

On the same 12 correction transcripts, 0.1.8 left every command in the
draft. The new parser produced 10 exact drafts. In two clips the recognizer
heard “Contact Sara” as “Contacts error”. Correcting the last word yielded
“Contacts Sara”, leaving the first error intact. The three discussion clips
preserved the recognized words without executing the command. All three
differed from the original prompt in how they represented the letters.
That leaves 10 of 15 exact audio matches under strict scoring.

In a separate check, Moira, Rishi and Tessa at 165 words per minute each
spoke the following prompts. High cleanup matched the nine intended edits
and left all three discussion transcripts unchanged.

| Prompt | Expected draft |
| --- | --- |
| Please call Sarah. Replace the last word with spelled S A R A. | Please call Sara. |
| Email John, replace last word with letters Juliet Oscar November. | Email Jon. |
| Meet Brian. Replace the last word with spelled B R Y A N. | Meet Bryan. |
| I said replace the last word with spelled S A R A. | Keep the recognized text verbatim. |

These synthetic voices test a specific command. Live microphone performance
and natural speech accuracy remain unmeasured by this exercise.

### Spelled names and dictionary review

Run `scripts/tests/spoken-edits.sh --corrections` after building the release binary.
It runs the original suite and adds [eight correction prompts](../tests/spoken-corrections.json)
spoken by Samantha, Daniel and Karen at 160 words per minute. The parser is
also checked against each distinct transcript observed in this development set.
For a replay, supply `--audio-dir` with the original clips at the root and
the additional voice clips in `edits/` and `spelling/`.

On these 24 additional clips, the 0.1.7 editing path produced 8 exact matches.
The updated path produced 17. All 12 distinct transcript checks passed.
These clips informed the implementation. They do not establish accuracy on
other speakers or microphones.

| Prompt type | Exact speech outputs |
| --- | --- |
| Tuesday to Wednesday and Jane to June | 6/6 |
| Sarah to Sara by pronunciation alone | 0/3 |
| Sarah to Sara by spelling S A R A | 3/3 |
| Phonetic spelling for Sara, Jon and Stephen | 5/9 |
| Replace followed by scratch that | 3/3 |

The recognizer wrote Sarah twice in all three pronunciation-only trials.
Phonetic failures included a mismatched original name and misheard alphabet
words. An unmatched command can remain visible in the draft. Strict speech
evaluation still fails.

The dictionary tests use temporary databases. They check approval, dismissal,
stale suggestions, legacy entries, deduplication, and exclusion of unverified
or retried dictations. The AppKit fixture uses synthetic entries and a mock
library bridge. The Rust tests exercise the store and request handler separately.

### Spoken corrections

Run `scripts/tests/spoken-edits.sh` for Medium and add `--cleanup high` for High. Use the same `--audio-dir` for paired runs. The optional High parser expectations cover sentence capitalization after a filler and a paragraph break. Both modes use identical end-to-end expectations. Add `--strict` to fail on any end-to-end mismatch.

| Cleanup | Supplied transcripts | Literal checks | Exact outputs from speech |
| --- | --- | --- | --- |
| Medium | 24/24 | 5/5 | 16/24 |
| High | 24/24 | 5/5 | 17/24 |

High recovered the capital C in “Could you check the report?” after removing “Um,”. Seven end-to-end misses remain, so neither mode passes strict evaluation. Replaying 30 reader clips across two recognizers and two noise conditions produced 120 hypotheses. High changed nine, each by capitalizing a single letter. These are repeated observations of the same 30 clips.

The [spoken edit suite](../tests/spoken-edits.json) contains 24 short English prompts. Twelve use Samantha, Daniel and Karen at 160 words per minute. The other twelve use Moira, Rishi and Tessa at 165. Each case records the synthetic prompt, an observed Parakeet transcript, the expected edit for that transcript and the intended end-to-end text. The two expectations differ when speech recognition already lost information.

Using the same clips, the 0.1.4 build matched 9/24 intended outputs. The updated medium cleanup matched 16/24. All nine earlier matches survived. The seven gains came from correcting two dates, one name, two amounts and a time, and retaining a literal “um”. Remaining misses included misheard words, missing words, case and punctuation. Synthetic speech does not establish live microphone accuracy or a comparison with Wispr Flow.

### Paired punctuation checks

For a separate development check, synthesize each prompt below with the installed Samantha, Daniel and Karen voices at 160 words per minute. Use 16 kHz mono WAV, Parakeet v3 and High cleanup. Run the prompt through `micdrop transcribe --json`, then pass the recognized text to `micdrop --cleanup high text`. These prompts helped tune the commands and do not measure performance on unseen speech.

| Spoken prompt | Intended output | Exact matches |
| --- | --- | --- |
| She said insert open quote see you soon insert close quote insert period | She said “see you soon”. | 3/3 |
| The meeting insert open parenthesis tomorrow insert close parenthesis is confirmed. | The meeting (tomorrow) is confirmed. | 3/3 |
| We need a plan insert em dash today. | We need a plan — today. | 2/3 |
| Um, could you please call me tomorrow? | Could you please call me tomorrow? | 2/3 |
| The phrase insert open quote is a command. | The phrase insert open quote is a command. | 3/3 |

The two misses contained “insert M-” and “Come, could you please call me tomorrow?” The text engine left those ambiguous words alone.

### Identifier and filler follow-up

On the same saved English hypotheses, the standalone identifier ending “and name” improved Whisper from 12/22 to 13/22 exact commands on clean speech and from 8/22 to 9/22 at 15 dB SNR. The newly correct result was `requestUserId`. Whisper still decoded “ms” as “miss” in a different identifier, producing `retry_delay_miss`. Parakeet remained at 10/22 clean and 9/22 with noise. Both engines passed all 26 direct text and 28 safety cases in both conditions. The editor left all 30 reader transcripts unchanged in each run.

A separate local Parakeet experiment compared the standard decoder with the same decoder biased toward 11 fixed English command phrases. On the same 22 clean command clips, exact matches fell from 10 to 6. Across the 30 reader recordings, word error rate increased from 2.30% to 3.15%. The two full passes took 21.8 and 23.1 seconds respectively, excluding model loading. We kept the standard decoder and left personal dictionary bias available.

### Initial local-only build

Three consecutive parallel workspace runs passed all 106 tests. An earlier run during integration failed the single-instance lock test once. It passed in isolation with serial execution and did not recur in those three runs.

The English suite replayed saved hypotheses for both backends. No models were retrained or remeasured. All four runs passed 26/26 exact text commands and 28/28 safety checks, with no edits to the 30 ordinary reader transcripts per run.

| Recognizer | Exact spoken commands, clean | Exact spoken commands, 15 dB SNR |
| --- | --- | --- |
| Parakeet | 10/22, previously 9/22 | 9/22, previously 8/22 |
| Whisper | 12/22, unchanged | 8/22, unchanged |

Parakeet recognized the closing cue as “and list” on both recordings. The parser now accepts that variant only at the end of an active numbered list with at least two items. No previously passing command regressed. These synthetic prompts do not measure live field insertion, the new punctuation vocabulary, or parity with other apps.

## Earlier builds

The following dated results cover earlier builds. Remote cleanup and API-key setup have since been removed from dictation.

## Mac parity pass

The [comparison plan](wispr-flow-parity.md) lists the outstanding paired trials. The Rust workspace passed 88 tests with local loopback allowed. The native panel, insertion predicate, AppKit library and both simulated notch layouts passed. Tests include abrupt process exit after saving live intent, mismatched recovery metadata, duplicate transcript previews, case-insensitive history search, literal multiline snippet storage, shortcut duplicates, sleep cancellation, and simulated microphone faults.

A synthetic cleanup request returned HTTP 401. The local sentence survived unchanged. Successful live remote cleanup, physical Bluetooth switching, global hotkey delivery, application-specific AX mutation and single-step undo remain unverified. No direct product benchmark was run.


## October 17 reliability implementation

See [implementation progress](implementation-progress.md) for scope, remaining work and test instructions. The workspace passes **75 tests**, strict Clippy and formatting. Offline model-installer fixtures pass. The release bundle builds and its local ad-hoc signature validates. No live microphone, Accessibility insertion or OpenAI request was exercised in this pass.

The official 3.845-second Parakeet fixture returned the expected text: 549 ms model load, 249 ms cold inference, 240 ms warm median and 242 ms p95 over ten warm iterations. This excludes endpointing, cleanup and insertion; it is not an end-to-end or product comparison.

## October 13 live UI prototype

- `scripts/cargo.sh test --workspace --offline`: **46 tests passed** (9 root, 8 CLI, 10 audio, 3 platform, 16 text). Mock HTTP tests require local loopback access.
- Strict workspace Clippy and formatting checks passed. The release app rebuilt, ad-hoc signing succeeded, and Info.plist validation passed.
- New coverage checks live-session finalization versus fallback insertion, blocked-session behavior, empty final drafts, persisted retry eligibility, and compatibility with older recovery JSON. Existing CLI UUID/path validation still passes.
- The microphone-free `preview` process launched. Native notch controls were inspected, and Start/Stop transitioned from listening to cleanup. The preview was closed afterward.
- The window screenshot tool captured the notch but did not capture the separate cursor halo; halo appearance, pointer tracking across displays, and Reduce Motion still require visual device testing.
- Real live AX dictation, selection replacement/cancellation with emoji, focus interference, undo grouping, and rich-text preservation have **not** been verified through this preview. It is simulated UI only and does not insert text.
- OpenAI cleanup remains mock-tested only. The prototype runs final cleanup after stopping, so the previous speculative-latency behavior no longer applies.

## October 12 baseline

Measured on the development Apple Silicon Mac, macOS 27.0.1, Rust 1.99.0, on October 12, 2026. Results are a development baseline, not a comparison against Wispr Flow.

## Automated checks

- `scripts/cargo.sh test --workspace --offline`: **44 tests passed** (including eight CLI subprocess tests).
- `scripts/cargo.sh clippy --workspace --all-targets --offline -- -D warnings`: passed.
- Rust formatting check: passed.
- Release bundle built, ad-hoc code signature applied, Info.plist validated.
- `otool -L`: final executable depends on Apple system libraries/frameworks, with no external Python or ONNX dylib installation required.
- Native app launched; menu-bar process and floating panel reached **Ready** with Parakeet loaded. The rendered timer, Start, Copy, Retry, Cancel, and opacity slider were inspected.

Tests cover API response parsing and request shape, no-call cleanup mode, API timeout/HTTP failure fallback, SQLite promotion rules, Unicode dictionary boundaries, snippet byte preservation, corrections/lists/coding transforms, WAV persistence, recovery path validation, AGC/silence, bandlimited resampling, VAD boundaries, timestamped mixing, and native callback ownership/overflow.

## Local model comparison

MicDrop source build `3d8caf7`, release mode, macOS 27.2.1, MacBook Pro with Apple M5 Pro and 48 GB of memory. Each model ran in its own process with four CPU threads and the same 3.8450625-second English sample. These results describe the CLI benchmark, not the memory use of the menu bar app or the delay from releasing the shortcut to seeing text. No other dictation app was measured.

| Measurement | Parakeet v3 int8 | Whisper Turbo |
| --- | ---: | ---: |
| Model load | 528 ms | 642 ms |
| First transcription | 246 ms | 1,946 ms |
| Warm median | 242 ms | 1,917 ms |
| Warm p95 | 243 ms | 1,942 ms |
| Peak memory footprint (bytes) | 1,167,706,008 | 2,309,343,632 |
| Maximum resident set size (bytes) | 1,185,824,768 | 2,326,937,600 |

The CLI times 21 transcriptions after one warm-up. macOS `/usr/bin/time -l` measures the entire process including startup and model loading. The README uses decimal GB for peak footprint. Both models returned the same words with different punctuation. The [English reading baseline](../evals/english/README.md#first-baseline) measures word errors separately across 30 clips. Results can vary with hardware, speech, background noise and clip length.

To repeat from the repository root with both models installed, run these commands in Bash.

```bash
./scripts/cargo.sh build --release --locked --bin micdrop
export MICDROP_DATA_DIR="$(mktemp -d)"
parakeet="$PWD/models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"
for backend in parakeet whisper; do
  model="$parakeet"
  if [ "$backend" = whisper ]; then model="$PWD/models/sherpa-onnx-whisper-turbo"; fi
  printf 'backend = "%s"\nthreads = 4\n' "$backend" > "$MICDROP_DATA_DIR/$backend.toml"
  /usr/bin/time -l ./target/release/micdrop --config "$MICDROP_DATA_DIR/$backend.toml" \
    --model-dir "$model" benchmark "$parakeet/test_wavs/en.wav" --iterations 21
done
```

## Parakeet measurements

Input: `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/test_wavs/en.wav`, 3.845 seconds of speech, distributed with the official sherpa-onnx model archive. Four CPU threads, quantized model, no hotwords.

| Measurement | Result |
| --- | --- |
| Model load | 577 ms |
| First inference | 262 ms |
| Warm median, 10 iterations | 243 ms |
| Warm p95, 10 iterations | 245 ms |
| Real-time factor | 0.0632 |

Expected and actual text: “Ask not what your country can do for you, ask what you can do for your country.” The full CLI VAD/transcription path also returned this text and token timestamps. A separate hotword-enabled modified-beam smoke test completed at approximately 253 ms. Optional Whisper turbo completed the same English fixture at approximately 1.90 seconds warm. Local diarization produced a valid speaker segment on the fixture.

These measurements exclude microphone capture, endpoint silence, UI scheduling, OpenAI network time, and insertion. A **500 ms end-to-end guarantee has not been established**. Actual dictation records include `first_preview_ms` and `stop_to_insert_ms` to measure those interactions after permissions are granted.

Reproduce:

```sh
./target/release/micdrop \
  --model-dir ./models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8 \
  benchmark ./models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/test_wavs/en.wav \
  --iterations 10
```

## Remaining device validation

- The user confirmed that the timer starts with Control–Option–Space. The initial Command–Shift–Space shortcut conflicted with Siri; this was changed, then the shortcut was changed from toggle to hold-to-talk in response to testing. Key-release stop and final insertion still need user verification.
- ScreenCaptureKit plus microphone meeting capture is compiled and its queue/timeline behavior is tested, but real meeting audio, Bluetooth-device latency and long-session drift are not yet validated.
- Speaker diarization was smoke-tested on a short single-speaker fixture; multi-speaker accuracy and overlapped speech are not benchmarked.
- Local Ollama summaries/action items require a separate installed model; no local summary model was available for an end-to-end quality test.
- App is ad-hoc signed for local development, not notarized or tested on Intel Macs/macOS 13.3.

## ChatGPT desktop insertion

### Blank drafts and delayed editor changes in 0.1.21

When the editor reports an empty draft but omits the initial selection,
the only possible insertion point is zero. An unknown draft or an invalid
selection cannot establish that starting point. If a single selection
range disappears, MicDrop also checks the alternate Accessibility attribute.
Malformed and multiple ranges do not qualify.

After a paste, MicDrop checks the full draft and cursor twice in succession.
The second check costs another polling interval (25 ms for a fast response).
Both checks must match in the same field while MicDrop owns the clipboard.
If the editor reverts the text or the user changes focus, MicDrop stops
short of confirming delivery and never posts another paste.

MicDrop uses one targeted Command-V on release for ChatGPT, Codex,
Chrome, Slack, Microsoft Outlook and Grok Bot. This temporarily writes plain text to the general
pasteboard. The prior items are restored unless clipboard ownership changes.
History marks unconfirmed paste attempts as unverified and blocks replay.
Chrome uses this route across tabs. Other browsers keep their existing insertion behavior.

Run `scripts/tests/composer.sh` in a macOS desktop session. Injected
Accessibility readings cover initially empty editors without a readable
value, changes from plain to attributed text, inconsistent character
counts and invalid selections. A private pasteboard test covers multiple
clipboard representations and concurrent copies.

Run `scripts/tests/composer-transaction.sh` for the shared paste logic.
It builds a Command–V key pair without posting it and substitutes a local
NSTextView paste for event delivery. A simulated delay of at least 650 ms
checks the longer verification window. The fixture checks one paste,
focus changes, refused insertion, clipboard ownership and unverified
outcomes. The polling budget is one second. A slow Accessibility call can
still take longer to return.

Run `scripts/tests/native-self-insertion.sh` to test the delivery logic
with an in-process NSTextView. The fixture replaces selected text with
“café 🌱”, verifies the caret and undoes the edit. A simulated focus change
after the write must stop verification before MicDrop reads the field.
The test uses AppKit's insertText and a private undo manager.

Run `sh scripts/tests/composer-cross-process.sh` between dictations. It
requires a logged-in macOS desktop and Accessibility access for the runner.
It opens a temporary AppKit editor in front, snapshots the focused field
with Accessibility and sends a real Command-V key pair to the child process.
The editor's Paste action reads a named private pasteboard. This exercises
the targeted event path without staging data on the system clipboard.
The test selects the composer path explicitly for its own editor. The
separate routing tests cover the production bundle IDs.

Run `sh scripts/tests/web-composer.sh` for an inline WebKit contenteditable
fixture. It runs the same transaction in empty and populated editors with
a private pasteboard and WebKit’s insertText command. It checks Unicode,
line breaks, selected text, caret placement, Undo and accidental submission.
These checks leave the system clipboard alone. They do not establish that
the ChatGPT desktop app accepts a live Command–V.

## Notch recovery messages

The ChatGPT and Codex desktop paste checks require consecutive matches of
the entire expected text and cursor position in the original field.
A matching draft with a missing or
moved cursor gets separate guidance. An unchanged draft, an unexpected edit,
an unreadable field and a focus change each have their own recovery guidance.
These unverified outcomes offer Copy and History without automatic retry.
The previews use synthetic states and the classifier tests supply synthetic
readings. Neither establishes live compatibility with a particular app version.

The error preview uses the same unconfirmed paste notice as live dictation.
Run `scripts/cargo.sh run --offline -- preview --state error --display notch`
to inspect it without recording. For native snapshots, set MICDROP_SNAPSHOT_DIR
to an existing directory when running scripts/tests/notch-preview.sh.

The 0.1.3 checks cover a repeated refresh, a narrow panel, long instructions,
permissions, the return to normal controls, clipboard feedback and dismissal.
The Rust workspace passed 100 tests. The macOS preview uses synthetic delivery
states and does not reproduce a live ChatGPT paste.

### Candidate routing and live verification in 0.1.27

The additional bundle IDs are `com.google.Chrome`, `com.tinyspeck.slackmacgap`,
`com.microsoft.Outlook` and `com.anysphere.sand`. Only the test fixture uses a
private pasteboard. The cross-process AppKit fixture checks
selected and blank drafts, stale selection and field changes, pasteboard
restoration, undo and no submission. This does not confirm live behavior in
those apps. Run `sh scripts/tests/insertion-context.sh` to check spacing
in context, especially where the insertion point touches punctuation, emoji or
existing text.

For a live check, use an unsent disposable draft. Insert a short phrase, check
that it appears once and remains after a second, then use Undo once. In a
separate draft, select “Monday” in “Meet 🍎 on Monday at 3 PM.”, dictate “Friday”, and
confirm the result is “Meet 🍎 on Friday at 3 PM.” with no submission. Switch fields
before release in another attempt and confirm neither field changed. Find
Local Cleanup · Medium in the menu bar before testing cleanup behavior.
