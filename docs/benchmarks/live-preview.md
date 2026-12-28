# Live preview replay

MicDrop Stress 0.1.33 on an M5 Pro, using the same Metal Parakeet v3 Q4_K_M model and eight CPU workers for both modes. The replay feeds 30 English recordings to the speech detector in 20 ms frames. It adds measured recognition time to simulated audio arrival times. It excludes microphone startup, editor writes, command filtering, UI scheduling, cleanup and delivery checks.

| Metric | Previous 700 ms cadence | 250 ms follow-ups | Adaptive 200/320 ms trial |
| --- | ---: | ---: | ---: |
| First two reference words correct by 1.3 s | 5/30 | 23/30 | 21/30 |
| First three reference words correct by 1.3 s | 1/30 | 19/30 | 14/30 |
| Median first matching pair | 1,416 ms | 1,012 ms | 1,115 ms |
| Median recognition work left at clip end | 32.5 ms | 15 ms | 15 ms |
| Preview decodes | 410 | 1,173 | 1,268 |
| Exact full transcripts reused | 0/69 | 52/69 | 52/69 |

Both trials preserved all 30 baseline final transcripts, including the same 25 word errors across 825 words. The first-pair median includes the 29 clips with a match. A match means the first time those words appeared, even if a later draft changed them. The adaptive trial used 200 ms for the first three seconds of each utterance and 320 ms thereafter. The selected 250 ms cadence had earlier matching words with fewer preview decodes than that trial. More frequent updates increase compute during speech.

## Reproduce the baseline and selected cadence

Run from the repository root on Apple silicon.

```sh
./scripts/download-metal.sh
mkdir -p target/live-audio
for clip in evals/english/audio/en??.flac; do
  name=$(basename "$clip" .flac)
  afconvert -f WAVE -d LEI16@16000 "$clip" "target/live-audio/$name.wav"
done
./scripts/cargo.sh run --release -p micdrop-audio --example live_replay -- \
  models/parakeet-metal target/live-audio/en??.wav > target/live.jsonl
python3 -B evals/english/score_live.py target/live.jsonl
```
