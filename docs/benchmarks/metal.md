# MicDrop Metal vs. Handy

On an M5 Pro MacBook Pro with 48 GB RAM and macOS 27.2.1, MicDrop used less process memory in both matched comparisons. Warm transcription speeds were close. These tests measure file transcription, excluding the microphone, live previews, cleanup and insertion.

## Same MicDrop build, different engines

One 3.845-second English WAV, 21 warm runs after one initial decode. Peak physical footprint comes from macOS `/usr/bin/time -l` for each complete process.

| Engine | Model load | Warm median | Warm p95 | Peak footprint |
| --- | ---: | ---: | ---: | ---: |
| ONNX v3 INT8, CPU | 573 ms | 242 ms | 244 ms | 1,168 MB |
| Metal v3 Q4_K_M | 3,169 ms | 35 ms | 36 ms | 282 MB |
| Metal Unified English Q8_0 | 115 ms | 34 ms | 34 ms | 208 MB |

The initial Metal load is a real startup cost. Relaunching the v3 binary took 71 ms to load. MicDrop keeps the session between utterances. The 6.9× speedup and 76% footprint reduction on this clip include changes to the runtime, weights and thread count.

## Paired file tests

[Raw data](metal.csv) covers two rounds of 30 English clips, 825 reference words per round, with four configurations. All reported MTL0. Figures are medians across 60 observations per configuration. Each first decode starts after model loading. Each warm observation is the median of the next five decodes. Error counts are per round.

| Engine | First decode | Warm | Peak footprint | Peak RSS | Word errors |
| --- | ---: | ---: | ---: | ---: | ---: |
| MicDrop v3 Q4_K_M | 51 ms | 49.5 ms | 268 MB | 278 MB | 6 |
| Handy 0.10.3 v3 Q8_0 | 69 ms | 50.5 ms | 287 MB | 361 MB | 7 |
| MicDrop Unified English Q8_0 | 50.5 ms | 47 ms | 209 MB | 209 MB | 7 |
| Handy 0.10.3 Unified English Q8_0 | 63 ms | 48 ms | 228 MB | 292 MB | 7 |

The v3 models differ in quantization. English uses the same weights. In round one, v3 warm medians were 48.5 vs. 50 ms and English medians were 45.5 vs. 46.5 ms. In round two, v3 was 51 vs. 50.5 ms and English tied at 49 ms. Treat warm speed as effectively tied. The multilingual default uses more memory than Handy's English-only configuration.

The harness samples each CLI process and its descendants every 10 ms. It sums simultaneous physical footprints and resident sizes separately, then takes each peak. Handy runs inference in a child process. The earlier launcher-only measurements missed that allocation. RSS may count shared pages twice. Footprint excludes some file-backed pages and may omit GPU allocations. Neither measures total unified memory, GUI overhead or sustained idle usage. MB is decimal.

## Iterations and reproduction

The initial four-thread screening across these same 30 clips yielded 6, 8, 7 and 7 word errors for Q4_K_M, Q5_K_M, Q6_K and Q8_0 respectively. Q4_K_M was the smallest at 485 MB. Eight CPU workers improved latency on the longer clips, with little gain beyond eight. The initial exploratory run overlapped other builds and is excluded from the two dedicated rounds. Model selection used this corpus, so the small error difference does not establish better accuracy on new speakers.

Install both Handy models through Handy. Run on Apple silicon with Rust, CMake and Xcode Command Line Tools. The [harness](../../evals/english/compare_handy.py) rotates execution order, converts each source once to 16 kHz mono PCM and scores the returned transcript using the repository's normalization and edit distance.

```sh
./scripts/download-metal.sh
./scripts/download-metal.sh english
./scripts/cargo.sh build --release --locked
for n in 1 2; do
  python3 -B evals/english/compare_handy.py --round "$n" \
    --english models/parakeet-metal-english --output "target/round$n.csv"
done
```

The short clip is the Parakeet ONNX archive's test_wavs/en.wav converted with the same afconvert settings. Run the release binary with a fresh MICDROP_DATA_DIR for each model, using `--model-dir DIR benchmark en.wav --iterations 21`. The ONNX default is four threads and GGUF defaults to eight for fresh profiles.
