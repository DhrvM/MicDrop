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
    let source_paths = if system && with_mic {
        Some((
            output.with_extension("mic.wav"),
            output.with_extension("system.wav"),
            output.with_extension("tracks.json"),
        ))
    } else {
        None
    };
    if let Some((mic, desktop, metadata)) = &source_paths {
        for path in [mic, desktop, metadata] {
            if path.exists() {
                bail!("Source track output already exists: {}", path.display());
            }
        }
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
    let mut writer = create_track(output)?;
    let mut sources = source_paths.as_ref().map(|(mic, desktop, metadata)| -> Result<_> {
        config::private_write(metadata, &serde_json::to_vec_pretty(&serde_json::json!({
            "schema_version": 1, "status": "recording", "sample_rate": 16000,
            "timeline": "shared_monotonic", "microphone": mic.file_name(),
            "system": desktop.file_name(), "mix": output.file_name(), "echo_cancellation": false
        }))?)?;
        Ok(SourceWriters { mic: create_track(mic)?, desktop: create_track(desktop)? })
    }).transpose()?;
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
            write_until(
                &mut writer,
                &mut mic,
                &mut desktop,
                due,
                mixed,
                sources.as_mut(),
            )?;
            writer.flush()?;
            if let Some(sources) = &mut sources {
                sources.mic.flush()?;
                sources.desktop.flush()?;
            }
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
        sources.as_mut(),
    );
    if let Err(error) = tail {
        failure.get_or_insert(error);
    }
    // Even stream shutdown failure must leave a finalized, recoverable WAV.
    if let Err(error) = writer.finalize() {
        failure.get_or_insert(error.into());
    }
    if let Some(sources) = sources {
        if let Err(error) = sources.mic.finalize() {
            failure.get_or_insert(error.into());
        }
        if let Err(error) = sources.desktop.finalize() {
            failure.get_or_insert(error.into());
        }
    }
    if let Some((mic, desktop, metadata)) = &source_paths {
        config::private_write(
            metadata,
            &serde_json::to_vec_pretty(&serde_json::json!({
                "schema_version": 1, "status": if failure.is_some() { "interrupted" } else { "completed" },
                "sample_rate": 16000, "timeline": "shared_monotonic",
                "microphone": mic.file_name(), "system": desktop.file_name(), "mix": output.file_name(),
                "duration_seconds": finished_at, "echo_cancellation": false,
                "error": failure.as_ref().map(|error| format!("{error:#}"))
            }))?,
        )?;
    }
    if let Some(error) = failure {
        bail!(
            "Recording interrupted; captured audio saved to {}: {error:#}",
            output.display()
        );
    }
    eprintln!("Saved {}", output.display());
    Ok(())
}

type WavWriter = hound::WavWriter<std::io::BufWriter<std::fs::File>>;
struct SourceWriters {
    mic: WavWriter,
    desktop: WavWriter,
}

fn create_track(path: &Path) -> Result<WavWriter> {
    config::private_write(path, &[])?;
    Ok(hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?)
}

