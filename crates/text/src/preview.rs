//! A partial hypothesis can end halfway through "scratch that itch". Keep the
//! displayed draft until the recognizer has finalized the relevant words.
use regex::Regex;
use std::sync::OnceLock;

fn possible_edit() -> &'static Regex {
    static EDIT: OnceLock<Regex> = OnceLock::new();
    EDIT.get_or_init(|| {
        Regex::new(r"(?i)\bscratch\s+that\b|\breplace\s+[^.!?\n]+?\s+with\b").unwrap()
    })
}

fn possible_correction() -> &'static Regex {
    static CORRECTION: OnceLock<Regex> = OnceLock::new();
    CORRECTION.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\b(?:no|sorry)\b(?:[,;:][ \t]*|[ \t]+|[.!?][ \t]+)\bi[ \t]+\bmean\b|\b(?:actually(?:[,;:][ \t]*)?[ \t]+)?make[ \t]+that\b)",
        )
        .unwrap()
    })
}

fn has_stable_continuation(suffix: &str) -> bool {
    suffix
        .chars()
        .any(|ch| !ch.is_whitespace() && !".,!?;:".contains(ch))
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
    for correction in possible_correction().find_iter(raw) {
        if correction.end() > stable_bytes {
            return true;
        }
        let stable_suffix = &raw[correction.end()..stable_bytes];
        if !has_stable_continuation(stable_suffix) {
            return true;
        }
    }
    false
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
    fn hold_provisional_no_i_mean_until_a_target_is_stable() {
        let provisional = "Meet on Tuesday. No, I mean";
        assert!(hold_edit_preview(provisional, provisional.len()));
        let later_target = format!("{provisional} Wednesday.");
        assert!(hold_edit_preview(&later_target, provisional.len()));
        assert!(!hold_edit_preview(&later_target, later_target.len()));

        let currency = "It costs 15. No. I mean$50.";
        let prefix = "It costs 15. No. I mean".len();
        assert!(hold_edit_preview(currency, prefix));
        assert!(!hold_edit_preview(currency, currency.len()));

        let continuation = "No, I mean. Maybe tomorrow.";
        assert!(!hold_edit_preview(continuation, continuation.len()));
        let quoted = "The words ‘No, I mean’ are literal.";
        assert!(!hold_edit_preview(quoted, quoted.len()));
        let punctuation_only = "No, I mean...";
        assert!(hold_edit_preview(punctuation_only, punctuation_only.len()));
    }

    #[test]
    fn holds_provisional_sorry_and_make_that_corrections() {
        for provisional in [
            "Meet on Tuesday. Sorry, I mean",
            "It costs $20, make that",
            "It costs$20. Actually make that",
        ] {
            assert!(
                hold_edit_preview(provisional, provisional.len()),
                "{provisional:?}"
            );
        }
        let finalized = "Meet on Tuesday. Sorry, I mean Wednesday.";
        assert!(!hold_edit_preview(finalized, finalized.len()));
        let finalized_currency = "It costs$20. Make that$30.";
        assert!(!hold_edit_preview(
            finalized_currency,
            finalized_currency.len()
        ));
        let prose = "Please make that sauce for dinner.";
        assert!(!hold_edit_preview(prose, prose.len()));
    }
}
