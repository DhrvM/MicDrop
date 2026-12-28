# Third-party components

MicDrop application source is MIT licensed. Downloaded weights and linked dependencies keep their own licenses; shipping this application does not relicense them.

- Apple silicon builds use [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) and ggml. See [native component licenses](metal-licenses.txt).
- The default Metal model uses NVIDIA Parakeet TDT 0.6B v3, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). [handy-computer](https://huggingface.co/handy-computer/parakeet-tdt-0.6b-v3-gguf) converted the NVIDIA weights to GGUF and reduced precision to Q4_K_M. The optional [English Unified Q8_0 conversion](https://huggingface.co/handy-computer/parakeet-unified-en-0.6b-gguf) is licensed by NVIDIA Corporation under the [NVIDIA Open Model License](https://huggingface.co/handy-computer/parakeet-unified-en-0.6b-gguf/blob/main/LICENSE) and is a separate download.
- NVIDIA [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3): CC BY 4.0. MicDrop downloads an INT8 ONNX conversion distributed by the sherpa-onnx project. Attribution: NVIDIA, Parakeet TDT 0.6B v3; conversion/quantization by sherpa-onnx contributors. The model is modified by export and quantization.
- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx): Apache 2.0. Native inference binaries include ONNX Runtime and supporting libraries; review upstream distribution notices before redistributing binaries.
- [Whisper](https://github.com/openai/whisper): MIT. Optional turbo ONNX export from sherpa-onnx.
- [pyannote segmentation 3.0](https://huggingface.co/pyannote/segmentation-3.0): MIT model, with source/use information upstream; ONNX export from sherpa-onnx.
- [3D-Speaker](https://github.com/modelscope/3D-Speaker): Apache 2.0 speaker embeddings, distributed via sherpa-onnx releases.
- [Ollama generate API](https://docs.ollama.com/api/generate): optional local meeting summaries. User-selected LLM weights have separate terms.

Model download scripts pin SHA-256 checksums. Models, local recordings, native build artifacts, and credentials are excluded from Git. Example audio in the downloaded model archives belongs to those upstream distributions; it is not committed here.
