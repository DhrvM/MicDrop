use super::{RecognizerOptions, Transcript};
use anyhow::{Context, Result};
use std::{
    sync::{Mutex, Once},
    time::Instant,
};
use transcribe_cpp::{Model, RunOptions, Session, SessionOptions};

pub(super) struct Engine {
    pub device: String,
    session: Mutex<Session>,
    pub(super) run: RunOptions,
}

impl Engine {
    pub fn load(options: &RecognizerOptions, words: &[&str]) -> Result<Self> {
        static LOGGING: Once = Once::new();
        LOGGING.call_once(transcribe_cpp::disable_logging);
        // Auto selects Metal on Apple silicon, with a CPU fallback. Keep the
        // weights file-backed and reuse the same session across utterances.
        objc2::rc::autoreleasepool(|_| {
            let model = Model::load(options.model_dir.join("parakeet.gguf"))
                .context("Could not open Parakeet GGUF")?;
            let device = model.backend();
            let session = model.session_with(&SessionOptions {
                n_threads: options.threads.clamp(1, 32) as i32,
                ..Default::default()
            })?;
            Ok(Self {
                device,
                session: Mutex::new(session),
                run: RunOptions {
                    vocabulary: words.iter().map(|s| s.to_string()).collect(),
                    ..Default::default()
                },
            })
        })
    }

    pub fn transcribe(
        &self,
        samples: &[f32],
        start: Instant,
        audio_seconds: f32,
    ) -> Result<Transcript> {
        let mut session = self
            .session
            .lock()
            .map_err(|_| anyhow::anyhow!("Speech session poisoned"))?;
        let result = objc2::rc::autoreleasepool(|_| session.run(samples, &self.run))?;
        anyhow::ensure!(
            !session.was_truncated(),
            "Parakeet truncated the audio. Use shorter segments."
        );
        let (tokens, timestamps) = result
            .tokens
            .into_iter()
            .map(|t| (t.text, t.t0_ms as f32 / 1000.0))
            .unzip();
        Ok(Transcript {
            text: result.text,
            tokens,
            timestamps,
            inference_ms: start.elapsed().as_millis() as u64,
            audio_seconds,
            language: result.language,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_wav, Recognizer};
    use std::path::Path;

    #[test]
    #[ignore = "requires the downloaded GGUF, Parakeet test WAV and a Metal device"]
    fn metal_session_reuses_weights_and_preserves_token_times() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models");
        let audio =
            read_wav(root.join("sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/test_wavs/en.wav"))?;
        let options = RecognizerOptions {
            model_dir: root.join("parakeet-metal"),
            threads: 8,
            ..Default::default()
        };
        let mut recognizer = Recognizer::load(options.clone())?;
        assert!(recognizer.device().starts_with("MTL"));
        assert!(recognizer.transcribe(&[])?.text.is_empty());
        assert!(recognizer.transcribe(&[f32::NAN]).is_err());
        for hints in [vec!["country".into()], vec![]] {
            recognizer.update_hotwords(&options, &hints)?;
            let output = recognizer.transcribe(&audio)?;
            assert!(output
                .text
                .to_lowercase()
                .contains("ask not what your country"));
            assert!(!output.tokens.is_empty());
            assert_eq!(output.tokens.len(), output.timestamps.len());
            assert!(output.timestamps.windows(2).all(|t| t[0] <= t[1]));
            assert!(output
                .timestamps
                .iter()
                .all(|&t| (0.0..=output.audio_seconds).contains(&t)));
        }
        Ok(())
    }
}
