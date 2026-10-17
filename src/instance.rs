//! An OS-owned lock disappears on process exit, including a crash. Read-only
//! CLI commands do not acquire it and remain usable while dictation is running.
use anyhow::{Context, Result};
use std::{
    fs::{File, OpenOptions},
    path::Path,
};

pub struct InstanceGuard {
    _file: File,
}

impl InstanceGuard {
    pub fn acquire(data: &Path) -> Result<Self> {
        crate::config::private_dir(data)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .open(data.join("app.lock"))
            .context("Open app instance lock")?;
        file.try_lock().context(
            "MicDrop is already running for this data directory, or its app lock is unavailable",
        )?;
        Ok(Self { _file: file })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn second_instance_is_blocked_until_first_exits() -> Result<()> {
        let data = std::env::temp_dir().join(format!("micdrop-instance-{}", uuid::Uuid::new_v4()));
        let first = InstanceGuard::acquire(&data)?;
        assert!(InstanceGuard::acquire(&data).is_err());
        drop(first);
        let next = InstanceGuard::acquire(&data)?;
        drop(next);
        std::fs::remove_dir_all(data)?;
        Ok(())
    }
}
