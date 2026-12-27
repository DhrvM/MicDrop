# English command reliability

The first priority is preventing unwanted edits. A recognizer can drop quotation marks from “The error says ‘scratch that’ when the token expires.” Deleting the preceding words is a separate error introduced by the editor, even if the transcript was already imperfect.

## What changed

1. The local parser keeps reported speech, negations, quoted targets, comments and common literal uses such as “scratch that itch” intact. Protected replacement targets do not supply vocabulary corrections. These are English heuristics. An unmarked phrase can still be ambiguous.
2. Live insertion waits for more context on provisional scratch and replace commands. A trailing scratch waits until another segment arrives or recording stops. Retained scratch and replacement phrases bypass remote rewriting.
3. The original command set stays fixed. A separate 28-case safety set runs under Cargo and appears in the evaluation report. Replay isolates parser changes. Seeded colored noise tests sensitivity to a lower signal-to-noise ratio.

## Measured results

Clean runs reused the [original baseline](baseline.json) hypotheses. The noisy runs decoded the same 30 human reader clips and 22 synthetic command clips after mixing noise at 15 dB SNR. Each backend received the same WAVs.

| Backend and condition | Exact command outputs | Same words | Reader word error rate | Terms found | Reader transcripts changed by editor |
| --- | ---: | ---: | ---: | ---: | ---: |
| Parakeet original | 6/22 | 11/22 | 2.30% | 71/73 | 0/30 |
| Parakeet clean replay | 9/22 | 12/22 | 2.30% | 71/73 | 0/30 |
| Parakeet noisy | 8/22 | 10/22 | 3.52% | 70/73 | 0/30 |
| Whisper original | 7/22 | 13/22 | 2.79% | 71/73 | 0/30 |
| Whisper clean replay | 12/22 | 14/22 | 2.79% | 71/73 | 0/30 |
| Whisper noisy | 8/22 | 9/22 | 5.58% | 68/73 | 0/30 |

The local engine passed 26/26 original text cases and 28/28 additional safety cases. Both clean transcripts of the reported phrase survived unchanged. Both still lost the quotation marks during recognition, so exact output correctly fails. With noise, both recognizers misheard the phrase itself. Strict end-to-end mode still fails.

## Next validation round

1. Keep all deterministic cases passing and investigate every change to an ordinary transcript. Review newly failing cases individually before accepting any higher aggregate score.
2. Collect [consented recordings](recording-guide.md) from speakers with varied English accents. Start with a complete set of 22 prompts per speaker. Include paired intentional and literal commands with pauses before and after the trigger in a separate challenge set. Keep spontaneous restarts and annotate what was actually said and what should remain.
3. Run each speaker separately on both models. Track unwanted deletions, missed commands and formatting errors separately. For each unintended deletion, add a text regression and retain the audio only with permission. Treat any observed unintended deletion as a release blocker for the command change.
4. Exercise live insertion in macOS TextEdit with an existing draft. Pause after “scratch that”, then continue with “itch”. Verify the draft stays intact. Repeat with a true trailing scratch and stop recording. Check the final text, undo and cancellation. File replay does not exercise Accessibility, live microphone timing or remote editing.
