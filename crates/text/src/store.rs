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
               PRIMARY KEY(spoken, corrected));
             CREATE TABLE IF NOT EXISTS spoken_corrections (
               spoken TEXT PRIMARY KEY, corrected TEXT NOT NULL, observations INTEGER NOT NULL);",
        )?;
        Ok(Self { connection })
    }

    pub fn set_vocabulary(&self, spoken: &str, written: &str) -> Result<()> {
        let spoken = normalized_key(spoken)?;
        validate_value(written)?;
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute(
            "INSERT INTO vocabulary(spoken,written,source) VALUES(?1,?2,'manual')
             ON CONFLICT(spoken) DO UPDATE SET written=excluded.written,source='manual'",
            params![spoken, written],
        )?;
        transaction.execute("DELETE FROM spoken_corrections WHERE spoken=?1", [&spoken])?;
        transaction.commit()?;
        Ok(())
    }

    pub fn remove_vocabulary(&self, spoken: &str) -> Result<bool> {
        let spoken = normalized_key(spoken)?;
        let transaction = self.connection.unchecked_transaction()?;
        let removed = transaction.execute("DELETE FROM vocabulary WHERE spoken=?1", [&spoken])? > 0;
        // Forget is durable: stale correction evidence must not promote the
        // same mapping again immediately after the user removes it.
        transaction.execute("DELETE FROM corrections WHERE spoken=?1", [&spoken])?;
        transaction.execute("DELETE FROM spoken_corrections WHERE spoken=?1", [&spoken])?;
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

    /// Record local user-confirmed spoken replacement evidence. Evidence stays
    /// separate from vocabulary until explicitly reviewed after three matches.
    pub fn observe_spoken_correction(&self, spoken: &str, corrected: &str) -> Result<()> {
        self.observe_replacement(spoken, corrected, false)
            .map(|_| ())
    }

    /// Called once per explicit replacement after verified delivery. Only
    /// spelling-like changes graduate automatically. Semantic substitutions
    /// remain suggestions, using the same conflict and deletion semantics.
    pub fn learn_verified_replacement(&self, spoken: &str, corrected: &str) -> Result<bool> {
        self.observe_replacement(spoken, corrected, spelling_change(spoken, corrected))
    }

    fn observe_replacement(&self, spoken: &str, corrected: &str, automatic: bool) -> Result<bool> {
        let spoken = normalized_key(spoken)?;
        validate_value(corrected)?;
        if same_text(&spoken, corrected) {
            self.connection
                .execute("DELETE FROM spoken_corrections WHERE spoken=?1", [&spoken])?;
            return Ok(false);
        }
        let transaction = self.connection.unchecked_transaction()?;
        // An existing mapping always wins; do not accumulate evidence that could
        // later compete with a manual or learned vocabulary entry.
        let already_mapped: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM vocabulary WHERE spoken=?1)",
            [&spoken],
            |row| row.get(0),
        )?;
        if !already_mapped {
            transaction.execute(
                "INSERT INTO spoken_corrections(spoken,corrected,observations) VALUES(?1,?2,1)
                 ON CONFLICT(spoken) DO UPDATE SET
                   corrected=excluded.corrected,
                   observations=CASE WHEN spoken_corrections.corrected=excluded.corrected
                                     THEN spoken_corrections.observations+1 ELSE 1 END",
                params![spoken, corrected],
            )?;
        }
        let learned = if automatic && !already_mapped {
            transaction.execute(
                "INSERT INTO vocabulary(spoken,written,source)
                 SELECT spoken,corrected,'learned' FROM spoken_corrections
                 WHERE spoken=?1 AND corrected=?2 AND observations>=3",
                params![spoken, corrected],
            )? > 0
        } else {
            false
        };
        if learned {
            transaction.execute("DELETE FROM spoken_corrections WHERE spoken=?1", [&spoken])?;
        }
        transaction.commit()?;
        Ok(learned)
    }

    /// Return only reviewable voice suggestions. These entries never enter the
    /// active vocabulary or affect hotwords before the user accepts them.
    pub fn suggestions(&self) -> Result<Vec<VocabularyEntry>> {
        let mut stmt = self.connection.prepare(
            "SELECT evidence.spoken,evidence.corrected FROM spoken_corrections AS evidence
             WHERE evidence.observations>=3
               AND NOT EXISTS (SELECT 1 FROM vocabulary WHERE vocabulary.spoken=evidence.spoken)
             ORDER BY length(evidence.spoken) DESC,evidence.spoken",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(VocabularyEntry {
                spoken: row.get(0)?,
                written: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Accept or dismiss an eligible suggestion only if its evidence still
    /// matches and no vocabulary entry has appeared since it was displayed.
    pub fn review_suggestion(&self, spoken: &str, corrected: &str, accept: bool) -> Result<bool> {
        let spoken = normalized_key(spoken)?;
        validate_value(corrected)?;
        if same_text(&spoken, corrected) {
            return Ok(false);
        }
        let transaction = self.connection.unchecked_transaction()?;
        let changed = if accept {
            let inserted = transaction.execute(
                "INSERT INTO vocabulary(spoken,written,source)
                 SELECT evidence.spoken,evidence.corrected,'manual'
                 FROM spoken_corrections AS evidence
                 WHERE evidence.spoken=?1 AND evidence.corrected=?2 AND evidence.observations>=3
                   AND NOT EXISTS (SELECT 1 FROM vocabulary WHERE vocabulary.spoken=evidence.spoken)",
                params![spoken, corrected],
            )? > 0;
            if inserted {
                transaction.execute("DELETE FROM spoken_corrections WHERE spoken=?1", [&spoken])?;
            }
            inserted
        } else {
            transaction.execute(
                "DELETE FROM spoken_corrections
                 WHERE spoken=?1 AND corrected=?2 AND observations>=3
                   AND NOT EXISTS (SELECT 1 FROM vocabulary WHERE vocabulary.spoken=spoken_corrections.spoken)",
                params![spoken, corrected],
            )? > 0
        };
        transaction.commit()?;
        Ok(changed)
    }
}

fn spelling_change(spoken: &str, corrected: &str) -> bool {
    // Compare compact spellings so "n cube" and "NCube" are equivalent.
    // Bound both the comparison cost and the size of any learned entry.
    let compact = |s: &str| -> Option<Vec<char>> {
        if s.len() > 96
            || s.split_whitespace().count() > 3
            || !s
                .chars()
                .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’'))
        {
            return None;
        }
        Some(
            s.chars()
                .filter(|c| c.is_alphabetic())
                .flat_map(char::to_lowercase)
                .collect(),
        )
    };
    let (Some(a), Some(b)) = (compact(spoken), compact(corrected)) else {
        return false;
    };
    if a == b {
        return a.len() >= 2;
    }
    if a.len().min(b.len()) < 3 || a.first() != b.first() {
        return false;
    }
    // A near spelling is stronger evidence than a different person or date.
    let limit = if a.len().min(b.len()) >= 6 { 2 } else { 1 };
    if a.len().abs_diff(b.len()) > limit {
        return false;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(x != y))
                .min(above + 1)
                .min(row[j] + 1);
            diagonal = above;
        }
    }
    row[b.len()] <= limit
}

