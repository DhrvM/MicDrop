# Local audio pipeline

`micdrop-audio` uses CPAL/CoreAudio capture and a resident sherpa-onnx recognizer. Capture callbacks downmix channels, resample to 16 kHz using a bandlimited sinc converter, optionally apply bounded gain, and use a bounded nonblocking channel. Overflow is reported; capture never waits for STT. Stopping the microphone closes callbacks before draining queued frames, preserving the last captured words.

The energy VAD operates in 20 ms frames with hysteresis, 160 ms pre-roll, 80 ms minimum speech, a 360 ms silence endpoint, and 12-second maximum segments. It records short internal pauses. It is an energy detector, not a trained neural VAD, and may treat sustained background sounds as speech. Parakeet supplies punctuation; local punctuation only fills missing marks outside code/terminal contexts.

While speech continues, the controller can snapshot the current VAD buffer every 700 ms. These hypotheses only update the preview; final text always comes from final utterance decoding. At most one partial is in flight. Final inference and cleanup happen off the UI thread. This is overlapping/chunked use of an offline recognizer, not a stateful streaming acoustic model.

## Models

- Parakeet v3 INT8: four CPU threads by default, greedy decoding without custom hotwords. NVIDIA's model detects 25 supported languages automatically.
- With custom vocabulary: Parakeet uses modified beam search with BPE contextual bias, four active paths and score 2.5. Canonical dictionary values are fed to the decoder; unsupported punctuation/overlong entries still work as text replacements. Model reload happens when hotwords change, not on every utterance.
- Whisper turbo ONNX: explicit optional backend, automatic or configured language. This wrapper does not claim reliable token-level language IDs and does not feed Parakeet hotwords to Whisper.
- Meeting diarization: local pyannote segmentation and 3D-Speaker embeddings, clustering into anonymous labels. Both models must be downloaded before use.

All model archives have pinned SHA-256 checksums in the download scripts. The Parakeet BPE vocabulary is reconstructed from the pinned model's token/rank ordering. Existing model directories are reused; delete an incomplete model directory and rerun the script to repair a failed manual modification.

## Measurement

The `benchmark` command separates model load, cold inference and warm median/p95; it reports a real-time factor and explicitly excludes VAD, API time and insertion. Per-dictation recovery records also contain `first_preview_ms` and `stop_to_insert_ms`. See [validation](validation.md) for actual measured values and remaining device tests.

System-audio capture is in the platform crate. Its buffer timestamps and the microphone timestamps are mapped to a common monotonic clock. The meeting mixer holds a 250 ms playout buffer and bounds each source to two seconds; excessive lateness/drift fails visibly while preserving the WAV. It inserts silence for missing intervals instead of concatenating delayed speech. There is no adaptive clock resampling or echo cancellation.

Sources: [NVIDIA Parakeet model card](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), [sherpa-onnx Rust API](https://docs.rs/sherpa-onnx/1.13.8/sherpa_onnx/), [model releases](https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models).
