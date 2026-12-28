# Mac dictation benchmark

> Historical CPU baseline. The [Metal follow-up](metal.md) includes Handy’s inference worker. The original launcher-only memory figures below undercounted Handy’s process tree.

On this M5 Pro MacBook Pro (48 GB, macOS 27.2.1), Handy finished every one of the 30 English clips faster than MicDrop. These are **file transcription** tests. They exclude microphone capture, live previews, cleanup, network latency and insertion.

| Local engine | Median first decode | Median warm decode | Total warm time | Word errors |
| --- | ---: | ---: | ---: | ---: |
| MicDrop Stress 0.1.31 · Parakeet TDT v3 int8 · CPU | 518 ms | 518 ms | 18.398 s | 13/825 (1.58%) |
| Handy 0.10.3 · Parakeet TDT v3 Q8_0 · Metal | 82.5 ms | 50 ms | 1.729 s | 7/825 (0.85%) |
| Handy 0.10.3 · Parakeet Unified English Q8_0 · Metal | 79 ms | 48 ms | 1.636 s | 7/825 (0.85%) |

[Per-clip measurements](mac-dictation.csv) cover the [repository’s 30 English readings](../../evals/english/cases.json). For each clip, convert to 16 kHz mono WAV with afconvert. Rotate engine order across clips. Start a fresh process per engine per clip. Compare MicDrop’s `benchmark FILE --iterations 1` against Handy’s `--transcribe-file FILE --repeat 2 --model ID --json`. Both run twice. Use the first and second decode durations separately, excluding model load. Score the returned transcript with [the repository's normalization and word edit counts](../../evals/english/score.py). These full-file results differ from the segmented evaluation. Six errors separate the engines on a small read-speech sample.

Handy reported MTL0. MicDrop’s [recognizer](../../crates/audio/src/recognizer.rs) selects CPU. The two TDT v3 builds use different runtimes and weight formats. This compares shipping configurations and cannot isolate the effect of Rust, hardware acceleration or quantization.

## Memory

Ten one-second samples after file jobs exited. Median of summed macOS physical footprints from proc_pid_rusage across processes with executable paths inside each bundle, in decimal MB.

| Desktop app | Observed footprint | State |
| --- | ---: | --- |
| MicDrop Stress 0.1.31 | 779 MB | Menu bar process |
| Handy 0.10.3 | 36 MB | Main process, model residency unverified |
| Wispr Flow 1.6.1959 | 1,004 MB | Signed out at onboarding, nine processes |

These states differ. Bundle paths can miss shared system services such as WebKit. Flow needs sign-in to test dictation. No audio was submitted to Flow.

In a separate 3.845-second sample test with the previous MicDrop Stress 0.1.30 build, median maximum resident set size across three fresh processes was 1,186 MB for MicDrop, 280 MB for Handy TDT v3 and 211 MB for Handy Unified. Each process decoded the sample once and repeated it 21 times. Warm medians across those runs were 244, 38 and 35 ms respectively. RSS comes from macOS /usr/bin/time -l. It can miss Metal allocations and mapped weights. Do not interpret these numbers as total unified memory or compare them directly with desktop footprints.

## Next experiment

Run MicDrop with a Metal-capable Parakeet backend on these same files, then measure release-to-insertion delay in the same editor. Use an authenticated Flow session and the same prerecorded input for the live comparison. Record peak GPU allocations separately.
