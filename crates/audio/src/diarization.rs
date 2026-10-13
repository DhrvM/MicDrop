use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sherpa_onnx::{OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpeakerSegment {
    pub start_seconds: f32,
    pub end_seconds: f32,
    /// Anonymous, 1-based cluster label. This does not identify a real person.
    pub speaker: usize,
}

/// Local neural segmentation + speaker embeddings + clustering. Run once after
/// a meeting; returning speaker labels does not imply named-speaker recognition.
pub fn diarize(
    samples: &[f32],
    models_dir: impl AsRef<Path>,
    num_speakers: Option<usize>,
) -> Result<Vec<SpeakerSegment>> {
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    if samples.iter().any(|x| !x.is_finite()) {
        bail!("Meeting audio contains non-finite values");
    }
    if samples.len() > i32::MAX as usize {
        bail!("Meeting audio exceeds the diarizer's maximum sample count");
    }
    if matches!(num_speakers, Some(0)) || num_speakers.is_some_and(|n| n > 100) {
        bail!("Speaker count must be 1–100, or omitted for automatic estimation");
    }
    let directory = models_dir.as_ref();
    let segmentation = directory.join("sherpa-onnx-pyannote-segmentation-3-0/model.onnx");
    let embedding = directory.join("embedding.onnx");
    for path in [&segmentation, &embedding] {
        if !path.is_file() {
            bail!(
                "Missing diarization model {}. Run scripts/download-diarization-models.sh",
                path.display()
            );
        }
    }
    let mut config = OfflineSpeakerDiarizationConfig::default();
    config.segmentation.pyannote.model = Some(
        segmentation
            .to_str()
            .context("Model path must be UTF-8")?
            .into(),
    );
    config.segmentation.num_threads = 4;
    config.embedding.model = Some(
        embedding
            .to_str()
            .context("Model path must be UTF-8")?
            .into(),
    );
    config.embedding.num_threads = 4;
    config.clustering.num_clusters = num_speakers.map_or(-1, |n| n as i32);
    let diarizer = OfflineSpeakerDiarization::create(&config)
        .context("Cannot load local speaker diarization models")?;
    if diarizer.sample_rate() != crate::SAMPLE_RATE as i32 {
        bail!("Diarization model expects a different sample rate");
    }
    let result = diarizer
        .process(samples)
        .context("Local speaker diarization failed")?;
    let duration = samples.len() as f32 / crate::SAMPLE_RATE as f32;
    let mut labels = std::collections::HashMap::new();
    Ok(result
        .sort_by_start_time()
        .into_iter()
        .filter_map(|segment| {
            if !segment.start.is_finite() || !segment.end.is_finite() || segment.speaker < 0 {
                return None;
            }
            let start_seconds = segment.start.clamp(0.0, duration);
            let end_seconds = segment.end.clamp(start_seconds, duration);
            (end_seconds > start_seconds).then_some(SpeakerSegment {
                start_seconds,
                end_seconds,
                speaker: {
                    let next = labels.len() + 1;
                    *labels.entry(segment.speaker).or_insert(next)
                },
            })
        })
        .collect())
}
