use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sherpa_onnx::{
    OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig,
    OfflineWhisperModelConfig,
};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    #[default]
    Parakeet,
    Whisper,
}

#[derive(Clone, Debug)]
pub struct RecognizerOptions {
    pub model_dir: PathBuf,
    pub backend: Backend,
    pub threads: usize,
    /// Whisper language code; None auto-detects. Parakeet v3 always detects language.
    pub language: Option<String>,
}

impl Default for RecognizerOptions {
    fn default() -> Self {
        Self {
            model_dir: "models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8".into(),
            backend: Backend::Parakeet,
            threads: 4,
            language: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transcript {
    pub text: String,
    pub tokens: Vec<String>,
    pub timestamps: Vec<f32>,
    pub inference_ms: u64,
    pub audio_seconds: f32,
    /// This wrapper does not expose reliable token-level language identification.
    /// Explicit Whisper language settings are returned here; auto-detection is None.
    pub language: Option<String>,
}

/// Resident native model. Keep it alive between dictations to avoid model reloads.
pub struct Recognizer {
    inner: OfflineRecognizer,
    language: Option<String>,
    hotwords: Option<String>,
}

impl Recognizer {
    pub fn load(options: RecognizerOptions) -> Result<Self> {
        Self::load_with_hotwords(options, &[])
    }

    /// Use Parakeet's modified beam decoder with contextual token boosts.
    /// Empty dictionaries retain the fastest greedy decoder. Whisper currently
    /// rejects decoder hotwords; callers can still apply text-level corrections.
    pub fn load_with_hotwords(options: RecognizerOptions, hotwords: &[String]) -> Result<Self> {
        let hotwords: Vec<_> = hotwords
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if hotwords.len() > 512 {
            bail!("Decoder vocabulary is limited to 512 phrases");
        }
        if hotwords
            .iter()
            .any(|s| s.len() > 256 || s.contains(['\0', '\n', '\r', '/', ':']))
        {
            bail!("Decoder hotwords must be under 256 bytes and cannot contain NUL, newline, slash, or colon");
        }
        if options.backend == Backend::Whisper && !hotwords.is_empty() {
            bail!("Whisper does not support this decoder hotword interface; use text dictionary replacements");
        }
        if !options.model_dir.is_dir() {
            bail!(
                "Model directory {} does not exist. Run scripts/download-models.sh",
                options.model_dir.display()
            );
        }
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.num_threads = options.threads.clamp(1, 32) as i32;
        config.model_config.provider = Some("cpu".into());
        config.decoding_method = Some("greedy_search".into());
        if !hotwords.is_empty() {
            config.decoding_method = Some("modified_beam_search".into());
            config.model_config.modeling_unit = Some("bpe".into());
            config.model_config.bpe_vocab = Some(model_file(&options.model_dir, &["bpe.vocab"])?);
            config.hotwords_score = 2.5;
            config.max_active_paths = 4;
        }
        match options.backend {
            Backend::Parakeet => {
                config.model_config.transducer = OfflineTransducerModelConfig {
                    encoder: Some(model_file(
                        &options.model_dir,
                        &["encoder.int8.onnx", "encoder.onnx"],
                    )?),
                    decoder: Some(model_file(
                        &options.model_dir,
                        &["decoder.int8.onnx", "decoder.onnx"],
                    )?),
                    joiner: Some(model_file(
                        &options.model_dir,
                        &["joiner.int8.onnx", "joiner.onnx"],
                    )?),
                };
                config.model_config.tokens = Some(model_file(&options.model_dir, &["tokens.txt"])?);
                config.model_config.model_type = Some("nemo_transducer".into());
            }
            Backend::Whisper => {
                config.model_config.whisper = OfflineWhisperModelConfig {
                    encoder: Some(find_whisper_file(&options.model_dir, "encoder")?),
                    decoder: Some(find_whisper_file(&options.model_dir, "decoder")?),
                    language: options.language.clone().filter(|s| s != "auto"),
                    task: Some("transcribe".into()),
                    tail_paddings: -1,
                    enable_token_timestamps: true,
                    enable_segment_timestamps: true,
                };
                config.model_config.tokens = Some(find_whisper_file(&options.model_dir, "tokens")?);
                config.model_config.model_type = Some("whisper".into());
            }
        }
        let inner = OfflineRecognizer::create(&config).context(
            "Unable to load local ONNX recognizer; check model files and available memory",
        )?;
        let language = if options.backend == Backend::Whisper {
            options.language.filter(|s| s != "auto")
        } else {
            None
        };
        Ok(Self {
            inner,
            language,
            hotwords: (!hotwords.is_empty()).then(|| hotwords.join("/")),
        })
    }

    pub fn transcribe(&self, samples: &[f32]) -> Result<Transcript> {
        if samples.iter().any(|x| !x.is_finite()) {
            bail!("Audio contains non-finite samples");
        }
        let audio_seconds = samples.len() as f32 / crate::SAMPLE_RATE as f32;
        if samples.is_empty() {
            return Ok(Transcript {
                text: String::new(),
                tokens: Vec::new(),
                timestamps: Vec::new(),
                inference_ms: 0,
                audio_seconds,
                language: self.language.clone(),
            });
        }
        if samples.len() > crate::SAMPLE_RATE as usize * 60 * 10 {
            bail!("Transcribe audio in segments shorter than 10 minutes");
        }
        let start = Instant::now();
        let stream = if let Some(hotwords) = &self.hotwords {
            self.inner.create_stream_with_hotwords(hotwords)
        } else {
            self.inner.create_stream()
        };
        stream.accept_waveform(crate::SAMPLE_RATE as i32, samples);
        self.inner.decode(&stream);
        let result = stream
            .get_result()
            .context("The local recognizer did not return a transcript")?;
        Ok(Transcript {
            text: result.text.trim().to_owned(),
            tokens: result.tokens,
            timestamps: result.timestamps.unwrap_or_default(),
            inference_ms: start.elapsed().as_millis() as u64,
            audio_seconds,
            language: self.language.clone(),
        })
    }
}

fn model_file(directory: &Path, names: &[&str]) -> Result<String> {
    for name in names {
        let path = directory.join(name);
        if path.is_file() {
            return checked_path(&path);
        }
    }
    bail!(
        "Missing model file in {}: expected {}",
        directory.display(),
        names.join(" or ")
    )
}

fn checked_path(path: &Path) -> Result<String> {
    let path = path.to_str().context("Model paths must be valid UTF-8")?;
    if path.contains('\0') {
        bail!("Model path contains a NUL byte");
    }
    Ok(path.into())
}

fn find_whisper_file(directory: &Path, component: &str) -> Result<String> {
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(directory)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if component == "tokens" {
                name.ends_with("tokens.txt")
            } else {
                name.ends_with(&format!("{component}.int8.onnx"))
                    || name.ends_with(&format!("{component}.onnx"))
            }
        })
        .collect();
    candidates.sort_by_key(|path| (!path.to_string_lossy().contains("int8"), path.clone()));
    let path = candidates.first().with_context(|| {
        format!(
            "Missing Whisper {component} file in {}",
            directory.display()
        )
    })?;
    checked_path(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_models_fail_before_native_initialization() {
        assert!(Recognizer::load(RecognizerOptions {
            model_dir: "/definitely-missing-model".into(),
            ..Default::default()
        })
        .is_err());
    }
}
