use crate::{Error, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, time::Duration};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VocabularyEntry {
    pub spoken: String,
    pub written: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub trigger: String,
    pub body: String,
}

/// Local-only dictionary and explicitly observed correction history.
pub struct Store {
    connection: Connection,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        // Create with private permissions before SQLite opens it. WAL files inherit
        // the database permissions. No API credentials belong in this database.
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .open(path)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
        Self::initialize(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::initialize(Connection::open_in_memory()?)
    }

    fn initialize(connection: Connection) -> Result<Self> {
        connection.busy_timeout(Duration::from_secs(2))?;
        connection.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS vocabulary (
               spoken TEXT PRIMARY KEY, written TEXT NOT NULL,
               source TEXT NOT NULL CHECK(source IN ('manual', 'learned')));
             CREATE TABLE IF NOT EXISTS snippets (
               trigger TEXT PRIMARY KEY, body TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS corrections (
               spoken TEXT NOT NULL, corrected TEXT NOT NULL, observations INTEGER NOT NULL,
               PRIMARY KEY(spoken, corrected));",
        )?;
        Ok(Self { connection })
    }

    pub fn set_vocabulary(&self, spoken: &str, written: &str) -> Result<()> {
        let spoken = normalized_key(spoken)?;
        validate_value(written)?;
        self.connection.execute(
            "INSERT INTO vocabulary(spoken,written,source) VALUES(?1,?2,'manual')
             ON CONFLICT(spoken) DO UPDATE SET written=excluded.written,source='manual'",
            params![spoken, written],
        )?;
        Ok(())
    }

    pub fn remove_vocabulary(&self, spoken: &str) -> Result<bool> {
        let spoken = normalized_key(spoken)?;
        let transaction = self.connection.unchecked_transaction()?;
        let removed = transaction.execute("DELETE FROM vocabulary WHERE spoken=?1", [&spoken])? > 0;
        // Forget is durable: stale correction evidence must not promote the
        // same mapping again immediately after the user removes it.
        transaction.execute("DELETE FROM corrections WHERE spoken=?1", [&spoken])?;
        transaction.commit()?;
        Ok(removed)
    }

    pub fn vocabulary(&self) -> Result<Vec<VocabularyEntry>> {
        let mut stmt = self
            .connection
            .prepare("SELECT spoken,written FROM vocabulary ORDER BY length(spoken) DESC,spoken")?;
        let rows = stmt.query_map([], |row| {
            Ok(VocabularyEntry {
                spoken: row.get(0)?,
                written: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn set_snippet(&self, trigger: &str, body: &str) -> Result<()> {
        let trigger = normalized_key(trigger)?;
        validate_value(body)?;
        self.connection.execute(
            "INSERT INTO snippets(trigger,body) VALUES(?1,?2)
             ON CONFLICT(trigger) DO UPDATE SET body=excluded.body",
            params![trigger, body],
        )?;
        Ok(())
    }

    pub fn remove_snippet(&self, trigger: &str) -> Result<bool> {
        Ok(self.connection.execute(
            "DELETE FROM snippets WHERE trigger=?1",
            [normalized_key(trigger)?],
        )? > 0)
    }

    pub fn snippets(&self) -> Result<Vec<Snippet>> {
        let mut stmt = self
            .connection
            .prepare("SELECT trigger,body FROM snippets ORDER BY trigger")?;
        let rows = stmt.query_map([], |row| {
            Ok(Snippet {
                trigger: row.get(0)?,
                body: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Call only for a user-confirmed spoken → written correction. Three matching
    /// observations promote a mapping; conflicting corrections reset the streak.
    /// Manual mappings always win. LLM revisions must never call this method.
    pub fn record_correction(&self, spoken: &str, corrected: &str) -> Result<bool> {
        let spoken = normalized_key(spoken)?;
        validate_value(corrected)?;
        if spoken == corrected {
            return Ok(false);
        }
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute(
            "DELETE FROM corrections WHERE spoken=?1 AND corrected<>?2",
            params![spoken, corrected],
        )?;
        transaction.execute(
            "INSERT INTO corrections(spoken,corrected,observations) VALUES(?1,?2,1)
             ON CONFLICT(spoken,corrected) DO UPDATE SET observations=observations+1",
            params![spoken, corrected],
        )?;
        let count: u32 = transaction.query_row(
            "SELECT observations FROM corrections WHERE spoken=?1 AND corrected=?2",
            params![spoken, corrected],
            |row| row.get(0),
        )?;
        let changed = if count >= 3 {
            transaction.execute(
                "INSERT INTO vocabulary(spoken,written,source) VALUES(?1,?2,'learned')
                 ON CONFLICT(spoken) DO UPDATE SET written=excluded.written WHERE vocabulary.source='learned' AND vocabulary.written<>excluded.written",
                params![spoken, corrected],
            )? > 0
        } else {
            false
        };
        transaction.commit()?;
        Ok(changed)
    }
}

fn normalized_key(value: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() || value.len() > 512 {
        return Err(Error::Invalid(
            "dictionary key must contain 1–512 bytes".into(),
        ));
    }
    Ok(value.to_lowercase())
}

fn validate_value(value: &str) -> Result<()> {
    if value.is_empty() || value.len() > 1_000_000 {
        return Err(Error::Invalid(
            "dictionary value must contain 1–1,000,000 bytes".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promotes_only_repeated_explicit_corrections_and_respects_manual_entries() {
        let store = Store::in_memory().unwrap();
        assert!(!store.record_correction("n cube", "Ncube").unwrap());
        assert!(!store.record_correction("n cube", "Ncube").unwrap());
        assert!(store.record_correction("n cube", "Ncube").unwrap());
        assert!(!store.record_correction("n cube", "Ncube").unwrap());
        assert_eq!(store.vocabulary().unwrap()[0].written, "Ncube");
        store.set_vocabulary("n cube", "NCube").unwrap();
        for _ in 0..4 {
            assert!(!store.record_correction("n cube", "Ncube").unwrap());
        }
        assert_eq!(store.vocabulary().unwrap()[0].written, "NCube");
    }

    #[test]
    fn conflicting_correction_resets_evidence() {
        let store = Store::in_memory().unwrap();
        store.record_correction("bee", "Bea").unwrap();
        store.record_correction("bee", "Bea").unwrap();
        store.record_correction("bee", "Beatrice").unwrap();
        assert!(!store.record_correction("bee", "Bea").unwrap());
        assert!(store.vocabulary().unwrap().is_empty());
    }

    #[test]
    fn snippets_round_trip_whitespace_and_quotes() {
        let store = Store::in_memory().unwrap();
        let body = "\nfn main() {\n\tprintln!(\"it's here\");\n}\n";
        store.set_snippet("Example", body).unwrap();
        assert_eq!(store.snippets().unwrap()[0].body, body);
        assert!(store.remove_snippet("EXAMPLE").unwrap());
    }

    #[test]
    fn forgetting_vocabulary_also_forgets_correction_evidence() {
        let store = Store::in_memory().unwrap();
        store.record_correction("bee", "Bea").unwrap();
        store.record_correction("bee", "Bea").unwrap();
        assert!(!store.remove_vocabulary("bee").unwrap());
        store.record_correction("bee", "Bea").unwrap();
        assert!(store.vocabulary().unwrap().is_empty());
    }
}
