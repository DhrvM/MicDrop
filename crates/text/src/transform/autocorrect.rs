use super::{is_protected_literal_or_comment, CleanupLevel};
use regex::{Captures, Regex};
use std::sync::OnceLock;

/// Apply high confidence repairs to local spoken backtracks and repetitions.
/// The process caller skips this for snippets and source code.
pub(super) fn autocorrect(text: &str, level: CleanupLevel) -> String {
    if level == CleanupLevel::None || text.is_empty() {
        return text.to_owned();
    }

    let mut result = backtrack_regex()
        .replace_all(text, |captures: &Captures| {
            let whole = captures.get(0).unwrap();
            let prefix = &captures[1];
            let start = whole.start() + prefix.len();
            let replacement = if captures[2].starts_with('$') && !captures[4].starts_with('$') {
                format!("${}", &captures[4])
            } else {
                captures[4].to_owned()
            };
            if is_protected_literal_or_comment(text, start)
                || prefix.trim_end().ends_with('@')
                || is_mentioned_correction(prefix)
                || is_partial_numeric_token(prefix, &captures[2])
                || (captures[3].is_empty() && !captures[4].starts_with('$'))
                || has_replacement_continuation(text, whole.end(), &replacement)
                || !same_correction_kind(&captures[2], &captures[4])
            {
                whole.as_str().to_owned()
            } else {
                format!("{}{}", prefix, replacement)
            }
        })
        .into_owned();

    if matches!(level, CleanupLevel::Medium | CleanupLevel::High) {
        result = remove_false_starts(&result);
    }
    result
}

fn has_replacement_continuation(text: &str, end: usize, replacement: &str) -> bool {
    let mut suffix = text[end..].chars();
    let Some(next) = suffix.next() else {
        return false;
    };
    next.is_alphanumeric()
        || (replacement
            .strip_prefix('$')
            .unwrap_or(replacement)
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, ':' | '.' | ','))
            && matches!(next, ':' | '.' | ',')
            && suffix.next().is_some_and(|ch| ch.is_ascii_digit()))
}

fn is_partial_numeric_token(prefix: &str, old: &str) -> bool {
    old.chars()
        .all(|ch| ch.is_ascii_digit() || matches!(ch, ':' | '.' | ','))
        && prefix
            .chars()
            .next_back()
            .is_some_and(|ch| ch.is_ascii_digit() || matches!(ch, ':' | '.' | ','))
}

fn remove_false_starts(text: &str) -> String {
    static WORD: OnceLock<Regex> = OnceLock::new();
    let words = WORD.get_or_init(|| Regex::new(r"[\p{L}\p{N}][\p{L}\p{N}\p{M}'’:\-]*").unwrap());
    let mut result = text.to_owned();
    loop {
        let tokens: Vec<_> = words.find_iter(&result).collect();
        let mut edit = None;
        'scan: for start in 0..tokens.len() {
            for count in (1..=3).rev() {
                let split = start + count;
                let end = split + count;
                if end > tokens.len() || !is_likely_false_start(tokens[start].as_str()) {
                    continue;
                }
                let phrase_gaps_are_horizontal =
                    has_horizontal_gaps(&result, &tokens, start, count)
                        && has_horizontal_gaps(&result, &tokens, split, count);
                let pause = &result[tokens[split - 1].end()..tokens[split].start()];
                let commas = pause.chars().filter(|&ch| ch == ',').count();
                if !phrase_gaps_are_horizontal
                    || pause.is_empty()
                    || commas > 1
                    || !pause.chars().all(|ch| ch == ' ' || ch == '\t' || ch == ',')
                {
                    continue;
                }
                let same_words = (0..count).all(|offset| {
                    tokens[start + offset]
                        .as_str()
                        .eq_ignore_ascii_case(tokens[split + offset].as_str())
                });
                if !same_words {
                    continue;
                }
                let first = tokens[start];
                let second = tokens[split];
                if is_protected_literal_or_comment(&result, first.start())
                    || is_protected_literal_or_comment(&result, second.start())
                {
                    continue;
                }
                // Preserve the first occurrence's capitalization.
                edit = Some((tokens[split - 1].end(), tokens[split + count - 1].end()));
                break 'scan;
            }
        }
        match edit {
            Some((start, end)) => result.replace_range(start..end, ""),
            None => return result,
        }
    }
}

