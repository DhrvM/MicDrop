use std::f64::consts::PI;

/// Streaming windowed-sinc resampler. A low-pass kernel avoids folding ultrasonic
/// input down into the speech band when capturing at 44.1/48 kHz. Its 24-sample
/// look-ahead adds less than 2 ms; phase persists across device callbacks.
pub(crate) struct Resampler {
    buffer: Vec<f32>,
    position: f64,
    step: f64,
    cutoff: f64,
    passthrough: bool,
}

impl Resampler {
    const RADIUS: usize = 24;

    pub(crate) fn new(input_rate: u32, output_rate: u32) -> Self {
        assert!(input_rate > 0 && output_rate > 0);
        Self {
            buffer: vec![0.0; Self::RADIUS],
            position: Self::RADIUS as f64,
            step: input_rate as f64 / output_rate as f64,
            cutoff: (output_rate as f64 / input_rate as f64).min(1.0) * 0.94,
            passthrough: input_rate == output_rate,
        }
    }

    pub(crate) fn push(&mut self, input: &[f32]) -> Vec<f32> {
        if self.passthrough {
            return input.to_vec();
        }
        self.buffer.extend_from_slice(input);
        let mut output = Vec::with_capacity((input.len() as f64 / self.step).ceil() as usize);
        while self.position + (Self::RADIUS as f64) < self.buffer.len() as f64 {
            let center = self.position.floor() as usize;
            let start = center.saturating_sub(Self::RADIUS - 1);
            let end = center + Self::RADIUS;
            let mut weighted = 0.0;
            let mut weights = 0.0;
            for i in start..=end {
                let x = i as f64 - self.position;
                let sinc_x = PI * x * self.cutoff;
                let sinc = if sinc_x.abs() < 1e-10 {
                    1.0
                } else {
                    sinc_x.sin() / sinc_x
                };
                let window = 0.5 + 0.5 * (PI * x / Self::RADIUS as f64).cos();
                let weight = self.cutoff * sinc * window;
                weighted += self.buffer[i] as f64 * weight;
                weights += weight;
            }
            output.push((weighted / weights) as f32);
            self.position += self.step;
        }
        let consumed = (self.position.floor() as usize).saturating_sub(Self::RADIUS);
        if consumed > 0 {
            self.buffer.drain(..consumed);
            self.position -= consumed as f64;
        }
        output
    }
}

/// Convert a whole recording, preserving the expected duration.
pub fn resample(samples: &[f32], input_rate: u32, output_rate: u32) -> Vec<f32> {
    if samples.is_empty() || input_rate == 0 || output_rate == 0 {
        return Vec::new();
    }
    let mut converter = Resampler::new(input_rate, output_rate);
    let mut result = converter.push(samples);
    if input_rate != output_rate {
        result.extend(converter.push(&[0.0; Resampler::RADIUS * 2]));
        result.truncate(((samples.len() as u64 * output_rate as u64) / input_rate as u64) as usize);
    }
    result
}

pub(crate) fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
}

/// Conservative whisper amplification with a noise gate and a soft limiter.
/// This improves level, not the acoustic model's training or noise rejection.
pub struct AutomaticGainControl {
    gain: f32,
}

impl Default for AutomaticGainControl {
    fn default() -> Self {
        Self { gain: 1.0 }
    }
}

impl AutomaticGainControl {
    pub fn process(&mut self, samples: &mut [f32]) {
        let level = rms(samples);
        let target = if level < 0.0005 {
            1.0
        } else {
            (0.07 / level).clamp(1.0, 12.0)
        };
        let seconds = samples.len() as f32 / crate::SAMPLE_RATE as f32;
        let smoothing = 1.0 - (-seconds / if target < self.gain { 0.015 } else { 0.12 }).exp();
        self.gain += smoothing * (target - self.gain);
        for value in samples {
            *value = (*value * self.gain).tanh();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_preserves_duration_and_voice_frequency() {
        let input: Vec<_> = (0..48000)
            .map(|i| (2.0 * PI * i as f64 * 440.0 / 48000.0).sin() as f32)
            .collect();
        let output = resample(&input, 48000, 16000);
        assert_eq!(output.len(), 16000);
        let error = output[100..15900]
            .iter()
            .enumerate()
            .map(|(i, x)| (x - (2.0 * PI * (i + 100) as f64 * 440.0 / 16000.0).sin() as f32).abs())
            .sum::<f32>()
            / 15800.0;
        assert!(error < 0.005, "RMS fidelity error {error}");
    }

    #[test]
    fn callback_boundaries_do_not_change_resampling() {
        let input: Vec<_> = (0..44100).map(|i| (i as f32 * 0.04).sin()).collect();
        let expected = resample(&input, 44100, 16000);
        let mut converter = Resampler::new(44100, 16000);
        let mut actual = Vec::new();
        for chunk in input.chunks(317) {
            actual.extend(converter.push(chunk));
        }
        actual.extend(converter.push(&[0.0; 48]));
        actual.truncate(expected.len());
        for (a, b) in actual.iter().zip(&expected) {
            assert!((a - b).abs() < 0.0001);
        }
    }

    #[test]
    fn downsampling_rejects_aliases() {
        let input: Vec<_> = (0..48000)
            .map(|i| (2.0 * PI * i as f64 * 12000.0 / 48000.0).sin() as f32)
            .collect();
        let output = resample(&input, 48000, 16000);
        assert!(rms(&output[100..15900]) < 0.01);
    }

    #[test]
    fn whisper_gain_does_not_amplify_silence() {
        let mut agc = AutomaticGainControl::default();
        let mut silence = vec![0.0; 320];
        agc.process(&mut silence);
        assert_eq!(silence, vec![0.0; 320]);
        for _ in 0..100 {
            let mut quiet = vec![0.006; 320];
            agc.process(&mut quiet);
        }
        let mut quiet = vec![0.006; 320];
        agc.process(&mut quiet);
        assert!(rms(&quiet) > 0.05);
        let mut loud = vec![1.0; 320];
        agc.process(&mut loud);
        assert!(loud.iter().all(|x| x.is_finite() && *x <= 1.0));
    }
}
