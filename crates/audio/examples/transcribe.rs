//! cargo run -p micdrop-audio --release --example transcribe -- MODEL_DIR AUDIO.wav [whisper]
use anyhow::{Context, Result};
use micdrop_audio::{read_wav, Backend, Recognizer, RecognizerOptions};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let model_dir = args
        .next()
        .context("Provide MODEL_DIR AUDIO.wav [whisper]")?
        .into();
    let audio_path = args.next().context("Provide AUDIO.wav")?;
    let backend = if args.next().as_deref() == Some("whisper") {
        Backend::Whisper
    } else {
        Backend::Parakeet
    };
    let samples = read_wav(audio_path)?;
    let started = std::time::Instant::now();
    let options = RecognizerOptions {
        model_dir,
        backend,
        ..Default::default()
    };
    let hotwords: Vec<String> = std::env::var("MICDROP_HOTWORDS")
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    let recognizer = Recognizer::load_with_hotwords(options, &hotwords)?;
    eprintln!("Model load: {} ms", started.elapsed().as_millis());
    for pass in 1..=2 {
        let result = recognizer.transcribe(&samples)?;
        println!("{}", result.text);
        eprintln!(
            "Pass {pass}: {} ms / {:.2} s audio, real-time factor {:.3}",
            result.inference_ms,
            result.audio_seconds,
            result.inference_ms as f32 / (result.audio_seconds * 1000.0)
        );
    }
    Ok(())
}
