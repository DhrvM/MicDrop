//! Replay WAVs at a simulated 20 ms cadence. No microphone or editor access.
//! Pass --paced before MODEL_DIR for wall-clock incremental replay only.
//! cargo run -p micdrop-audio --release --example live_replay -- MODEL_DIR WAV...
use anyhow::{ensure, Result};
use micdrop_audio::{
    read_wav, streaming::LiveStream, Recognizer, RecognizerOptions, Segmenter, VadConfig,
};
use std::time::{Duration, Instant};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let first = args.next().expect("model directory");
    let paced = first == "--paced";
    let model_dir = if paced {
        args.next().expect("model directory")
    } else {
        first
    }
    .into();
    let rec = Recognizer::load(RecognizerOptions {
        model_dir,
        threads: 8,
        ..Default::default()
    })?;
    ensure!(rec.device().starts_with("MTL"));
    let decode = |pcm: &[f32]| rec.transcribe(pcm);
    for path in args {
        let audio = read_wav(&path)?;
        let name = std::path::Path::new(&path)
            .file_stem()
            .unwrap()
            .to_string_lossy();
        for incremental in [false, true] {
            if paced && !incremental {
                continue;
            }
            let clock = Instant::now();
            let mut vad = Segmenter::new(VadConfig::default());
            let mut stream = LiveStream::default();
            let (mut last, mut busy, mut now) = (0, 0, 0);
            let mut prefix = String::new();
            let mut changes = Vec::new();
            let mut hits = 0;
            let mut windows = 0;
            let mut calls = 0;
            let mut endpoints = 0;
            for chunk in audio.chunks(320).chain(std::iter::once(&[][..])) {
                now += if chunk.is_empty() { 0 } else { 20 };
                if paced {
                    std::thread::sleep(Duration::from_millis(now).saturating_sub(clock.elapsed()));
                }
                let finals = if chunk.is_empty() {
                    vad.flush().into_iter().collect()
                } else {
                    vad.push(chunk)
                };
                for u in finals {
                    let start = Instant::now();
                    let mut reused = true;
                    let result =
                        std::mem::take(&mut stream)
                            .finish()
                            .finalize(&u.samples, |pcm| {
                                reused = false;
                                decode(pcm)
                            })?;
                    let elapsed = start.elapsed().as_millis() as u64;
                    busy = busy.max(now) + elapsed;
                    hits += usize::from(reused);
                    endpoints += 1;
                    prefix = format!("{} {}", prefix, result.text).trim().to_owned();
                    changes.push((busy, prefix.clone()));
                }
                if chunk.is_empty() || now < busy {
                    continue;
                }
                let start = Instant::now();
                let mut draft = None;
                if incremental {
                    if let Some((pcm, pause)) = vad.preview_frames() {
                        if stream.due(Duration::from_millis(now - last), pause) {
                            stream.enqueue(pcm, |state, delta| {
                                draft = Some(state.preview(&delta, pause, |s| {
                                    calls += 1;
                                    windows += usize::from(s.len() < pcm.len());
                                    decode(s)
                                }));
                                true
                            });
                        }
                    }
                } else if now - last >= 700 {
                    draft = vad.preview().map(|s| {
                        calls += 1;
                        decode(&s)
                    });
                }
                if let Some(d) = draft {
                    let d = d?;
                    last = now;
                    busy = now + start.elapsed().as_millis() as u64;
                    changes.push((busy, format!("{} {}", prefix, d.text).trim().to_owned()));
                }
            }
            let release_ms = if paced {
                clock.elapsed().as_millis().saturating_sub(now as u128) as u64
            } else {
                busy.saturating_sub(now)
            };
            println!(
                "{}",
                serde_json::json!({"id":name,"incremental":incremental,"changes":changes,"final":prefix,"release_ms":release_ms,"hits":hits,"endpoints":endpoints,"calls":calls,"windows":windows})
            );
        }
    }
    Ok(())
}
