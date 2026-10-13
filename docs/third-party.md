# Third-party components

MicDrop application source is MIT licensed. Downloaded weights and linked dependencies keep their own licenses; shipping this application does not relicense them.

- NVIDIA [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3): CC BY 4.0. MicDrop downloads an INT8 ONNX conversion distributed by the sherpa-onnx project. Attribution: NVIDIA, Parakeet TDT 0.6B v3; conversion/quantization by sherpa-onnx contributors. The model is modified by export and quantization.
- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx): Apache 2.0. Native inference binaries include ONNX Runtime and supporting libraries; review upstream distribution notices before redistributing binaries.
- [Whisper](https://github.com/openai/whisper): MIT. Optional turbo ONNX export from sherpa-onnx.
- [pyannote segmentation 3.0](https://huggingface.co/pyannote/segmentation-3.0): MIT model, with source/use information upstream; ONNX export from sherpa-onnx.
- [3D-Speaker](https://github.com/modelscope/3D-Speaker): Apache 2.0 speaker embeddings, distributed via sherpa-onnx releases.
- [OpenAI text API](https://developers.openai.com/api/docs/guides/text): optional remote service for dictated-text cleanup. Not an audio/STT dependency.
- [Ollama generate API](https://docs.ollama.com/api/generate): optional local meeting summaries. User-selected LLM weights have separate terms.

Model download scripts pin SHA-256 checksums. Models, local recordings, native build artifacts, and credentials are excluded from Git. Example audio in the downloaded model archives belongs to those upstream distributions; it is not committed here.
