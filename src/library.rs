//! Local menu-bar library. Keep private text out of subprocess arguments.
use crate::{config, recovery};
use anyhow::{bail, Result};
use micdrop_text::Store;
use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};
use std::path::Path;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Dictionary,
    Snippet,
    History,
    Suggestion,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Action {
    List,
    Set,
    Remove,
    Accept,
    Dismiss,
}

#[derive(Deserialize)]
struct Request {
    kind: Kind,
    action: Action,
    #[serde(default)]
    key: String,
    #[serde(default)]
    value: String,
}

fn execute(root: &Path, request: &[u8]) -> Result<Value> {
    let Request {
        kind,
        action,
        key,
        value,
    } = serde_json::from_slice(request)?;
    let mut items = Vec::new();
    if kind == Kind::History {
        if !matches!(action, Action::List) {
            bail!("History is read-only");
        }
        for row in recovery::list(&root.join("recovery"))? {
            let date = chrono::DateTime::parse_from_rfc3339(&row.created_at)
                .map(|d| {
                    d.with_timezone(&chrono::Local)
                        .format("%b %e, %Y · %H:%M:%S")
                        .to_string()
                })
                .unwrap_or_else(|_| "Unknown date".into());
            let mut detail = format!("{date} · {}", row.status);
            if let Some(error) = row.error {
                detail.push_str(&format!(" · {error}"));
            } else if row.cleanup_fallback.is_some() {
                detail.push_str(" · Local cleanup");
            }
            let text = if row.final_text.is_empty() {
                row.raw_text
            } else {
                row.final_text
            };
            items.push(json!({"key":row.id,"value":text,"detail":detail}));
        }
    } else {
        if kind == Kind::Suggestion
            && !matches!(action, Action::List | Action::Accept | Action::Dismiss)
        {
            bail!("Suggestions support list, accept, and dismiss");
        }
        if kind != Kind::Suggestion && matches!(action, Action::Accept | Action::Dismiss) {
            bail!("Accept and dismiss are only available for suggestions");
        }
        config::private_dir(root)?;
        let store = Store::open(root.join("dictionary.sqlite"))?;
        if kind == Kind::Suggestion {
            match action {
                Action::List => {
                    for entry in store.suggestions()? {
                        items.push(json!({
                            "key":entry.spoken,
                            "value":entry.written,
                            "detail":"Suggested from repeated corrections"
                        }));
                    }
                }
                Action::Accept | Action::Dismiss => {
                    if !store.review_suggestion(&key, &value, action == Action::Accept)? {
                        bail!("This suggestion is no longer available. Refresh suggestions and try again.");
                    }
                }
                Action::Set | Action::Remove => unreachable!(),
            }
            return Ok(json!({"items":items}));
        }
        let dictionary = kind == Kind::Dictionary;
        match action {
            Action::List => (),
            Action::Set => {
                if key.contains('\0') || value.contains('\0') {
                    bail!("Entries cannot contain null characters");
                }
                if dictionary {
                    store.set_vocabulary(&key, &value)?;
                } else {
                    store.set_snippet(&key, &value)?;
                }
            }
            Action::Remove => {
                let removed = if dictionary {
                    store.remove_vocabulary(&key)?
                } else {
                    store.remove_snippet(&key)?
                };
                if !removed {
                    bail!("This entry no longer exists");
                }
            }
            Action::Accept | Action::Dismiss => unreachable!("suggestions returned above"),
        }
        if dictionary {
            for entry in store.vocabulary()? {
                items.push(json!({"key":entry.spoken,"value":entry.written,"detail":""}));
            }
        } else {
            for entry in store.snippets()? {
                items.push(json!({"key":entry.trigger,"value":entry.body,"detail":""}));
            }
        }
    }
    Ok(json!({"items":items}))
}

