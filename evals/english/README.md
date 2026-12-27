# MicDrop English evaluation

Use this small regression suite to answer three separate questions.

1. Can the recognizer transcribe a real reader, including specialist vocabulary?
2. Given an accurate transcript, does MicDrop perform the intended edit?
3. When a spoken command passes through both stages, what text would the local engine produce?

## Run from the repository root

Use macOS, Xcode Command Line Tools, the project's Rust toolchain and Python 3.10 or newer. Python uses only the standard library. No microphone, Accessibility permission, dictionary database, Keychain, cloud cleanup or app launch is involved. Cargo may fetch dependencies on the first build.

```sh
# Install just the backend you need if it isn't present.
./scripts/download-models.sh parakeet
python3 -B evals/english/run.py

# Compare both models on the same human and command audio.
./scripts/download-models.sh whisper
python3 -B evals/english/run.py --backend both
```

Open the HTML file in the printed directory under `target/english-eval/run-*`. Keep its adjacent audio and commands folders for playback. Each backend also writes a JSON report with per-case outputs, edit counts, domain and length breakdowns, missed phrases, segment counts, timing, and audio identifiers. These local outputs are ignored by Git. Each run has a new directory. Use `--models` to point to another directory containing the expected model folders. Add `--strict` to fail after report generation on any command mismatch.

### Command reliability

See the [plan and measured results](command-reliability.md) and [human recording guide](recording-guide.md). The 28 additional [safety cases](safety.json) test the local parser separately from the original command set. Strict mode also fails on safety mismatches or changes to ordinary reader text.

```sh
# Test the parser against the original recognizer outputs.
python3 -B evals/english/run.py --backend both --replay target/english-eval/run-EXAMPLE

# Run both recognizers on copies mixed with seeded noise.
python3 -B evals/english/run.py --backend both --snr-db 15
```

Replace `run-EXAMPLE` with a saved run containing both JSON reports and their WAV folders. Replay retains original inference timings and checks the corpus, command manifest and available audio hashes. Older reader reports lack WAV hashes. Replay cannot be combined with new recordings or noise.

### Fast checks

```sh
python3 -B -m unittest discover -s evals/english
python3 -B evals/english/fixtures.py
./scripts/cargo.sh test --locked -p micdrop-text --test command_safety
./scripts/cargo.sh run --locked -p micdrop-text --example eval_commands
```

The last command runs only exact text checks and returns a failure status on a mismatch. Pass `-- --report-only` to see all results without gating. Expected output is fixed independently of recognition. Do not update it to accommodate observed errors.

## Human recordings

[The manifest](cases.json) pairs 30 lossless FLAC recordings with the original English transcripts and 30 distinct LibriSpeech reader IDs. Each sample has its book, split, source utterance ID, SHA-256 hash and hand-selected phrases. The six groups each have five samples. Engineering includes electronic equipment, power systems and measurements. Science includes physiology and glaciology. Law includes federal judges, property rights and legal evidence. The remaining groups cover commerce, history and everyday language. The labels describe vocabulary in excerpts from books. These readers are not presented as expert practitioners.

Ten short passages have at most 12 normalized words, ten medium passages have 13–39 and ten long passages have at least 40. The mix tests clean read speech. It does not establish live dictation accuracy, generalization to unseen speakers, microphone robustness, conversational performance or multi-minute reliability. Public benchmark recordings may have appeared in model training.

### Provenance and attribution

