use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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
    /// Legacy setting retained so existing config files continue to load.
    #[serde(skip_serializing)]
    pub openai_model: String,
    #[serde(skip_serializing)]
    pub cleanup_timeout_ms: u64,
    pub overlay_opacity: f64,
    pub max_recording_seconds: u64,
    pub retain_audio: bool,
    pub local_summary_url: String,
    pub local_summary_model: String,
}

// The stress bundle carries its own model and never shares the normal profile.
// Resolve resources relative to the executable so Finder moves are harmless.
pub fn stress_model() -> Option<&'static Path> {
    static MODEL: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    MODEL
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let path = exe.parent()?.parent()?.join("Resources/MicDropStress");
            path.is_dir().then_some(path)
        })
        .as_deref()
}

/// Resolve the model bundled inside a distributed app relative to the executable.
pub fn bundled_model() -> Option<&'static Path> {
    static MODEL: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    MODEL
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let path = exe.parent()?.parent()?.join("Resources/MicDropModel");
            path.is_dir().then_some(path)
        })
        .as_deref()
}

pub fn default_threads(model_dir: &Path) -> usize {
    if model_dir.join("parakeet.gguf").is_file() {
        8
    } else {
        4
    }
}

impl Default for Config {
    fn default() -> Self {
        let model_dir = stress_model()
            .or_else(bundled_model)
            .map(Path::to_owned)
            .unwrap_or_else(|| {
                data_dir().join("models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8")
            });
        Self {
            threads: default_threads(&model_dir),
            model_dir,
            backend: "parakeet".into(),
            language: None,
            microphone: None,
            whisper_mode: false,
            cleanup: "medium".into(),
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
    if stress_model().is_some() {
        return directories::BaseDirs::new()
            .map(|dirs| dirs.data_dir().join("MicDrop Stress"))
            .unwrap_or_else(|| PathBuf::from(".runtime-stress"));
    }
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
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let parent = parent.unwrap_or_else(|| Path::new("."));
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = parent.join(format!(
        ".{}.tmp-{}-{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config"),
        std::process::id(),
        stamp
    ));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&temporary)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error.into());
    }
    drop(file);
    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error.into());
    }
    #[cfg(unix)]
    if let Ok(directory) = std::fs::File::open(parent) {
        let _ = directory.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_runtime_bounds_and_unknown_keys() {
        let config = Config {
            threads: 0,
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

    #[test]
    fn legacy_remote_config_fields_are_accepted_but_unused() -> Result<()> {
        let root = std::env::temp_dir().join(format!("micdrop-config-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root)?;
        let path = root.join("config.toml");
        std::fs::write(
            &path,
            "cleanup = 'high'\nopenai_model = 'gpt-4.1-mini'\ncleanup_timeout_ms = 9000\n",
        )?;
        let config = Config::load(&path)?;
        assert_eq!(config.cleanup, "high");
        assert_eq!(config.openai_model, "gpt-4.1-mini");
        assert_eq!(config.cleanup_timeout_ms, 9000);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn malformed_config_is_reported_and_left_in_place() -> Result<()> {
        let root = std::env::temp_dir().join(format!("micdrop-config-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root)?;
        let path = root.join("config.toml");
        std::fs::write(&path, "backend = [malformed")?;
        assert!(Config::load(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path)?, "backend = [malformed");
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn private_write_replaces_existing_file_atomically_and_keeps_private_mode() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("micdrop-write-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root)?;
        let path = root.join("config.toml");
        private_write(&path, b"first")?;
        private_write(&path, b"second")?;
        assert_eq!(std::fs::read(&path)?, b"second");
        assert_eq!(
            std::fs::metadata(&path)?.permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(std::fs::read_dir(&root)?.count(), 1);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