fn has_horizontal_gaps(
    text: &str,
    tokens: &[regex::Match<'_>],
    start: usize,
    count: usize,
) -> bool {
    (0..count.saturating_sub(1)).all(|offset| {
        let left = tokens[start + offset].end();
        let right = tokens[start + offset + 1].start();
        !text[left..right].is_empty() && text[left..right].chars().all(|ch| ch == ' ' || ch == '\t')
    })
}

fn backtrack_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        // Capture one immediately preceding word or numeric token. Keep the
        // prefix and all text after the replacement token intact.
        Regex::new(r"(?i)(.*?)((?:\b[A-Z][\p{L}\p{M}'’-]*|\b\d+(?:[.,]\d+|:\d{2})?|\$\d+(?:[.,]\d+|:\d{2})?))\b(?:[,;:][ \t]*|[ \t]+|[.!?][ \t]+)\bno\b(?:[,;:][ \t]*|[ \t]+|[.!?][ \t]+)\bi[ \t]+\bmean\b([ \t]*)(\$\d+(?:[.,]\d+|:\d{2})?|\d+(?:[.,]\d+|:\d{2})?|[\p{L}][\p{L}\p{M}'’-]*)").unwrap()
    })
}

fn is_mentioned_correction(prefix: &str) -> bool {
    let previous = prefix
        .trim_end_matches(char::is_whitespace)
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_ascii_lowercase();
    matches!(
        previous.as_str(),
        "phrase"
            | "says"
            | "said"
            | "saying"
            | "wrote"
            | "write"
            | "reads"
            | "read"
            | "typed"
            | "type"
            | "called"
            | "named"
            | "means"
            | "quote"
            | "quoted"
    )
}

fn same_correction_kind(old: &str, new: &str) -> bool {
    let old = old.trim().strip_prefix('$').unwrap_or(old.trim());
    let new = new.trim().strip_prefix('$').unwrap_or(new.trim());
    if is_date_or_month(old) && is_date_or_month(new) {
        return true;
    }
    if old
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, ':' | '.' | ','))
        && new
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ':' | '.' | ','))
    {
        return true;
    }
    // Proper names can be corrected to another capitalized name. Requiring
    // capitalization on both sides avoids turning ordinary prose into guesses.
    old.chars().next().is_some_and(char::is_uppercase)
        && new.chars().next().is_some_and(char::is_uppercase)
        && !is_single_pronoun(old)
        && !is_single_pronoun(new)
        && new.split_whitespace().count() <= 3
}

fn is_single_pronoun(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "i" | "me"
            | "we"
            | "us"
            | "you"
            | "he"
            | "him"
            | "she"
            | "her"
            | "it"
            | "they"
            | "them"
            | "this"
            | "that"
            | "these"
            | "those"
    )
}

fn is_date_or_month(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "monday"
            | "tuesday"
            | "wednesday"
            | "thursday"
            | "friday"
            | "saturday"
            | "sunday"
            | "january"
            | "february"
            | "march"
            | "april"
            | "may"
            | "june"
            | "july"
            | "august"
            | "september"
            | "october"
            | "november"
            | "december"
    )
}

