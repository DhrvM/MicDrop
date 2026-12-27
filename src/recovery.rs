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
    #[serde(default = "schema_version")]
    pub schema_version: u32,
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
    #[serde(default)]
    pub delivery: Option<DeliveryAttempt>,
    #[serde(default)]
    pub used_llm: bool,
    #[serde(default)]
    pub cleanup_fallback: Option<String>,
}

fn schema_version() -> u32 {
    2
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryState {
    Intent,
    NotAttempted,
    Verified,
    AttemptedUnverified,
    PartialOrAmbiguous,
    CopyRequired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliveryAttempt {
    pub id: String,
    pub method: String,
    pub state: DeliveryState,
    pub started_at: String,
    pub message: Option<String>,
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
            && self.schema_version <= schema_version()
            && self.delivery.as_ref().is_none_or(|attempt| {
                matches!(
                    attempt.state,
                    DeliveryState::NotAttempted | DeliveryState::CopyRequired
                )
            })
    }

    pub fn begin_delivery(&mut self, text: &str, method: &str) {
        self.final_text = text.to_owned();
        self.auto_retry_allowed = false;
        self.delivery = Some(DeliveryAttempt {
            id: uuid::Uuid::new_v4().to_string(),
            method: method.to_owned(),
            state: DeliveryState::Intent,
            started_at: chrono::Utc::now().to_rfc3339(),
            message: None,
        });
    }

    pub fn finish_delivery(&mut self, receipt: &micdrop_platform::DeliveryReceipt) {
        use micdrop_platform::{DeliveryMethod, DeliveryOutcome};
        let state = match receipt.outcome {
            DeliveryOutcome::NotAttempted => DeliveryState::NotAttempted,
            DeliveryOutcome::Verified => DeliveryState::Verified,
            DeliveryOutcome::AttemptedUnverified => DeliveryState::AttemptedUnverified,
            DeliveryOutcome::PartialOrAmbiguous => DeliveryState::PartialOrAmbiguous,
            DeliveryOutcome::CopyRequired => DeliveryState::CopyRequired,
        };
        self.auto_retry_allowed = receipt.safe_to_retry();
        if let Some(attempt) = &mut self.delivery {
            attempt.state = state;
            attempt.method = match receipt.method {
                DeliveryMethod::None => "none",
                DeliveryMethod::Accessibility => "accessibility",
                DeliveryMethod::UnicodeEvents => "unicode_events",
                DeliveryMethod::Paste => "paste",
            }
            .to_owned();
            attempt.message = receipt.message.clone();
        }
    }
}

pub fn save_record(root: &Path, record: &Record) -> Result<()> {
    uuid::Uuid::parse_str(&record.id).context("Recovery ID must be a UUID")?;
    let dir = root.join(&record.id);
    private_write(
        &dir.join("record.json"),
        &serde_json::to_vec_pretty(record)?,
    )
}

fn default_auto_retry_allowed() -> bool {
    true
}

pub fn mark_recovered(root: &Path, id: &str, text: &str, retain_audio: bool) -> Result<()> {
    uuid::Uuid::parse_str(id).context("Recovery ID must be a UUID")?;
    let dir = root.join(id);
    let path = dir.join("record.json");
    let mut record: Record = serde_json::from_slice(&std::fs::read(&path)?)?;
    if record.id != id {
        bail!("Recovery metadata does not match its directory");
    }
    record.status = "recovered".into();
    record.auto_retry_allowed = false;
    record.final_text = text.into();
    record.error = None;
    save_record(root, &record)?;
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
    if record.id != id {
        bail!("Recovery metadata does not match its directory");
    }
    record.auto_retry_allowed = false;
    save_record(root, &record)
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
                schema_version: schema_version(),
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
                delivery: None,
                used_llm: false,
                cleanup_fallback: None,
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
        private_write(
            &self.dir.join("record.json"),
            &serde_json::to_vec_pretty(&self.record)?,
        )
    }

    pub fn fail(&mut self, message: impl Into<String>) -> Result<()> {
        self.stop()?;
        self.record.status = "failed".into();
        self.record.error = Some(message.into());
        self.persist()
    }

    pub fn disable_auto_retry(&mut self) -> Result<()> {
        self.record.auto_retry_allowed = false;
        if self.record.delivery.is_none() {
            let text = self.record.final_text.clone();
            self.record.begin_delivery(&text, "live_accessibility");
        }
        self.persist()
    }

    pub fn enable_auto_retry(&mut self) -> Result<()> {
        self.record.auto_retry_allowed = true;
        // Called only after a verified rollback or before any native write.
        self.record.delivery = None;
        self.persist()
    }

    pub fn complete(&mut self, text: &str, retain_audio: bool) -> Result<()> {
        self.stop()?;
        self.record.status = "completed".into();
        self.record.auto_retry_allowed = false;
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
        let entry = item?;
        let id = entry.file_name().to_string_lossy().into_owned();
        if uuid::Uuid::parse_str(&id).is_err() || !entry.file_type()?.is_dir() {
            continue;
        }
        let path = entry.path().join("record.json");
        let parsed = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok());
        if let Some(record) = parsed.filter(|record| record.id == id) {
            records.push(record);
        } else {
            // Keep damaged history discoverable, but never infer that insertion
            // did not occur. Explicit retranscription/copy can salvage its WAV.
            records.push(Record {
                schema_version: schema_version(), id, created_at: String::new(),
                status: "failed".into(), raw_text: String::new(), final_text: String::new(),
                error: Some("Recovery metadata is unreadable. Retained audio may be retranscribed for Copy; automatic insertion is disabled.".into()),
                audio_seconds: 0.0, stt_ms: 0, cleanup_ms: 0, first_preview_ms: None,
                stop_to_insert_ms: None, auto_retry_allowed: false, delivery: None,
                used_llm: false, cleanup_fallback: None,
            });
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
    fn abrupt_exit_preserves_audio_and_blocks_replay_after_live_intent() -> Result<()> {
        const CHILD: &str = "MICDROP_CRASH_TEST_DIR";
        if let Some(dir) = std::env::var_os(CHILD) {
            let mut journal = Journal::create(Path::new(&dir))?;
            journal.append_audio(&vec![0.1; 16_000])?;
            journal.record.final_text = "draft before interruption".into();
            journal.disable_auto_retry()?;
            // Skip Drop and WAV finalization, just like an abrupt termination.
            std::process::exit(73);
        }
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let status = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "recovery::tests::abrupt_exit_preserves_audio_and_blocks_replay_after_live_intent",
            ])
            .env(CHILD, &root)
            .status()?;
        assert_eq!(status.code(), Some(73));
        let rows = list(&root)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].final_text, "draft before interruption");
        assert!(!rows[0].needs_retry());
        assert_eq!(
            micdrop_audio::read_wav(audio_path(&root, &rows[0].id)?)?.len(),
            16_000
        );
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn mismatched_metadata_cannot_retire_another_record() -> Result<()> {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut first = Journal::create(&root)?;
        let mut second = Journal::create(&root)?;
        first.stop()?;
        second.append_audio(&[0.1; 1600])?;
        second.fail("interrupted")?;
        std::fs::copy(
            second.dir.join("record.json"),
            first.dir.join("record.json"),
        )?;
        assert!(disable_auto_retry(&root, &first.record.id).is_err());
        assert!(mark_recovered(&root, &first.record.id, "wrong", false).is_err());
        assert!(list(&root)?
            .iter()
            .any(|row| row.id == second.record.id && row.needs_retry()));
        assert!(first.dir.join("audio.wav").is_file());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn damaged_metadata_keeps_audio_discoverable_without_enabling_insertion() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("micdrop-recovery-{}", uuid::Uuid::new_v4()));
        let mut journal = Journal::create(&dir)?;
        journal.append_audio(&[0.1; 1600])?;
        journal.stop()?;
        std::fs::write(dir.join(&journal.record.id).join("record.json"), b"{broken")?;
        let records = list(&dir)?;
        assert_eq!(records.len(), 1);
        assert!(!records[0].needs_retry());
        assert!(records[0].error.as_ref().unwrap().contains("unreadable"));
        assert!(audio_path(&dir, &records[0].id)?.is_file());
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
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
