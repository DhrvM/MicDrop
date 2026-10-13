use anyhow::{bail, Context, Result};
use std::path::Path;

/// Read PCM16/24/32 or float WAV, downmix channels, and convert to mono16k.
pub fn read_wav(path: impl AsRef<Path>) -> Result<Vec<f32>> {
    let mut reader = hound::WavReader::open(path.as_ref())
        .with_context(|| format!("Read audio {}", path.as_ref().display()))?;
    let spec = reader.spec();
    if spec.channels == 0 || spec.sample_rate == 0 {
        bail!("WAV has invalid channel count or sample rate");
    }
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<std::result::Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let divisor = 2.0_f32.powi(spec.bits_per_sample as i32 - 1);
            reader
                .samples::<i32>()
                .map(|sample| sample.map(|x| x as f32 / divisor))
                .collect::<std::result::Result<_, _>>()?
        }
    };
    if !interleaved.len().is_multiple_of(spec.channels as usize) {
        bail!("WAV ends mid-frame");
    }
    if interleaved.iter().any(|x| !x.is_finite()) {
        bail!("WAV contains non-finite audio samples");
    }
    let mono: Vec<f32> = interleaved
        .chunks_exact(spec.channels as usize)
        .map(|frame| (frame.iter().sum::<f32>() / spec.channels as f32).clamp(-1.0, 1.0))
        .collect();
    Ok(crate::resample(&mono, spec.sample_rate, crate::SAMPLE_RATE))
}

/// Persist raw mono16k recording for a local retry. No audio leaves the machine.
pub fn write_wav(path: impl AsRef<Path>, samples: &[f32]) -> Result<()> {
    if samples.iter().any(|x| !x.is_finite()) {
        bail!("Cannot save non-finite audio");
    }
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: crate::SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path.as_ref(), spec)?;
    for sample in samples {
        writer.write_sample((sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16)?;
    }
    writer.finalize()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waveform_roundtrip_preserves_pcm() {
        let path = std::env::temp_dir().join(format!("micdrop-audio-{}.wav", std::process::id()));
        let input: Vec<_> = (0..16000).map(|i| (i as f32 * 0.02).sin() * 0.2).collect();
        write_wav(&path, &input).unwrap();
        let output = read_wav(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(output.len(), input.len());
        assert!(input
            .iter()
            .zip(output)
            .all(|(x, y)| (x - y).abs() < 0.00005));
    }
}
