use crate::dsp::{rms, Resampler};
use crate::{AutomaticGainControl, SAMPLE_RATE};
use anyhow::{bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::OnceLock;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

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
    _stream: Option<cpal::Stream>,
    receiver: Receiver<CaptureEvent>,
    dropped: Arc<AtomicU64>,
    unreported_drops: Arc<AtomicU64>,
    pub device_name: String,
    pub input_sample_rate: u32,
    monitor_stop: Arc<AtomicBool>,
    monitor: Option<JoinHandle<()>>,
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
        let monitor_sender = sender.clone();
        let dropped = Arc::new(AtomicU64::new(0));
        let unreported_drops = Arc::new(AtomicU64::new(0));
        let last_callback_ms = Arc::new(AtomicU64::new(now_ms()));
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => build_stream::<f32>(
                &device,
                &config,
                sender,
                dropped.clone(),
                unreported_drops.clone(),
                options.whisper_mode,
                last_callback_ms.clone(),
            )?,
            cpal::SampleFormat::F64 => build_stream::<f64>(
                &device,
                &config,
                sender,
                dropped.clone(),
                unreported_drops.clone(),
                options.whisper_mode,
                last_callback_ms.clone(),
            )?,
            cpal::SampleFormat::I16 => build_stream::<i16>(
                &device,
                &config,
                sender,
                dropped.clone(),
                unreported_drops.clone(),
                options.whisper_mode,
                last_callback_ms.clone(),
            )?,
            cpal::SampleFormat::I32 => build_stream::<i32>(
                &device,
                &config,
                sender,
                dropped.clone(),
                unreported_drops.clone(),
                options.whisper_mode,
                last_callback_ms.clone(),
            )?,
            cpal::SampleFormat::U16 => build_stream::<u16>(
                &device,
                &config,
                sender,
                dropped.clone(),
                unreported_drops.clone(),
                options.whisper_mode,
                last_callback_ms.clone(),
            )?,
            format => bail!("Unsupported native microphone sample format: {format}"),
        };
        stream.play().context("Cannot start microphone; allow MicDrop in System Settings > Privacy & Security > Microphone")?;
        last_callback_ms.store(now_ms(), Ordering::Relaxed);
        let monitor_stop = Arc::new(AtomicBool::new(false));
        let monitor_device = device_name.clone();
        let selected = options.device.is_some();
        let monitor_stop_thread = monitor_stop.clone();
        let monitor = thread::Builder::new()
            .name("micdrop-input-watchdog".into())
            .spawn(move || {
                let mut last_device_check = 0u64;
                let mut state = WatchdogState::default();
                while !monitor_stop_thread.load(Ordering::Relaxed) {
                    thread::park_timeout(Duration::from_millis(250));
                    if monitor_stop_thread.load(Ordering::Relaxed) {
                        break;
                    }
                    let now = now_ms();
                    let callback_at = last_callback_ms.load(Ordering::Relaxed);
                    let device_status = if now.saturating_sub(last_device_check) >= 2000 {
                        last_device_check = now;
                        let host = cpal::default_host();
                        if selected {
                            match host.input_devices() {
                                Ok(mut devices) => Some(
                                    devices
                                        .any(|d| d.name().ok().as_deref() == Some(&monitor_device)),
                                ),
                                Err(_) => None,
                            }
                        } else {
                            host.default_input_device()
                                .and_then(|d| d.name().ok())
                                .map(|name| name == monitor_device)
                        }
                    } else {
                        None
                    };
                    if let Some(message) =
                        state.check(now, callback_at, device_status, &monitor_device, selected)
                    {
                        if monitor_sender
                            .try_send(CaptureEvent::Error(message))
                            .is_err()
                        {
                            state.stall_reported = false;
                            state.device_reported = false;
                        }
                    }
                }
            })
            .context("Cannot start microphone health monitor")?;
        Ok(Self {
            _stream: Some(stream),
            receiver,
            dropped,
            unreported_drops,
            device_name,
            input_sample_rate,
            monitor_stop,
            monitor: Some(monitor),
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
    pub fn stop(mut self) -> Vec<CaptureEvent> {
        self.monitor_stop.store(true, Ordering::Relaxed);
        if let Some(monitor) = self.monitor.take() {
            monitor.thread().unpark();
            let _ = monitor.join();
        }
        drop(self._stream.take());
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
    last_callback_ms: Arc<AtomicU64>,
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
            last_callback_ms.store(now_ms(), Ordering::Relaxed);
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

#[derive(Default)]
struct WatchdogState {
    stall_reported: bool,
    device_reported: bool,
}

impl WatchdogState {
    fn check(
        &mut self,
        now: u64,
        callback_at: u64,
        device_status: Option<bool>,
        device: &str,
        selected: bool,
    ) -> Option<String> {
        if now.saturating_sub(callback_at) <= 3000 {
            self.stall_reported = false;
        }
        let stalled = now.saturating_sub(callback_at) > 3000;
        if stalled && !self.stall_reported {
            self.stall_reported = true;
            return Some(format!("Microphone \"{device}\" stopped delivering audio for 3 seconds; reconnect it or select another input"));
        }
        if let Some(present) = device_status {
            if present {
                self.device_reported = false;
            } else if !self.device_reported {
                self.device_reported = true;
                return Some(if selected {
                    format!("Microphone \"{device}\" disconnected; reconnect it or choose another input")
                } else {
                    "The default microphone changed; restart capture to use the new input".into()
                });
            }
        }
        None
    }
}

fn now_ms() -> u64 {
    static EPOCH: OnceLock<std::time::Instant> = OnceLock::new();
    EPOCH
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis()
        .min(u64::MAX as u128) as u64
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.monitor_stop.store(true, Ordering::Relaxed);
        if let Some(monitor) = self.monitor.take() {
            monitor.thread().unpark();
            let _ = monitor.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watchdog_reports_a_stalled_microphone_once_and_recovers_after_callback() {
        let mut state = WatchdogState::default();
        assert!(state.check(3_001, 0, None, "Bluetooth Mic", true).is_some());
        assert!(state.check(3_500, 0, None, "Bluetooth Mic", true).is_none());
        assert!(state
            .check(3_600, 3_600, None, "Bluetooth Mic", true)
            .is_none());
        assert!(state
            .check(7_000, 3_600, None, "Bluetooth Mic", true)
            .is_some());
    }

    #[test]
    fn watchdog_reports_device_disconnect_and_default_switch() {
        let mut selected = WatchdogState::default();
        let error = selected
            .check(1_000, 1_000, Some(false), "AirPods", true)
            .unwrap();
        assert!(error.contains("AirPods") && error.contains("disconnected"));
        assert!(selected
            .check(1_500, 1_500, Some(false), "AirPods", true)
            .is_none());
        assert!(selected
            .check(2_000, 2_000, Some(true), "AirPods", true)
            .is_none());
        assert!(selected
            .check(2_500, 2_500, Some(false), "AirPods", true)
            .is_some());

        let mut default = WatchdogState::default();
        let error = default
            .check(1_000, 1_000, Some(false), "Built-in Microphone", false)
            .unwrap();
        assert!(error.contains("default microphone changed"));
    }

    #[test]
    fn watchdog_ignores_transient_device_enumeration_failure() {
        let mut state = WatchdogState::default();
        assert!(state.check(1_000, 1_000, None, "AirPods", true).is_none());
        assert!(state
            .check(1_500, 1_500, Some(true), "AirPods", true)
            .is_none());
    }

    #[test]
    fn monitor_stop_unparks_and_joins_promptly() {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let monitor = thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                thread::park_timeout(Duration::from_secs(30));
            }
        });
        stop.store(true, Ordering::Relaxed);
        monitor.thread().unpark();
        assert!(monitor.join().is_ok());
    }
}
