use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub model_dir: PathBuf,
    pub backend: String,
    pub language: Option<String>,
    pub threads: usize,
    pub microphone: Option<String>,
    pub whisper_mode: bool,
    pub cleanup: String,
    pub openai_model: String,
    pub cleanup_timeout_ms: u64,
    pub overlay_opacity: f64,
    pub max_recording_seconds: u64,
    pub retain_audio: bool,
    pub local_summary_url: String,
    pub local_summary_model: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            model_dir: data_dir().join("models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"),
            backend: "parakeet".into(),
            language: None,
            threads: 4,
            microphone: None,
            whisper_mode: false,
            cleanup: "light".into(),
            openai_model: "gpt-4.1-mini".into(),
            cleanup_timeout_ms: 1500,
            overlay_opacity: 0.92,
            max_recording_seconds: 900,
            retain_audio: false,
            local_summary_url: "http://127.0.0.1:11434".into(),
            local_summary_model: "qwen3:4b".into(),
        }
    }
}

pub fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("MICDROP_DATA_DIR") {
        return PathBuf::from(path);
    }
    directories::BaseDirs::new()
        .map(|dirs| dirs.data_dir().join("MicDrop"))
        .unwrap_or_else(|| PathBuf::from(".runtime"))
}

pub fn default_path() -> PathBuf {
    data_dir().join("config.toml")
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let value = if path.exists() {
            toml::from_str(&std::fs::read_to_string(path)?)
                .with_context(|| format!("Invalid configuration: {}", path.display()))?
        } else {
            Self::default()
        };
        Self::validate(&value)?;
        Ok(value)
    }

    pub fn validate(&self) -> Result<()> {
        if !["parakeet", "whisper"].contains(&self.backend.as_str()) {
            bail!("backend must be parakeet or whisper");
        }
        if !["none", "light", "medium", "high"].contains(&self.cleanup.as_str()) {
            bail!("cleanup must be none, light, medium, or high");
        }
        if !(1..=32).contains(&self.threads) {
            bail!("threads must be between 1 and 32");
        }
        if !self.overlay_opacity.is_finite() || !(0.2..=1.0).contains(&self.overlay_opacity) {
            bail!("overlay_opacity must be between 0.2 and 1.0");
        }
        if !(100..=30_000).contains(&self.cleanup_timeout_ms) {
            bail!("cleanup_timeout_ms must be between 100 and 30000");
        }
        if !(1..=14_400).contains(&self.max_recording_seconds) {
            bail!("max_recording_seconds must be between 1 and 14400");
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            private_dir(parent)?;
        }
        private_write(path, toml::to_string_pretty(self)?.as_bytes())
    }
}

pub fn private_dir(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() {
        return Ok(());
    }
    if path.exists() {
        if !path.is_dir() {
            bail!("{} is not a directory", path.display());
        }
        return Ok(());
    }
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    Ok(())
}

pub fn private_write(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_runtime_bounds_and_unknown_keys() {
        let config = Config {
            cleanup_timeout_ms: 0,
            ..Default::default()
        };
        assert!(config.validate().is_err());
        assert!(toml::from_str::<Config>("secret_key = 'never'").is_err());
    }

    #[test]
    #[cfg(unix)]
    fn config_does_not_change_existing_parent_permissions() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root =
            std::env::temp_dir().join(format!("micdrop-permissions-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root)?;
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755))?;
        Config::default().save(&root.join("config.toml"))?;
        assert_eq!(
            std::fs::metadata(&root)?.permissions().mode() & 0o777,
            0o755
        );
        assert_eq!(
            std::fs::metadata(root.join("config.toml"))?
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
