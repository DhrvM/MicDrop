use crate::dsp::{rms, Resampler};
use crate::{AutomaticGainControl, SAMPLE_RATE};
use anyhow::{bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

#[derive(Clone, Debug, Default)]
pub struct CaptureOptions {
    /// Exact native input-device name. None uses macOS's default input device.
    pub device: Option<String>,
    pub whisper_mode: bool,
}

#[derive(Debug)]
pub struct AudioFrame {
    /// Mono 16 kHz, normalized to [-1, 1].
    pub samples: Vec<f32>,
    pub rms: f32,
    /// Approximate end of capture, on Rust's monotonic clock, for audio mixing.
    pub captured_at: std::time::Instant,
}

#[derive(Debug)]
pub enum CaptureEvent {
    Frame(AudioFrame),
    Error(String),
    /// Number of dropped 16 kHz samples. Consumers must surface a recovery alert.
    Overflow(u64),
}

/// Owns the native CoreAudio stream. Dropping this value closes the microphone.
pub struct Microphone {
    _stream: cpal::Stream,
    receiver: Receiver<CaptureEvent>,
    dropped: Arc<AtomicU64>,
    unreported_drops: Arc<AtomicU64>,
    pub device_name: String,
    pub input_sample_rate: u32,
}

impl Microphone {
    pub fn start(options: CaptureOptions) -> Result<Self> {
        let host = cpal::default_host();
        let device = if let Some(name) = options.device.as_deref() {
            host.input_devices()?
                .find(|d| d.name().ok().as_deref() == Some(name))
                .with_context(|| {
                    format!("No microphone named {name:?}; list input devices first")
                })?
        } else {
            host.default_input_device()
                .context("No input device is available")?
        };
        let device_name = device.name()?;
        let supported = device
            .default_input_config()
            .context("Cannot read microphone format; check macOS Microphone permission")?;
        let config: cpal::StreamConfig = supported.clone().into();
        let input_sample_rate = config.sample_rate.0;
        let (sender, receiver) = sync_channel(256);
        let dropped = Arc::new(AtomicU64::new(0));
        let unreported_drops = Arc::new(AtomicU64::new(0));
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => build_stream::<f32>(
                &device,
                &config,
                sender,
                dropped.clone(),
                unreported_drops.clone(),
                options.whisper_mode,
            )?,
            cpal::SampleFormat::F64 => build_stream::<f64>(
                &device,
                &config,
                sender,
                dropped.clone(),
                unreported_drops.clone(),
                options.whisper_mode,
            )?,
            cpal::SampleFormat::I16 => build_stream::<i16>(
                &device,
                &config,
                sender,
                dropped.clone(),
                unreported_drops.clone(),
                options.whisper_mode,
            )?,
            cpal::SampleFormat::I32 => build_stream::<i32>(
                &device,
                &config,
                sender,
                dropped.clone(),
                unreported_drops.clone(),
                options.whisper_mode,
            )?,
            cpal::SampleFormat::U16 => build_stream::<u16>(
                &device,
                &config,
                sender,
                dropped.clone(),
                unreported_drops.clone(),
                options.whisper_mode,
            )?,
            format => bail!("Unsupported native microphone sample format: {format}"),
        };
        stream.play().context("Cannot start microphone; allow MicDrop in System Settings > Privacy & Security > Microphone")?;
        Ok(Self {
            _stream: stream,
            receiver,
            dropped,
            unreported_drops,
            device_name,
            input_sample_rate,
        })
    }

    pub fn receiver(&self) -> &Receiver<CaptureEvent> {
        &self.receiver
    }

    pub fn dropped_samples(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Stop callbacks before draining, retaining all queued audio and loss alerts.
    /// The sinc resampler's sub-2ms look-ahead is discarded at device close.
    pub fn stop(self) -> Vec<CaptureEvent> {
        drop(self._stream);
        let mut events: Vec<_> = self.receiver.try_iter().collect();
        let lost = self.unreported_drops.load(Ordering::Relaxed);
        if lost > 0 {
            events.push(CaptureEvent::Overflow(lost));
        }
        events
    }
}

pub fn input_devices() -> Result<Vec<String>> {
    cpal::default_host()
        .input_devices()?
        .map(|d| d.name().map_err(Into::into))
        .collect()
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sender: SyncSender<CaptureEvent>,
    dropped: Arc<AtomicU64>,
    unreported_drops: Arc<AtomicU64>,
    whisper: bool,
) -> Result<cpal::Stream>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    let channels = config.channels as usize;
    if channels == 0 {
        bail!("Input device reported zero channels");
    }
    let mut converter = Resampler::new(config.sample_rate.0, SAMPLE_RATE);
    let config_sample_rate = config.sample_rate.0;
    let mut gain = AutomaticGainControl::default();
    let errors = sender.clone();
    Ok(device.build_input_stream(
        config,
        move |data: &[T], info: &cpal::InputCallbackInfo| {
            let now = std::time::Instant::now();
            let stamp = info.timestamp();
            let latency = stamp
                .callback
                .duration_since(&stamp.capture)
                .unwrap_or_default();
            // CoreAudio's input timestamp refers to the first sample. The
            // meeting mixer consumes end timestamps for both capture sources.
            let captured_at = now.checked_sub(latency).unwrap_or(now)
                + std::time::Duration::from_secs_f64(
                    data.len() as f64 / channels as f64 / config_sample_rate as f64,
                );
            let mono: Vec<f32> = data
                .chunks_exact(channels)
                .map(|frame| {
                    frame
                        .iter()
                        .map(|x| <f32 as cpal::FromSample<T>>::from_sample_(*x))
                        .sum::<f32>()
                        / channels as f32
                })
                .map(|x| {
                    if x.is_finite() {
                        x.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                })
                .collect();
            let mut samples = converter.push(&mono);
            if samples.is_empty() {
                return;
            }
            if whisper {
                gain.process(&mut samples);
            }
            let level = rms(&samples);
            let lost = unreported_drops.load(Ordering::Relaxed);
            if lost > 0 && sender.try_send(CaptureEvent::Overflow(lost)).is_ok() {
                unreported_drops.store(0, Ordering::Relaxed);
            }
            let len = samples.len() as u64;
            if sender
                .try_send(CaptureEvent::Frame(AudioFrame {
                    samples,
                    rms: level,
                    captured_at,
                }))
                .is_err()
            {
                dropped.fetch_add(len, Ordering::Relaxed);
                unreported_drops.fetch_add(len, Ordering::Relaxed);
            }
        },
        move |error| {
            // Never block the realtime callback on a slow recognizer or UI.
            let _ = errors.try_send(CaptureEvent::Error(error.to_string()));
        },
        None,
    )?)
}
