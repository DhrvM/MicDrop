use crate::{
    config::{self, Config},
    controller, summary,
};
use anyhow::{bail, Result};
use micdrop_audio::{CaptureEvent, CaptureOptions, Microphone, Recognizer};
use micdrop_platform as platform;
use std::{
    collections::VecDeque,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

// Each source writes onto the same monotonic 16 kHz timeline. Delayed buffers
// never shift later speech earlier; missing source intervals remain silence.
#[derive(Default)]
struct Track {
    samples: VecDeque<f32>,
    cursor: usize,
    previous_end: Option<i64>,
}
impl Track {
    fn push(&mut self, end: i64, samples: &[f32]) -> Result<()> {
        let mut start = end - samples.len() as i64;
        // Round-off/clock conversion jitter below 2 ms is not a real gap.
        if let Some(previous) = self.previous_end {
            if (start - previous).abs() <= 32 {
                start = previous;
            }
        }
        let end = start + samples.len() as i64;
        self.previous_end = Some(end);
        if end <= 0 {
            return Ok(());
        }
        let skipped = (self.cursor as i64 - start).max(0) as usize;
        if self.cursor > 0 && skipped > 320 {
            bail!("Audio arrived too late for the meeting timeline; captured audio was saved");
        }
        let skip = skipped.min(samples.len());
        let offset = (start - self.cursor as i64).max(0) as usize;
        let remaining = &samples[skip..];
        if offset + remaining.len() > 32_000 {
            bail!("Audio capture clock drift exceeded the bounded meeting buffer");
        }
        self.samples
            .resize(self.samples.len().max(offset + remaining.len()), 0.0);
        for (index, &sample) in remaining.iter().enumerate() {
            self.samples[offset + index] = sample;
        }
        Ok(())
    }
    fn next(&mut self) -> f32 {
        self.cursor += 1;
        self.samples.pop_front().unwrap_or(0.0)
    }
}

fn timestamp(end: Instant, origin: Instant) -> i64 {
    if end >= origin {
        (end.duration_since(origin).as_secs_f64() * 16000.0).round() as i64
    } else {
        -(origin.duration_since(end).as_secs_f64() * 16000.0).round() as i64
    }
}

fn mic_event(event: CaptureEvent, origin: Instant, track: &mut Track) -> Result<()> {
    match event {
        CaptureEvent::Frame(frame) => {
            track.push(timestamp(frame.captured_at, origin), &frame.samples)
        }
        CaptureEvent::Error(error) => bail!("Microphone capture failed: {error}"),
        CaptureEvent::Overflow(count) => bail!("Microphone overflow ({count} samples)"),
    }
}

pub fn record(
    config: &Config,
    output: &Path,
    seconds: u64,
    system: bool,
    with_mic: bool,
) -> Result<()> {
    if !(1..=14_400).contains(&seconds) {
        bail!("seconds must be between 1 and 14400");
    }
    if output.exists() {
        bail!("Output already exists: {}", output.display());
    }
    if with_mic && !system {
        bail!("--with-mic is used with --system; microphone alone is the default");
    }
    // Authorize/start system audio before opening the microphone, since first-run
    // Screen Recording consent can take an arbitrary amount of time.
    let mut system_capture = if system {
        Some(platform::SystemAudioCapture::start()?)
    } else {
        None
    };
    let system_frames = system_capture
        .as_mut()
        .map(|s| s.take_receiver())
        .transpose()?;
    let system_errors = system_capture
        .as_mut()
        .map(|s| s.take_error_receiver())
        .transpose()?;
    let microphone = if !system || with_mic {
        if !platform::request_microphone_permission()? {
            bail!("Microphone permission is required");
        }
        Some(Microphone::start(CaptureOptions {
            device: config.microphone.clone(),
            whisper_mode: config.whisper_mode,
        })?)
    } else {
        None
    };
    let mixed = system && microphone.is_some();
    config::private_write(output, &[])?;
    let mut writer = hound::WavWriter::create(
        output,
        hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    let keep_running = Arc::new(AtomicBool::new(true));
    let running = keep_running.clone();
    ctrlc::set_handler(move || {
        running.store(false, Ordering::Relaxed);
    })?;
    let origin = Instant::now();
    let mut mic = Track::default();
    let mut desktop = Track::default();
    let mut failure: Option<anyhow::Error> = None;
    eprintln!("Recording {} · Ctrl-C to stop", output.display());
    let capture = (|| -> Result<()> {
        while origin.elapsed().as_secs() < seconds && keep_running.load(Ordering::Relaxed) {
            if let Some(microphone) = &microphone {
                for event in microphone.receiver().try_iter() {
                    mic_event(event, origin, &mut mic)?;
                }
            }
            if let Some(frames) = &system_frames {
                for frame in frames.try_iter() {
                    desktop.push(timestamp(frame.captured_at, origin), &frame.samples)?;
                }
            }
            if let Some(errors) = &system_errors {
                if let Ok(error) = errors.try_recv() {
                    bail!("System capture failed: {error}");
                }
            }
            let due = ((origin.elapsed().as_secs_f64() - 0.25).max(0.0) * 16000.0) as usize;
            write_until(&mut writer, &mut mic, &mut desktop, due, mixed)?;
            writer.flush()?;
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    })();
    if let Err(error) = capture {
        failure = Some(error);
    }
    let finished_at = origin.elapsed().as_secs_f64().min(seconds as f64);
    if let Some(microphone) = microphone {
        for event in microphone.stop() {
            if let Err(error) = mic_event(event, origin, &mut mic) {
                failure.get_or_insert(error);
            }
        }
    }
    if let Some(capture) = system_capture.as_mut() {
        if let Err(error) = capture.stop() {
            failure.get_or_insert(error);
        }
    }
    if let Some(frames) = system_frames {
        for frame in frames.try_iter() {
            if let Err(error) = desktop.push(timestamp(frame.captured_at, origin), &frame.samples) {
                failure.get_or_insert(error);
            }
        }
    }
    if let Some(errors) = system_errors {
        if let Ok(error) = errors.try_recv() {
            failure.get_or_insert(anyhow::anyhow!(error));
        }
    }
    let tail = write_until(
        &mut writer,
        &mut mic,
        &mut desktop,
        (finished_at * 16000.0).round() as usize,
        mixed,
    );
    if let Err(error) = tail {
        failure.get_or_insert(error);
    }
    // Even stream shutdown failure must leave a finalized, recoverable WAV.
    writer.finalize()?;
    if let Some(error) = failure {
        bail!(
            "Recording interrupted; captured audio saved to {}: {error:#}",
            output.display()
        );
    }
    eprintln!("Saved {}", output.display());
    Ok(())
}

fn write_until<W: std::io::Write + std::io::Seek>(
    writer: &mut hound::WavWriter<W>,
    mic: &mut Track,
    desktop: &mut Track,
    end: usize,
    mixed: bool,
) -> Result<()> {
    while mic.cursor < end {
        let value = mic.next() + desktop.next();
        let value = if mixed { value * 0.5 } else { value };
        writer.write_sample((value.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
    }
    Ok(())
}

pub fn meeting(
    config: &Config,
    input: &Path,
    models: &Path,
    speakers: Option<usize>,
    summarize: bool,
    output: Option<&Path>,
) -> Result<()> {
    let samples = micdrop_audio::read_wav(input)?;
    let segments = micdrop_audio::diarize(&samples, models, speakers)?;
    let recognizer = Recognizer::load(controller::recognizer_options(config))?;
    let mut transcript = Vec::new();
    let mut text = String::new();
    for segment in segments {
        let start = (segment.start_seconds as f64 * 16000.0) as usize;
        let end = ((segment.end_seconds as f64 * 16000.0) as usize).min(samples.len());
        if start >= end {
            continue;
        }
        let mut parts = Vec::new();
        for chunk in samples[start..end].chunks(16000 * 30) {
            parts.push(recognizer.transcribe(chunk)?.text);
        }
        let words = parts.join(" ");
        text.push_str(&format!(
            "[{:.2}–{:.2}] Speaker {}: {}\n",
            segment.start_seconds, segment.end_seconds, segment.speaker, words
        ));
        transcript.push(serde_json::json!({"speaker":segment.speaker,"start_seconds":segment.start_seconds,"end_seconds":segment.end_seconds,"text":words}));
    }
    // Save transcription before starting the optional LLM pass. An unavailable
    // local model must not discard a completed meeting transcript.
    if let Some(path) = output {
        crate::output_json(
            &serde_json::json!({"text":text,"segments":transcript,"summary":null}),
            Some(path),
        )?;
    }
    let (summary, summary_error) = if summarize {
        match crate::runtime()?.block_on(summary::summarize(config, &text)) {
            Ok(value) => (Some(value), None),
            Err(error) => (None, Some(format!("{error:#}"))),
        }
    } else {
        (None, None)
    };
    crate::output_json(
        &serde_json::json!({"text":text,"segments":transcript,"summary":summary,"summary_error":summary_error}),
        output,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timestamps_preserve_gaps_and_trim_pre_recording_audio() {
        let mut track = Track::default();
        track.push(2, &[1.0; 4]).unwrap();
        assert_eq!(track.next(), 1.0);
        assert_eq!(track.next(), 1.0);
        track.push(402, &[0.5; 2]).unwrap();
        for _ in 2..400 {
            assert_eq!(track.next(), 0.0);
        }
        assert_eq!(track.next(), 0.5);
        assert_eq!(track.next(), 0.5);
    }
    #[test]
    fn late_audio_is_reported_instead_of_shifting_the_timeline() {
        let mut track = Track::default();
        for _ in 0..1600 {
            track.next();
        }
        assert!(track.push(800, &[1.0; 800]).is_err());
        assert!(track.push(100_000, &[1.0; 100]).is_err());
    }
}