fn write_until<W: std::io::Write + std::io::Seek>(
    writer: &mut hound::WavWriter<W>,
    mic: &mut Track,
    desktop: &mut Track,
    end: usize,
    mixed: bool,
    mut sources: Option<&mut SourceWriters>,
) -> Result<()> {
    while mic.cursor < end {
        let mic_value = mic.next();
        let desktop_value = desktop.next();
        if let Some(sources) = sources.as_mut() {
            sources
                .mic
                .write_sample((mic_value.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
            sources
                .desktop
                .write_sample((desktop_value.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
        }
        let value = mic_value + desktop_value;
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
    if output.is_some_and(Path::exists) {
        bail!("Meeting output already exists; choose a new output path to preserve prior results");
    }
    let samples = micdrop_audio::read_wav(input)?;
    let segments = micdrop_audio::diarize(&samples, models, speakers)?;
    let recognizer = Recognizer::load(controller::recognizer_options(config))?;
    let (text, transcript) = transcribe_chunks(
        &samples,
        &segments,
        |chunk| Ok(recognizer.transcribe(chunk)?.text),
        |value| match output {
            Some(path) => crate::output_json(value, Some(path)),
            None => Ok(()),
        },
    )?;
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

/// Commit each bounded decode before starting the next. Failure preserves all
/// completed chunks in the output checkpoint; original audio is never changed.
fn transcribe_chunks(
    samples: &[f32],
    segments: &[micdrop_audio::SpeakerSegment],
    mut recognize: impl FnMut(&[f32]) -> Result<String>,
    mut checkpoint: impl FnMut(&serde_json::Value) -> Result<()>,
) -> Result<(String, Vec<serde_json::Value>)> {
    let mut text = String::new();
    let mut transcript = Vec::new();
    for segment in segments {
        let start = ((segment.start_seconds as f64 * 16000.0) as usize).min(samples.len());
        let end = ((segment.end_seconds as f64 * 16000.0) as usize).min(samples.len());
        if start >= end {
            continue;
        }
        for (index, chunk) in samples[start..end].chunks(16000 * 30).enumerate() {
            let begin = (start + index * 16000 * 30) as f64 / 16000.0;
            let finish = begin + chunk.len() as f64 / 16000.0;
            let words = match recognize(chunk) {
                Ok(words) => words,
                Err(error) => {
                    checkpoint(
                        &serde_json::json!({"schema_version":1,"status":"interrupted",
                        "text":text,"segments":transcript,"summary":null,"error":format!("{error:#}")}),
                    )?;
                    return Err(error.context("Meeting transcription interrupted; completed chunks were checkpointed when --output was provided"));
                }
            };
            text.push_str(&format!(
                "[{begin:.2}–{finish:.2}] Speaker {}: {}\n",
                segment.speaker, words
            ));
            transcript.push(
                serde_json::json!({"id":format!("segment-{:06}",transcript.len()+1),
                "speaker":segment.speaker,"start_seconds":begin,"end_seconds":finish,"text":words}),
            );
            checkpoint(
                &serde_json::json!({"schema_version":1,"status":"transcribing",
                "text":text,"segments":transcript,"summary":null}),
            )?;
        }
    }
    Ok((text, transcript))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_second_chunk_preserves_first_chunk_evidence() -> Result<()> {
        let samples = vec![0.0; 16000 * 31];
        let segments = [micdrop_audio::SpeakerSegment {
            start_seconds: 0.0,
            end_seconds: 31.0,
            speaker: 1,
        }];
        let mut calls = 0;
        let mut saved = serde_json::Value::Null;
        let result = transcribe_chunks(
            &samples,
            &segments,
            |_| {
                calls += 1;
                if calls == 2 {
                    bail!("simulated decoder failure");
                }
                Ok("First part".into())
            },
            |value| {
                saved = value.clone();
                Ok(())
            },
        );
        assert!(result.is_err());
        assert_eq!(saved["status"], "interrupted");
        assert_eq!(saved["segments"][0]["text"], "First part");
        assert_eq!(saved["segments"][0]["end_seconds"], 30.0);
        assert_eq!(saved["segments"].as_array().unwrap().len(), 1);
        Ok(())
    }

    #[test]
    fn mixed_capture_retains_separate_aligned_sources() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("micdrop-tracks-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir)?;
        let mut mix = create_track(&dir.join("mix.wav"))?;
        let mut sources = SourceWriters {
            mic: create_track(&dir.join("mic.wav"))?,
            desktop: create_track(&dir.join("system.wav"))?,
        };
        let mut mic = Track::default();
        let mut desktop = Track::default();
        mic.push(2, &[0.25, 0.5])?;
        desktop.push(3, &[0.75])?;
        write_until(
            &mut mix,
            &mut mic,
            &mut desktop,
            3,
            true,
            Some(&mut sources),
        )?;
        mix.finalize()?;
        sources.mic.finalize()?;
        sources.desktop.finalize()?;
        let read = |name: &str| -> Result<Vec<i16>> {
            Ok(hound::WavReader::open(dir.join(name))?
                .samples()
                .collect::<std::result::Result<_, _>>()?)
        };
        assert_eq!(read("mic.wav")?, vec![8191, 16383, 0]);
        assert_eq!(read("system.wav")?, vec![0, 0, 24575]);
        assert_eq!(read("mix.wav")?, vec![4095, 8191, 12287]);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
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
