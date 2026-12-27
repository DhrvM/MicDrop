//! Batch English evaluation: cargo run -p micdrop-audio --release --example eval_english -- MODEL_DIR AUDIO_DIR parakeet|whisper
use anyhow::{bail, ensure, Context, Result};
use micdrop_audio::{read_wav, Backend, Recognizer, RecognizerOptions, Segmenter, VadConfig};
use std::{path::PathBuf, time::Instant};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    ensure!(
        args.len() >= 3,
        "Usage: eval_english MODEL_DIR AUDIO_DIR parakeet|whisper [COMMAND_ID ...]"
    );
    let model_dir = PathBuf::from(&args[0]);
    let audio_dir = PathBuf::from(&args[1]);
    let backend = match args[2].as_str() {
        "parakeet" => Backend::Parakeet,
        "whisper" => Backend::Whisper,
        other => bail!("Unknown backend {other:?}; expected parakeet or whisper"),
    };

    let load_started = Instant::now();
    let recognizer = Recognizer::load(RecognizerOptions {
        model_dir,
        backend,
        threads: 4,
        language: (backend == Backend::Whisper).then(|| "en".to_owned()),
    })?;
    eprintln!("Model load: {} ms", load_started.elapsed().as_millis());

    let readers = (1..=30).map(|index| ("audio", format!("en{index:02}")));
    let commands = args[3..].iter().map(|id| ("commands", id.clone()));
    for (group, id) in readers.chain(commands) {
        ensure!(
            !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
            "Invalid case ID"
        );
        let path = audio_dir.join(group).join(format!("{id}.wav"));
        let samples =
            read_wav(&path).with_context(|| format!("Invalid or missing audio for {id}"))?;
        ensure!(!samples.is_empty(), "Audio for {id} is empty");
        ensure!(
            samples.iter().all(|sample| sample.is_finite()),
            "Audio for {id} contains non-finite samples"
        );
        let audio_seconds = samples.len() as f64 / micdrop_audio::SAMPLE_RATE as f64;

        let decode_started = Instant::now();
        let mut segmenter = Segmenter::new(VadConfig::default());
        let mut hypotheses = Vec::new();
        for chunk in samples.chunks(1600) {
            for utterance in segmenter.push(chunk) {
                hypotheses.push(recognizer.transcribe(&utterance.samples)?.text);
            }
        }
        if let Some(tail) = segmenter.flush() {
            hypotheses.push(recognizer.transcribe(&tail.samples)?.text);
        }
        let decode_ms = decode_started.elapsed().as_millis();
        let hypothesis = hypotheses
            .iter()
            .map(String::as_str)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let line = serde_json::json!({
            "id": id,
            "hypothesis": hypothesis,
            "audio_seconds": audio_seconds,
            "decode_ms": decode_ms,
            "segments": hypotheses.len(),
        });
        println!("{line}");
    }
    Ok(())
}
