# English command recording protocol

Collect one opt-in WAV per spoken case in `commands.json`. Ask contributors to read each case's `raw` text as a natural dictation, including its correction or command wording. Let them use their ordinary pace and delivery; don't coach a particular accent or pronunciation. Natural pauses, restarts, emphasis, and conversational correction timing are useful. Don't ask contributors to invent extra commands or include personal details.

## Consent and contributor notes

Before recording, explain that the audio will be used to evaluate MicDrop's local English dictation and command handling, who can access it, where it will be stored, and how to request deletion. Get explicit consent before capture. Participation and any optional background description are voluntary; a contributor may skip any prompt or stop at any time. Do not record bystanders. Don't collect names, contact details, or sensitive personal content in the audio. Use a random speaker label in the collection log. If asking about regional or accent diversity, invite voluntary self-description in the contributor's own words; never infer or assign an accent from their voice.

## Recording and files

Use a quiet room, a consistent microphone and distance for each contributor, and a brief level check. Avoid music, competing speech, clipping, strong echo, and handling noise. Keep ordinary speech texture; don't denoise, splice, or otherwise edit the clips. Record one complete utterance per file, with the command phrase included, as a WAV. Name files exactly by case ID, such as `scratch_single.wav`, and place all 22 files in one folder outside Git. Keep the consent record and any optional speaker-label notes separate from the audio and transcripts.

The required spoken case IDs are:

`scratch_single`, `scratch_repeated`, `scratch_partial_backtrack`, `scratch_last_clause`, `replace_last`, `replace_phrase`, `replace_no_match`, `numbered_list`, `camel_case`, `snake_case`, `file_tag`, `snippet_expand`, `dictionary_mapping`, `fillers`, `quoted_scratch_literal`, `ordinary_discourse_like`, `terminal_words`, `filler_removal`, `scratch_end`, `scratch_clear`, `replace_last_occurrence`, and `science_correction`.

Restrict access to the audio to the evaluation team. Store it in an access-controlled location, keep it out of source control and public links, and don't reuse it for another purpose without fresh consent. Delete recordings and linked speaker notes when the agreed retention period ends or when a deletion request is received. The evaluation runner copies supplied files into its report directory, so review and remove those copies under the same access and retention rules.

Run the command checks with the recording folder:

```sh
python3 -B evals/english/run.py --recordings /path/to/command-wavs --backend both
```