fn same_text(left: &str, right: &str) -> bool {
    left == right.trim()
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

    #[test]
    fn spoken_evidence_requires_three_matches_and_explicit_review() {
        let store = Store::in_memory().unwrap();
        for _ in 0..2 {
            store.observe_spoken_correction("N cube", "Ncube").unwrap();
            assert!(store.suggestions().unwrap().is_empty());
            assert!(store.vocabulary().unwrap().is_empty());
        }
        store.observe_spoken_correction("N cube", "Ncube").unwrap();
        assert_eq!(
            store.suggestions().unwrap(),
            vec![VocabularyEntry {
                spoken: "n cube".into(),
                written: "Ncube".into()
            }]
        );
        assert!(store.vocabulary().unwrap().is_empty());
        assert!(store.review_suggestion("N cube", "Ncube", true).unwrap());
        assert_eq!(store.vocabulary().unwrap()[0].written, "Ncube");
        assert!(store.suggestions().unwrap().is_empty());
    }

    #[test]
    fn spoken_evidence_persists_across_local_reopen_and_ignores_legacy_cli_rows() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("micdrop-store-{nonce}.sqlite"));
        {
            let store = Store::open(&path).unwrap();
            store.observe_spoken_correction("API", "API").unwrap();
            store.observe_spoken_correction("api", "API").unwrap();
            // CLI correction history remains separate and never becomes a voice suggestion.
            for _ in 0..3 {
                store.record_correction("legacy", "Legacy").unwrap();
            }
        }
        {
            let store = Store::open(&path).unwrap();
            assert!(store.suggestions().unwrap().is_empty());
            store.observe_spoken_correction("api", "API").unwrap();
            assert_eq!(store.suggestions().unwrap()[0].written, "API");
            assert_eq!(store.vocabulary().unwrap()[0].written, "Legacy");
        }
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn spoken_conflicts_reset_streak_and_case_only_changes_are_suggested() {
        let store = Store::in_memory().unwrap();
        store.observe_spoken_correction("sam", "Sam").unwrap();
        store.observe_spoken_correction("sam", "Sam").unwrap();
        store.observe_spoken_correction("sam", "Samuel").unwrap();
        assert!(store.suggestions().unwrap().is_empty());
        store.observe_spoken_correction("sam", "Sam").unwrap();
        assert!(store.suggestions().unwrap().is_empty());
        store.observe_spoken_correction("sam", "Sam").unwrap();
        assert!(store.suggestions().unwrap().is_empty());
        store.observe_spoken_correction("sam", "Sam").unwrap();
        assert_eq!(store.suggestions().unwrap()[0].written, "Sam");

        store
            .observe_spoken_correction("literal", "Literal")
            .unwrap();
        store
            .observe_spoken_correction("literal", "literal")
            .unwrap();
        store
            .observe_spoken_correction("literal", "Literal")
            .unwrap();
        assert!(!store
            .suggestions()
            .unwrap()
            .iter()
            .any(|entry| entry.spoken == "literal"));
        store.observe_spoken_correction("café", "Café").unwrap();
        store.observe_spoken_correction("café", "Café").unwrap();
        store.observe_spoken_correction("café", "Café").unwrap();
        assert!(store
            .suggestions()
            .unwrap()
            .iter()
            .any(|entry| entry.spoken == "café" && entry.written == "Café"));
    }

    #[test]
    fn spoken_review_rejects_stale_or_mismatched_values_and_can_dismiss() {
        let store = Store::in_memory().unwrap();
        for _ in 0..3 {
            store.observe_spoken_correction("bee", "Bea").unwrap();
        }
        assert!(!store.review_suggestion("bee", "wrong", true).unwrap());
        assert!(store.review_suggestion("bee", "Bea", true).unwrap());
        assert!(!store.review_suggestion("bee", "Bea", true).unwrap());

        for _ in 0..3 {
            store.observe_spoken_correction("cee", "See").unwrap();
        }
        assert!(store.review_suggestion("cee", "See", false).unwrap());
        assert!(store.suggestions().unwrap().is_empty());
    }

    #[test]
    fn manual_vocabulary_precedes_and_clears_spoken_evidence() {
        let store = Store::in_memory().unwrap();
        for _ in 0..2 {
            store.observe_spoken_correction("bee", "Bea").unwrap();
        }
        store.set_vocabulary("bee", "Bee").unwrap();
        store.observe_spoken_correction("bee", "Bea").unwrap();
        assert!(store.suggestions().unwrap().is_empty());
        assert_eq!(store.vocabulary().unwrap()[0].written, "Bee");
        assert!(!store.review_suggestion("bee", "Bea", true).unwrap());

        assert!(store.remove_vocabulary("bee").unwrap());
        assert!(store.suggestions().unwrap().is_empty());
        for _ in 0..3 {
            store.observe_spoken_correction("bee", "Bea").unwrap();
        }
        assert_eq!(store.suggestions().unwrap()[0].written, "Bea");
    }

    #[test]
    fn old_database_opens_without_losing_manual_or_cli_data() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("micdrop-store-legacy-{nonce}.sqlite"));
        {
            let connection = Connection::open(&path).unwrap();
            connection.execute_batch(
                "CREATE TABLE vocabulary (spoken TEXT PRIMARY KEY, written TEXT NOT NULL, source TEXT NOT NULL);
                 CREATE TABLE snippets (trigger TEXT PRIMARY KEY, body TEXT NOT NULL);
                 CREATE TABLE corrections (spoken TEXT NOT NULL, corrected TEXT NOT NULL, observations INTEGER NOT NULL, PRIMARY KEY(spoken, corrected));
                 INSERT INTO vocabulary VALUES('n cube','Ncube','manual');
                 INSERT INTO corrections VALUES('bee','Bea',2);",
            ).unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.vocabulary().unwrap()[0].written, "Ncube");
        assert!(store.suggestions().unwrap().is_empty());
        assert!(store.record_correction("bee", "Bea").unwrap());
        assert!(!store.record_correction("bee", "Bea").unwrap());
        let _ = fs::remove_file(&path);
    }
}
