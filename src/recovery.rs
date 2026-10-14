use crate::config::{private_dir, private_write};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::BufWriter,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub created_at: String,
    pub status: String,
    pub raw_text: String,
    pub final_text: String,
    pub error: Option<String>,
    pub audio_seconds: f64,
    pub stt_ms: u64,
    pub cleanup_ms: u64,
    #[serde(default)]
    pub first_preview_ms: Option<u64>,
    #[serde(default)]
    pub stop_to_insert_ms: Option<u64>,
    /// A live AX draft may still be present after a guarded write failed. Such a
    /// record remains available for copying but must never retry into a field.
    #[serde(default = "default_auto_retry_allowed")]
    pub auto_retry_allowed: bool,
}

pub struct Journal {
    pub record: Record,
    dir: PathBuf,
    writer: Option<hound::WavWriter<BufWriter<File>>>,
    samples_since_flush: usize,
}

impl Record {
    pub fn needs_retry(&self) -> bool {
        matches!(self.status.as_str(), "recording" | "processing" | "failed")
            && self.audio_seconds > 0.0
            && self.auto_retry_allowed
    }
}

fn default_auto_retry_allowed() -> bool {
    true
}

pub fn mark_recovered(root: &Path, id: &str, text: &str, retain_audio: bool) -> Result<()> {
    uuid::Uuid::parse_str(id).context("Recovery ID must be a UUID")?;
    let dir = root.join(id);
    let path = dir.join("record.json");
    let mut record: Record = serde_json::from_slice(&std::fs::read(&path)?)?;
    record.status = "recovered".into();
    record.final_text = text.into();
    record.error = None;
    let temp = dir.join("record.json.tmp");
    private_write(&temp, &serde_json::to_vec_pretty(&record)?)?;
    std::fs::rename(temp, path)?;
    let audio = dir.join("audio.wav");
    if !retain_audio && audio.is_file() {
        std::fs::remove_file(audio)?;
    }
    Ok(())
}

/// Retire a source record before a retry can write into a live AX field. The new
/// retry journal owns subsequent recovery so a stale source cannot duplicate it.
pub fn disable_auto_retry(root: &Path, id: &str) -> Result<()> {
    uuid::Uuid::parse_str(id).context("Recovery ID must be a UUID")?;
    let path = root.join(id).join("record.json");
    let mut record: Record = serde_json::from_slice(&std::fs::read(&path)?)?;
    record.auto_retry_allowed = false;
    let temp = path.with_extension("json.tmp");
    private_write(&temp, &serde_json::to_vec_pretty(&record)?)?;
    std::fs::rename(temp, path)?;
    Ok(())
}

impl Journal {
    pub fn create(root: &Path) -> Result<Self> {
        let id = uuid::Uuid::new_v4().to_string();
        let dir = root.join(&id);
        private_dir(root)?;
        private_dir(&dir)?;
        let file = dir.join("audio.wav");
        private_write(&file, &[])?;
        let writer = hound::WavWriter::create(
            file,
            hound::WavSpec {
                channels: 1,
                sample_rate: 16_000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        let journal = Self {
            record: Record {
                id,
                created_at: chrono::Utc::now().to_rfc3339(),
                status: "recording".into(),
                raw_text: String::new(),
                final_text: String::new(),
                error: None,
                audio_seconds: 0.0,
                stt_ms: 0,
                cleanup_ms: 0,
                first_preview_ms: None,
                stop_to_insert_ms: None,
                auto_retry_allowed: true,
            },
            dir,
            writer: Some(writer),
            samples_since_flush: 0,
        };
        journal.persist()?;
        Ok(journal)
    }

    pub fn append_audio(&mut self, samples: &[f32]) -> Result<()> {
        let writer = self
            .writer
            .as_mut()
            .context("Recording has already stopped")?;
        for &sample in samples {
            writer.write_sample((sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
        }
        self.record.audio_seconds += samples.len() as f64 / 16_000.0;
        self.samples_since_flush += samples.len();
        if self.samples_since_flush >= 16_000 {
            writer.flush()?;
            self.persist()?;
            self.samples_since_flush = 0;
        }
        Ok(())
    }

    pub fn stop(&mut self) -> Result<()> {
        if let Some(writer) = self.writer.take() {
            writer.finalize()?;
        }
        self.record.status = "processing".into();
        self.persist()
    }

    pub fn persist(&self) -> Result<()> {
        let temp = self.dir.join("record.json.tmp");
        private_write(&temp, &serde_json::to_vec_pretty(&self.record)?)?;
        std::fs::rename(temp, self.dir.join("record.json"))?;
        Ok(())
    }

    pub fn fail(&mut self, message: impl Into<String>) -> Result<()> {
        self.stop()?;
        self.record.status = "failed".into();
        self.record.error = Some(message.into());
        self.persist()
    }

    pub fn disable_auto_retry(&mut self) -> Result<()> {
        self.record.auto_retry_allowed = false;
        self.persist()
    }

    pub fn enable_auto_retry(&mut self) -> Result<()> {
        self.record.auto_retry_allowed = true;
        self.persist()
    }

    pub fn complete(&mut self, text: &str, retain_audio: bool) -> Result<()> {
        self.stop()?;
        self.record.status = "completed".into();
        self.record.final_text = text.into();
        self.persist()?;
        if !retain_audio {
            std::fs::remove_file(self.dir.join("audio.wav"))?;
        }
        Ok(())
    }
}

pub fn list(root: &Path) -> Result<Vec<Record>> {
    if !root.exists() {
        return Ok(vec![]);
    }
    let mut records = Vec::new();
    for item in std::fs::read_dir(root)? {
        let path = item?.path().join("record.json");
        if path.exists() {
            let bytes = std::fs::read(path)?;
            if let Ok(record) = serde_json::from_slice::<Record>(&bytes) {
                records.push(record);
            }
        }
    }
    records.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(records)
}

pub fn audio_path(root: &Path, id: &str) -> Result<PathBuf> {
    if uuid::Uuid::parse_str(id).is_err() {
        bail!("Recovery ID must be a UUID");
    }
    let path = root.join(id).join("audio.wav");
    if !path.is_file() {
        bail!("No retained audio for {id}");
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_audio_round_trips_and_completion_purges_it() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("micdrop-test-{}", uuid::Uuid::new_v4()));
        let mut journal = Journal::create(&dir)?;
        journal.append_audio(&vec![0.125; 32_000])?;
        journal.fail("simulated engine failure")?;
        let wav = audio_path(&dir, &journal.record.id)?;
        assert_eq!(hound::WavReader::open(wav)?.duration(), 32_000);
        assert_eq!(list(&dir)?[0].status, "failed");
        assert!(list(&dir)?[0].needs_retry());
        journal.disable_auto_retry()?;
        let stored = list(&dir)?;
        assert!(!stored[0].auto_retry_allowed);
        assert!(!stored[0].needs_retry());
        let mut legacy = serde_json::to_value(&stored[0])?;
        legacy
            .as_object_mut()
            .expect("record serializes as an object")
            .remove("auto_retry_allowed");
        let legacy: Record = serde_json::from_value(legacy)?;
        assert!(legacy.auto_retry_allowed);
        mark_recovered(&dir, &journal.record.id, "Recovered", true)?;
        assert!(!list(&dir)?[0].needs_retry());
        journal.complete("Recovered", false)?;
        assert!(audio_path(&dir, &journal.record.id).is_err());
        assert!(audio_path(&dir, "../escape").is_err());
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
