//! A partial hypothesis can end halfway through "scratch that itch". Keep the
//! displayed draft until the recognizer has finalized the relevant words.
use crate::ProcessedText;
use regex::Regex;
use std::sync::OnceLock;

fn possible_edit() -> &'static Regex {
    static EDIT: OnceLock<Regex> = OnceLock::new();
    EDIT.get_or_init(|| {
        Regex::new(r"(?i)\bscratch\s+that\b|\breplace\s+[^.!?\n]+?\s+with\b").unwrap()
    })
}

/// `stable_bytes` is the length of the last finalized draft. A provisional
/// command must not mutate another app. Also wait on a trailing scratch at a
/// segment boundary until more context arrives or recording stops.
pub fn hold_edit_preview(raw: &str, stable_bytes: usize) -> bool {
    if !raw.is_char_boundary(stable_bytes) {
        return true;
    }
    for command in possible_edit().find_iter(raw) {
        if command.end() > stable_bytes {
            return true;
        }
        let suffix = &raw[command.end()..stable_bytes];
        if suffix
            .trim_matches(|c: char| c.is_whitespace() || ".,!?;:".contains(c))
            .is_empty()
        {
            return true;
        }
    }
    false
}

impl ProcessedText {
    /// A command phrase preserved as literal text should not be reinterpreted
    /// by a second, remote editor.
    pub fn skip_remote_cleanup(&self) -> bool {
        self.snippet_expanded || possible_edit().is_match(&self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_only_while_a_destructive_phrase_is_unstable() {
        let stable = "The technician said scratch";
        assert!(hold_edit_preview(
            "The technician said scratch that",
            stable.len()
        ));
        let tail = "Keep this. Delete that. Scratch that.";
        assert!(hold_edit_preview(tail, tail.len()));
        assert!(hold_edit_preview(&format!("{tail} New"), tail.len()));
        let resolved = format!("{tail} New text.");
        assert!(!hold_edit_preview(&resolved, resolved.len()));
        assert!(!hold_edit_preview("Hello world", 0));
        assert!(hold_edit_preview(
            "Été. Replace été with hiver",
            "Été.".len()
        ));
    }

    #[test]
    fn retained_edit_phrases_bypass_cleanup() {
        let mut draft = ProcessedText {
            text: "The phrase scratch that is literal.".into(),
            snippet_expanded: false,
        };
        assert!(draft.skip_remote_cleanup());
        draft.text = "Ordinary text.".into();
        assert!(!draft.skip_remote_cleanup());
        draft.snippet_expanded = true;
        assert!(draft.skip_remote_cleanup());
    }
}
