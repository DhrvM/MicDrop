use crate::{dsp::rms, SAMPLE_RATE};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VadConfig {
    pub threshold: f32,
    pub endpoint_ms: u32,
    pub short_pause_ms: u32,
    pub min_speech_ms: u32,
    pub pre_roll_ms: u32,
    pub max_utterance_ms: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            threshold: 0.008,
            endpoint_ms: 360,
            short_pause_ms: 120,
            min_speech_ms: 80,
            pre_roll_ms: 160,
            max_utterance_ms: 12_000,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pause {
    /// Offset within the utterance at which the silence begins.
    pub at_seconds: f32,
    pub duration_ms: u32,
}

#[derive(Clone, Debug)]
pub struct Utterance {
    pub samples: Vec<f32>,
    pub pause_ms: u32,
    pub pauses: Vec<Pause>,
    /// True for max-length/manual flush boundaries, false for silence endpoints.
    pub forced: bool,
}

/// Small energy VAD with hysteresis, pre-roll, and bounded utterances. It is
/// deliberately local and dependency-free; it is not a neural speech classifier.
pub struct Segmenter {
    config: VadConfig,
    pending: VecDeque<f32>,
    pre_roll: VecDeque<f32>,
    current: Vec<f32>,
    pauses: Vec<Pause>,
    voiced_frames: u32,
    silence_frames: u32,
    onset_frames: u32,
    active: bool,
}

impl Segmenter {
    const FRAME: usize = 320;
    const FRAME_MS: u32 = 20;

    pub fn new(mut config: VadConfig) -> Self {
        config.threshold = if config.threshold.is_finite() {
            config.threshold.clamp(0.0001, 0.5)
        } else {
            0.008
        };
        config.endpoint_ms = config.endpoint_ms.clamp(80, 3000);
        config.max_utterance_ms = config.max_utterance_ms.clamp(1000, 60000);
        config.pre_roll_ms = config.pre_roll_ms.clamp(60, 500);
        config.min_speech_ms = config.min_speech_ms.clamp(20, 500);
        Self {
            config,
            pending: VecDeque::new(),
            pre_roll: VecDeque::new(),
            current: Vec::new(),
            pauses: Vec::new(),
            voiced_frames: 0,
            silence_frames: 0,
            onset_frames: 0,
            active: false,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// A replaceable hypothesis window, never consumed as a final utterance.
    pub fn preview(&self) -> Option<Vec<f32>> {
        (self.active && self.voiced_frames * Self::FRAME_MS >= 160).then(|| self.current.clone())
    }

    pub fn push(&mut self, samples: &[f32]) -> Vec<Utterance> {
        self.pending
            .extend(samples.iter().map(|x| if x.is_finite() { *x } else { 0.0 }));
        let mut result = Vec::new();
        while self.pending.len() >= Self::FRAME {
            let frame: Vec<f32> = self.pending.drain(..Self::FRAME).collect();
            if let Some(utterance) = self.process_frame(&frame) {
                result.push(utterance);
            }
        }
        result
    }

    fn process_frame(&mut self, frame: &[f32]) -> Option<Utterance> {
        let threshold = self.config.threshold * if self.active { 0.65 } else { 1.0 };
        let voiced = rms(frame) >= threshold;
        if !self.active {
            self.pre_roll.extend(frame);
            let capacity = self.config.pre_roll_ms as usize * SAMPLE_RATE as usize / 1000;
            while self.pre_roll.len() > capacity {
                self.pre_roll.pop_front();
            }
            self.onset_frames = if voiced { self.onset_frames + 1 } else { 0 };
            if self.onset_frames >= 2 {
                self.active = true;
                self.voiced_frames = self.onset_frames;
                self.silence_frames = 0;
                self.current.extend(self.pre_roll.drain(..));
            }
            return None;
        }
        if voiced {
            if self.silence_frames * Self::FRAME_MS >= self.config.short_pause_ms {
                self.pauses.push(Pause {
                    at_seconds: (self
                        .current
                        .len()
                        .saturating_sub(self.silence_frames as usize * Self::FRAME))
                        as f32
                        / SAMPLE_RATE as f32,
                    duration_ms: self.silence_frames * Self::FRAME_MS,
                });
            }
            self.silence_frames = 0;
            self.voiced_frames += 1;
        } else {
            self.silence_frames += 1;
        }
        self.current.extend_from_slice(frame);
        if self.silence_frames * Self::FRAME_MS >= self.config.endpoint_ms {
            return self.finish(false);
        }
        if self.current.len() * 1000 / SAMPLE_RATE as usize >= self.config.max_utterance_ms as usize
        {
            return self.finish(true);
        }
        None
    }

    fn finish(&mut self, forced: bool) -> Option<Utterance> {
        let meaningful = self.voiced_frames * Self::FRAME_MS >= self.config.min_speech_ms;
        let pause_ms = self.silence_frames * Self::FRAME_MS;
        let mut samples = std::mem::take(&mut self.current);
        // Keep 80 ms of tail so the model sees the end of the last phoneme.
        let trim = self.silence_frames.saturating_sub(4) as usize * Self::FRAME;
        samples.truncate(samples.len().saturating_sub(trim));
        let pauses = std::mem::take(&mut self.pauses);
        self.active = false;
        self.voiced_frames = 0;
        self.silence_frames = 0;
        self.onset_frames = 0;
        if meaningful && !samples.is_empty() {
            Some(Utterance {
                samples,
                pause_ms,
                pauses,
                forced,
            })
        } else {
            None
        }
    }

    pub fn flush(&mut self) -> Option<Utterance> {
        if self.active {
            self.current.extend(self.pending.drain(..));
            self.finish(true)
        } else {
            self.pending.clear();
            self.pre_roll.clear();
            self.onset_frames = 0;
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speech(ms: usize) -> Vec<f32> {
        (0..ms * 16)
            .map(|i| (i as f32 * 0.12).sin() * 0.1)
            .collect()
    }

    #[test]
    fn preserves_preroll_and_short_pause_until_endpoint() {
        let mut vad = Segmenter::new(VadConfig::default());
        assert!(vad.push(&vec![0.0; 1600]).is_empty());
        assert!(vad.push(&speech(200)).is_empty());
        assert!(vad.push(&vec![0.0; 160 * 16]).is_empty());
        assert!(vad.push(&speech(300)).is_empty());
        let result = vad.push(&vec![0.0; 360 * 16]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].pause_ms, 360);
        assert_eq!(result[0].pauses.len(), 1);
        assert_eq!(result[0].pauses[0].duration_ms, 160);
        assert!((result[0].pauses[0].at_seconds - 0.3).abs() < 0.001);
        assert!(!result[0].forced);
        assert!(vad.flush().is_none());
    }

    #[test]
    fn ignores_clicks_and_emits_manual_stop() {
        let mut vad = Segmenter::new(VadConfig::default());
        vad.push(&speech(20));
        assert!(vad.push(&vec![0.0; 8000]).is_empty());
        vad.push(&speech(100));
        let utterance = vad.flush().unwrap();
        assert!(utterance.forced);
        assert!(vad.flush().is_none());
    }

    #[test]
    fn partial_preview_does_not_consume_final_audio() {
        let mut vad = Segmenter::new(VadConfig::default());
        vad.push(&speech(400));
        let first = vad.preview().unwrap();
        let second = vad.preview().unwrap();
        assert_eq!(first, second);
        assert_eq!(vad.flush().unwrap().samples, first);
        assert!(vad.preview().is_none());
    }

    #[test]
    fn bounds_long_running_speech() {
        let mut vad = Segmenter::new(VadConfig {
            max_utterance_ms: 1000,
            ..Default::default()
        });
        let results = vad.push(&speech(2100));
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|u| u.forced && u.samples.len() <= 16000));
        assert!(vad.flush().is_some());
    }
}
