//! Audio stays local. The recognizer is loaded once and reused for every utterance.
mod capture;
mod diarization;
mod dsp;
mod recognizer;
mod vad;
mod wav;

pub use capture::{input_devices, AudioFrame, CaptureEvent, CaptureOptions, Microphone};
pub use diarization::{diarize, SpeakerSegment};
pub use dsp::{resample, AutomaticGainControl};
pub use recognizer::{Backend, Recognizer, RecognizerOptions, Transcript};
pub use vad::{Pause, Segmenter, Utterance, VadConfig};
pub use wav::{read_wav, write_wav};

pub const SAMPLE_RATE: u32 = 16_000;
