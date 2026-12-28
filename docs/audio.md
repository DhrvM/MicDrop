# Local audio pipeline

`micdrop-audio` uses CPAL/CoreAudio capture and a resident transcribe.cpp or sherpa-onnx recognizer. Capture callbacks downmix channels, resample to 16 kHz using a bandlimited sinc converter, optionally apply bounded gain, and use a bounded nonblocking channel. Overflow is reported; capture never waits for STT. Stopping the microphone closes callbacks before draining queued frames, preserving the last captured words.

The energy VAD operates in 20 ms frames with hysteresis, 160 ms pre-roll, 80 ms minimum speech, a 360 ms silence endpoint, and 12-second maximum segments. It records short internal pauses. It is an energy detector, not a trained neural VAD, and may treat sustained background sounds as speech. Parakeet supplies punctuation; local punctuation only fills missing marks outside code/terminal contexts.

On Metal, the first preview is eligible after 700 ms. The controller then sends new frames every 250 ms and can trigger an earlier update at a pause. CPU previews retain the 700 ms interval. Only one preview can be outstanding for an utterance. Unchanged drafts skip duplicate editor writes.

MicDrop streams audio incrementally to the worker. Parakeet v3 uses overlapping offline decodes. After four seconds the worker tries to join the latest four seconds to the draft at a unique three-word overlap. If the overlap is ambiguous, it decodes the entire utterance. At pauses the worker prepares a complete transcript including the 80 ms audio tail. Only an exact sample match with that full decode can skip final inference. Any new speech or stitched draft requires full recognition. Final cleanup, spoken edit checks and delivery verification still run.

See the [preview replay](benchmarks/live-preview.md) for timing and limits.

## Models

On Apple silicon, install CMake and Xcode Command Line Tools before building. New source setups and Apple silicon releases use Parakeet TDT v3 Q4_K_M. Existing profiles keep their model and thread settings. To try Metal without changing a saved profile, run the following commands from the repository root.

```sh
model=$(./scripts/download-metal.sh)
./scripts/cargo.sh build --release --locked
./target/release/micdrop --model-dir "$model" benchmark sample.wav --iterations 5
```

Use a 16 kHz mono WAV. Check the JSON device field for `MTL0`. To switch permanently, set `model_dir` in config.toml to the absolute path printed by the download script, set `backend = "parakeet"`, and restart. Use `threads = 8` for the settings tested on M5 Pro. To return to ONNX, point the same setting at the original model directory.

- Parakeet GGUF uses the automatic device selector on Apple silicon. The native library can fall back to CPU. Each worker memory-maps one model, reuses its session, and updates vocabulary between calls. The optional `./scripts/download-metal.sh english` installs English-only Unified Q8_0 in a separate folder. See the [paired measurements](benchmarks/metal.md).
- Parakeet v3 INT8 ONNX: four CPU threads by default, greedy decoding without custom hotwords. NVIDIA's model detects 25 supported languages automatically.
- With custom vocabulary: ONNX Parakeet uses modified beam search with BPE contextual bias, four active paths and score 2.5. Canonical dictionary values are fed to the decoder; unsupported punctuation/overlong entries still work as text replacements. Model reload happens when hotwords change, not on every utterance.
- Whisper turbo ONNX: explicit optional backend, automatic or configured language. This wrapper does not claim reliable token-level language IDs and does not feed Parakeet hotwords to Whisper.
- Meeting diarization: local pyannote segmentation and 3D-Speaker embeddings, clustering into anonymous labels. Both models must be downloaded before use.

All model archives have pinned SHA-256 checksums in the download scripts. The Parakeet BPE vocabulary is reconstructed from the pinned model's token/rank ordering. Existing model directories are reused; delete an incomplete model directory and rerun the script to repair a failed manual modification.

## Measurement

The `benchmark` command separates model load, cold inference and warm median/p95; it reports a real-time factor and explicitly excludes VAD, API time and insertion. Per-dictation recovery records also contain `first_preview_ms` and `stop_to_insert_ms`. See [validation](validation.md) for actual measured values and remaining device tests.

System-audio capture is in the platform crate. Its buffer timestamps and the microphone timestamps are mapped to a common monotonic clock. The meeting mixer holds a 250 ms playout buffer and bounds each source to two seconds; excessive lateness/drift fails visibly while preserving the WAV. It inserts silence for missing intervals instead of concatenating delayed speech. There is no adaptive clock resampling or echo cancellation.

Sources: [NVIDIA Parakeet model card](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), [sherpa-onnx Rust API](https://docs.rs/sherpa-onnx/1.13.8/sherpa_onnx/), [model releases](https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models).