The audio files and their reference transcripts are from [LibriSpeech ASR, OpenSLR 12](https://www.openslr.org/12/), by Vassil Panayotov, Guoguo Chen, Daniel Povey and Sanjeev Khudanpur, derived from LibriVox audiobooks. They retain the [Creative Commons Attribution 4.0 International license](https://creativecommons.org/licenses/by/4.0/). The repository's MIT license applies to the evaluation code. Preserve this attribution when redistributing the subset.

The 19 dev-clean and 11 test-clean FLACs are unmodified and renamed by case ID. The reference text omits the leading utterance ID, stored separately. Domain labels, length bins and target terms are MicDrop annotations. Runtime converts audio to 16 kHz mono PCM16 WAV. To trace a clip in the original split archive, split its source ID as reader-chapter-index and look in `LibriSpeech/<split>/<reader>/<chapter>/` for the corresponding FLAC and chapter transcript. Both source archives were checked against [OpenSLR's published checksums](https://www.openslr.org/resources/12/md5sum.txt).

## Command behavior

[The command cases](commands.json) define the intended editor output, app context and whether each case has an audio test. The Rust runner calls the production TextEngine with medium local cleanup, a fixed kubeconfig mapping and one multiline incident snippet. It checks single and repeated scratch commands, last-clause removal, full erasure, last-occurrence replacements, lists, identifiers, file tags, snippets, vocabulary, fillers, and protected literal or comment contexts. The engine is run against both the supplied script and the raw recognizer output. These are local text results before optional network edits or insertion.

The 22 spoken checks use separate macOS synthetic voices by default. They are excluded from the 30-reader score. An audiobook rarely contains a MicDrop command in the right context. Quoted and punctuation-sensitive prompts deliberately test whether the recognizer supplies the boundaries needed by the parser. Synthetic pronunciation can itself cause errors, especially for code and paths. Inspect the audio before assigning blame. Four text-only controls cover written syntax or prose.

To repeat with real command recordings, use consented English WAV files named after every case with `spoken: true`, for example `scratch_single.wav`. Use one complete utterance per file, including the command phrase. Keep them outside Git. The report directory will contain copies of the supplied files.

```sh
python3 -B evals/english/run.py --recordings /path/to/command-wavs --backend both
```

## Reading the scores

- The Rust audio example loads one model with four threads, applies the default MicDrop segmenter to 100 ms chunks, flushes the tail and joins segment transcripts. Whisper is set to English. Parakeet detects language automatically. There are no hints or hotwords. Decode time includes segmentation and inference, excluding model load, file reads, cleanup and insertion.
- Word error rate is total substitutions, deletions and insertions divided by all reference words. Lower is better. Normalization case-folds, keeps internal apostrophes, and treats other punctuation as separators. Numerals and spelling variants remain distinct. Blank recognition counts as deletions.
- Phrase recall checks each of 73 annotated phrases as contiguous whole tokens. Normalized exact match counts clips with no token edits. Neither metric checks capitalization or punctuation.
- Command pass requires byte-for-byte final text, including case, punctuation, spaces and line breaks. A blank recognition cannot pass an erase command. The secondary words-only flag helps diagnose formatting differences. It does not establish valid code or list formatting.

For a change to recognition, compare the same audio hashes before and after and inspect newly missed terms. For a change to command handling, prioritize unintended deletions and commands left in the final text. Review exact and words-only results separately. Keep the baseline small and add a focused regression case for each new failure.

## First baseline

[baseline.json](baseline.json) records the corpus and command hashes, per-clip word error counts, missed terms and failed command IDs. The comparison used the same 303.545 seconds of human speech, 825 reference words and 22 local synthetic command clips for both models. Parakeet repeated the same per-case error counts on a second run.

| Metric | Parakeet v3 | Whisper turbo |
| --- | ---: | ---: |
| Reader word errors | 19/825 (2.30%) | 23/825 (2.79%) |
| Target phrases present | 71/73 | 71/73 |
| Unexpected text changes on ordinary reader transcripts | 0/30 | 0/30 |
| Exact final output from command audio | 6/22 | 7/22 |
| Same normalized words after command handling | 11/22 | 13/22 |
| Same normalized words on seven intended scratch cases | 6/7 | 7/7 |

The ordinary-text check sends each reader hypothesis through the local text engine in a TextEdit context with no personal vocabulary. It flags any change for inspection. This is also part of strict mode. Text alone passed 25 of 26 command checks. The end-of-dictation scratch case left a trailing space. The updated parser passes this check.

The main safety finding is the quoted scratch phrase. Both models omitted quotation marks in the synthetic audio test, and the local parser deleted the preceding words. The text fixture with quotes remained intact. The updated parser preserves this phrase in the clean replay. Real dictation still needs testing. Small spelling differences also matter here. Both models emitted “installments” where the reference uses “instalments”. Whisper emitted “36” for “thirty six”.