// The AppKit caller supplies a NUL-terminated UTF-8 request and owns the
// returned allocation until it calls md_library_free exactly once.
#[no_mangle]
unsafe extern "C" fn md_library(request: *const c_char) -> *mut c_char {
    if request.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(|| {
        let response = execute(
            &config::data_dir(),
            unsafe { CStr::from_ptr(request) }.to_bytes(),
        )
        .unwrap_or_else(|error| json!({"error":error.to_string()}));
        CString::new(response.to_string())
            .expect("JSON escapes null characters")
            .into_raw()
    })
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
unsafe extern "C" fn md_library_free(response: *mut c_char) {
    if !response.is_null() {
        drop(unsafe { CString::from_raw(response) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use micdrop_text::{AppContext, CleanupLevel, TextEngine};
    #[test]
    fn library_round_trips_edits_and_literal_snippets() -> Result<()> {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        for kind in ["dictionary", "snippet"] {
            for value in ["original", "  🎙️\n--exact\t "] {
                let result = execute(
                    &root,
                    &serde_json::to_vec(
                        &json!({"kind":kind,"action":"set","key":"Test","value":value}),
                    )?,
                )?;
                assert_eq!(
                    result["items"],
                    json!([{"key":"test","value":value,"detail":""}])
                );
            }
            let result = execute(
                &root,
                &serde_json::to_vec(&json!({"kind":kind,"action":"remove","key":"test"}))?,
            )?;
            assert_eq!(result["items"], json!([]));
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn history_keeps_duplicate_previews_distinct_and_is_read_only() -> Result<()> {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        for _ in 0..2 {
            let mut journal = recovery::Journal::create(&root.join("recovery"))?;
            journal.record.raw_text = "identical".into();
            journal.fail("interrupted")?;
        }
        let result = execute(&root, br#"{"kind":"history","action":"list"}"#)?;
        let rows = result["items"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_ne!(rows[0]["key"], rows[1]["key"]);
        assert_eq!(rows[0]["value"], "identical");
        assert!(rows[0]["detail"].as_str().unwrap().contains("interrupted"));
        assert!(execute(&root, br#"{"kind":"history","action":"remove"}"#).is_err());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    fn request(kind: &str, action: &str, key: &str, value: &str) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "kind": kind,
            "action": action,
            "key": key,
            "value": value
        }))
        .unwrap()
    }

    #[test]
    fn suggestions_require_review_and_accepted_mapping_persists() -> Result<()> {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        {
            let store = Store::open(root.join("dictionary.sqlite"))?;
            for _ in 0..3 {
                store.observe_spoken_correction("n cube", "NCube")?;
            }
            // Case-only corrections have distinct captured forms and are valid
            // learning evidence; exact identity corrections are not.
            for _ in 0..3 {
                store.observe_spoken_correction("sam", "Sam")?;
                store.observe_spoken_correction("same", "same")?;
            }
            assert_eq!(store.vocabulary()?.len(), 0);
        }

        let listed = execute(&root, &request("suggestion", "list", "", ""))?;
        assert_eq!(listed["items"].as_array().unwrap().len(), 2);
        assert!(listed["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| { item["key"] == "n cube" && item["value"] == "NCube" }));
        assert!(listed["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| { item["key"] == "sam" && item["value"] == "Sam" }));

        execute(&root, &request("suggestion", "accept", "n cube", "NCube"))?;
        let store = Store::open(root.join("dictionary.sqlite"))?;
        let engine = TextEngine::new(store.vocabulary()?, store.snippets()?);
        assert_eq!(
            engine
                .process("n cube", CleanupLevel::None, &AppContext::default())
                .text,
            "NCube"
        );
        assert!(
            execute(&root, &request("suggestion", "list", "", ""))?["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["key"] != "n cube")
        );
        drop(store);
        let reopened = Store::open(root.join("dictionary.sqlite"))?;
        assert!(reopened
            .vocabulary()?
            .iter()
            .any(|entry| entry.spoken == "n cube" && entry.written == "NCube"));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn stale_suggestion_is_actionable_and_kind_actions_are_strict() -> Result<()> {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let store = Store::open(root.join("dictionary.sqlite"))?;
        for _ in 0..3 {
            store.observe_spoken_correction("bee", "Bea")?;
        }
        assert!(store.review_suggestion("bee", "Bea", false)?);
        let error = execute(&root, &request("suggestion", "accept", "bee", "Bea"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("no longer available"));
        assert!(!error.contains("bee") && !error.contains("Bea"));

        for request in [
            request("dictionary", "accept", "x", "y"),
            request("snippet", "dismiss", "x", "y"),
            request("history", "accept", "x", "y"),
            request("suggestion", "set", "x", "y"),
        ] {
            assert!(execute(&root, &request).is_err());
        }
        drop(store);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
