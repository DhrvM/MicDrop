//! Local menu-bar library. Keep private text out of subprocess arguments.
use crate::{config, recovery};
use anyhow::{bail, Result};
use micdrop_text::Store;
use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};
use std::path::Path;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Dictionary,
    Snippet,
    History,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    List,
    Set,
    Remove,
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
    if matches!(kind, Kind::History) {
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
        config::private_dir(root)?;
        let store = Store::open(root.join("dictionary.sqlite"))?;
        let dictionary = matches!(kind, Kind::Dictionary);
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
}