fn is_likely_false_start(phrase: &str) -> bool {
    let first = phrase
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        first.as_str(),
        "i" | "we" | "you" | "they" | "he" | "she" | "it"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revises_only_the_preceding_word_and_preserves_the_clause() {
        for level in [
            CleanupLevel::Light,
            CleanupLevel::Medium,
            CleanupLevel::High,
        ] {
            assert_eq!(
                autocorrect("Tuesday, no, I mean Wednesday.", level),
                "Wednesday."
            );
            assert_eq!(
                autocorrect("Meet on Tuesday, no, I mean Wednesday.", level),
                "Meet on Wednesday."
            );
            assert_eq!(
                autocorrect("Meet on Tuesday no I mean Wednesday.", level),
                "Meet on Wednesday."
            );
            assert_eq!(
                autocorrect(
                    "We can meet Friday. Tuesday, no, I mean Wednesday at noon.",
                    level
                ),
                "We can meet Friday. Wednesday at noon."
            );
            assert_eq!(
                autocorrect("We should meet at 10:30, no, I mean 10:45 tomorrow.", level),
                "We should meet at 10:45 tomorrow."
            );
            assert_eq!(
                autocorrect("It costs 15, no, I mean 50 dollars.", level),
                "It costs 50 dollars."
            );
        }
    }

    #[test]
    fn requires_same_kind_and_leaves_prose_quotes_and_mentions_alone() {
        for text in [
            "Meet on Tuesday, no, I mean Wednesday.",
            "The phrase Tuesday, no, I mean Wednesday is in the transcript.",
            "‘Tuesday, no, I mean Wednesday.’",
            "// Tuesday, no, I mean Wednesday",
            "Tuesday, no, I mean a wonderful day.",
            "@Tuesday, no, I mean Wednesday.",
            "Monday, no, I mean the next day.",
        ] {
            if text.starts_with("Meet") {
                assert_eq!(autocorrect(text, CleanupLevel::High), "Meet on Wednesday.");
            } else {
                assert_eq!(autocorrect(text, CleanupLevel::High), text, "{text:?}");
            }
        }
        assert_eq!(
            autocorrect("Call Alex, no, I mean Jordan.", CleanupLevel::Light),
            "Call Jordan."
        );
        assert_eq!(
            autocorrect("Meet at 10:30, no, I mean 10:45.", CleanupLevel::Light),
            "Meet at 10:45."
        );
        assert_eq!(
            autocorrect("Meet at 10:300, no, I mean 10:450.", CleanupLevel::Light),
            "Meet at 10:300, no, I mean 10:450."
        );
        assert_eq!(
            autocorrect("Meet at 10:30, no, I mean 10:450.", CleanupLevel::Light),
            "Meet at 10:30, no, I mean 10:450."
        );
        assert_eq!(
            autocorrect("It costs 15, no, I mean 50abc.", CleanupLevel::Light),
            "It costs 15, no, I mean 50abc."
        );
        assert_eq!(
            autocorrect(
                "It costs 15.25, no, I mean 50.75 dollars.",
                CleanupLevel::Light
            ),
            "It costs 50.75 dollars."
        );
    }

    #[test]
    fn handles_parakeet_sentence_and_currency_backtracks() {
        let cases = [
            (
                "Meet on Tuesday? No, I mean Wednesday.",
                "Meet on Wednesday.",
            ),
            (
                "We need to meet on Monday. No, I mean Tuesday.",
                "We need to meet on Tuesday.",
            ),
            (
                "Call Emma. No, I mean Alice tomorrow.",
                "Call Alice tomorrow.",
            ),
            ("It costs 15. No. I mean$50.", "It costs $50."),
            ("It is $15. No, I mean $50.", "It is $50."),
            ("It is $15, no, I mean 50.", "It is $50."),
        ];
        for (raw, expected) in cases {
            assert_eq!(autocorrect(raw, CleanupLevel::Medium), expected, "{raw:?}");
        }
    }

    #[test]
    fn does_not_treat_pronouns_or_partial_targets_as_names() {
        for raw in [
            "Monday is fine. No, I mean it.",
            "I. No, I mean Alice.",
            "Tuesday no I meanWednesday.",
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::Medium), raw, "{raw:?}");
        }
        let quoted = "‘Meet on Tuesday? No, I mean Wednesday.’";
        assert_eq!(autocorrect(quoted, CleanupLevel::Medium), quoted);
    }

    #[test]
    fn removes_likely_false_starts_at_medium_and_high_only() {
        assert_eq!(
            autocorrect("I I need to go.", CleanupLevel::Light),
            "I I need to go."
        );
        assert_eq!(
            autocorrect("I I need to go.", CleanupLevel::Medium),
            "I need to go."
        );
        assert_eq!(
            autocorrect("we should we should go.", CleanupLevel::High),
            "we should go."
        );
        assert_eq!(
            autocorrect("We should we should go.", CleanupLevel::High),
            "We should go."
        );
        assert_eq!(
            autocorrect("I think, I think we should go.", CleanupLevel::Medium),
            "I think we should go."
        );
    }

    #[test]
    fn does_not_remove_emphasis_or_lexical_repetition() {
        for text in [
            "very very good.",
            "had had enough.",
            "that that is the point.",
        ] {
            assert_eq!(autocorrect(text, CleanupLevel::High), text);
        }
    }

    #[test]
    fn repeated_phrase_scan_requires_exact_horizontal_token_windows() {
        for text in [
            "I paid 50 dollars I paid 60 dollars.",
            "I\nI need to go.",
            "I think; I think we should go.",
            "I think, I, think we should go.",
            "Piano I mean Paul.",
            "Tuesday\nno I mean Wednesday.",
        ] {
            assert_eq!(autocorrect(text, CleanupLevel::High), text, "{text:?}");
        }
        assert_eq!(
            autocorrect("I paid 50 dollars I paid 50 dollars.", CleanupLevel::High),
            "I paid 50 dollars I paid 50 dollars."
        );
    }

    #[test]
    fn does_not_change_quotes_or_code_comments() {
        let quoted = "He wrote \"I think, I think it works\".";
        assert_eq!(autocorrect(quoted, CleanupLevel::High), quoted);
        let comment = "// I think, I think this is fine";
        assert_eq!(autocorrect(comment, CleanupLevel::High), comment);
    }

    #[test]
    fn engine_skips_autocorrect_for_none_and_code_tones() {
        use super::super::{AppContext, TextEngine};

        let raw = "Tuesday, no, I mean Wednesday.";
        let engine = TextEngine::default();
        assert_eq!(
            engine
                .process(raw, CleanupLevel::None, &AppContext::default())
                .text,
            raw
        );
        for bundle_id in ["com.apple.Terminal", "com.todesktop.cursor"] {
            let context = AppContext {
                bundle_id: bundle_id.into(),
                window_title: String::new(),
            };
            assert_eq!(engine.process(raw, CleanupLevel::High, &context).text, raw);
        }
        assert_eq!(
            engine
                .process(raw, CleanupLevel::Medium, &AppContext::default())
                .text,
            "Wednesday."
        );
    }
}
