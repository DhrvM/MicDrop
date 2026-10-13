use anyhow::{Context, Result};
use micdrop_audio::{diarize, read_wav};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let models = args
        .next()
        .context("Provide DIARIZATION_MODEL_DIR AUDIO.wav [NUM_SPEAKERS]")?;
    let samples = read_wav(args.next().context("Provide AUDIO.wav")?)?;
    let count = args.next().map(|n| n.parse()).transpose()?;
    for segment in diarize(&samples, models, count)? {
        println!(
            "{:.2}–{:.2}: Speaker {}",
            segment.start_seconds, segment.end_seconds, segment.speaker
        );
    }
    Ok(())
}
