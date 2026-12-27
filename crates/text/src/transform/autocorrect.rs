use super::{is_protected_literal_or_comment, CleanupLevel};
use regex::Regex;
use std::sync::OnceLock;

/// Apply high confidence repairs to local spoken backtracks and repetitions.
/// The process caller skips this for snippets and source code.
pub(super) fn autocorrect(text: &str, level: CleanupLevel) -> String {
    if level == CleanupLevel::None || text.is_empty() {
        return text.to_owned();
    }

    let mut result = text.to_owned();
    for _ in 0..8 {
        let mut edits = Vec::new();
        for captures in backtrack_regex().captures_iter(&result) {
            let whole = captures.get(0).unwrap();
            let prefix = &captures[1];
            let old = &captures[2];
            let cue = &captures[3];
            let spacing = &captures[4];
            let target = &captures[5];
            let start = whole.start() + prefix.len();
            if level == CleanupLevel::Light && is_new_cue(cue) {
                continue;
            }
            let replacement_core = if old.starts_with('$') && !target.starts_with('$') {
                format!("${target}")
            } else {
                target.to_owned()
            };
            if is_protected_literal_or_comment(&result, start)
                || is_mentioned_correction(&result[..start])
                || is_partial_numeric_token(&result[..start], old)
                || is_embedded_token_prefix(&result[..start])
                || (spacing.is_empty() && !target.starts_with('$'))
                || has_replacement_continuation(&result, whole.end(), &replacement_core)
                || !same_correction_kind(old, target, &result[..start])
                || (is_make_that(cue)
                    && is_name_correction(old, target)
                    && !is_weekday(old.trim().strip_prefix('$').unwrap_or(old.trim()))
                    && !is_month(old.trim().strip_prefix('$').unwrap_or(old.trim()))
                    && !is_contact_context(&result[..start]))
                || (is_make_that(cue)
                    && is_month(old)
                    && last_context_word(&result[..start]) == "in")
            {
                continue;
            }
            let replacement =
                if old.starts_with('$') && result[..start].ends_with(char::is_alphanumeric) {
                    format!(" {replacement_core}")
                } else {
                    replacement_core
                };
            edits.push((start, whole.end(), replacement));
        }
        if edits.is_empty() {
            break;
        }
        for (start, end, replacement) in edits.into_iter().rev() {
            result.replace_range(start..end, &replacement);
        }
    }

    if matches!(level, CleanupLevel::Medium | CleanupLevel::High) {
        result = remove_false_starts(&result);
    }
    result
}

fn has_replacement_continuation(text: &str, end: usize, replacement: &str) -> bool {
    let suffix = &text[end..];
    let Some(next) = suffix.chars().next() else {
        return false;
    };
    let after_next = &suffix[next.len_utf8()..];
    next.is_alphanumeric()
        || matches!(next, '@' | '_' | '/' | '-')
        || (next == '.' && after_next.chars().next().is_some_and(char::is_alphabetic))
        || (replacement
            .strip_prefix('$')
            .unwrap_or(replacement)
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, ':' | '.' | ','))
            && matches!(next, ':' | '.' | ',')
            && after_next
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_digit()))
}

fn is_partial_numeric_token(prefix: &str, old: &str) -> bool {
    old.chars()
        .all(|ch| ch.is_ascii_digit() || matches!(ch, ':' | '.' | ','))
        && prefix.chars().next_back().is_some_and(|ch| {
            ch.is_alphanumeric() || matches!(ch, ':' | '.' | ',' | '-' | '_' | '#')
        })
}

fn is_embedded_token_prefix(prefix: &str) -> bool {
    prefix
        .chars()
        .next_back()
        .is_some_and(|ch| matches!(ch, '/' | '_' | '@' | '#' | '.'))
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
        Regex::new(r"(?i)(.*?)((?:\$\d+(?:[.,]\d+|:\d{2})?|\d+(?:[.,]\d+|:\d{2})?|\b(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen)\b|\b[A-Z][\p{L}\p{M}'’-]*))((?:[,;:][ \t]*|[ \t]+|[.!?][ \t]+)(?:no|sorry)(?:[,;:][ \t]*|[ \t]+|[.!?][ \t]+)i[ \t]+mean|(?:[,;:][ \t]*|[ \t]+|[.!?][ \t]+)(?:actually(?:[,;:][ \t]*)?[ \t]+)?make[ \t]+that)([ \t]*)(\$\d+(?:[.,]\d+|:\d{2})?|\d+(?:[.,]\d+|:\d{2})?|\b(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen)\b|[\p{L}][\p{L}\p{M}'’-]*)").unwrap()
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
            | "say"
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

fn same_correction_kind(old: &str, new: &str, prefix: &str) -> bool {
    let old_raw = old.trim();
    let new_raw = new.trim();
    let old_currency = old_raw.starts_with('$');
    let new_currency = new_raw.starts_with('$');
    let old = old_raw.strip_prefix('$').unwrap_or(old_raw);
    let new = new_raw.strip_prefix('$').unwrap_or(new_raw);
    if (is_weekday(old) && is_weekday(new)) || (is_month(old) && is_month(new)) {
        return true;
    }
    if is_weekday(old) || is_month(old) || is_weekday(new) || is_month(new) {
        return false;
    }
    let old_numeric = numeric_kind(old);
    let new_numeric = numeric_kind(new);
    if let (Some(old_kind), Some(new_kind)) = (old_numeric, new_numeric) {
        if old_kind != NumberKind::Time && new_kind != NumberKind::Time {
            return true;
        }
        return !old_currency
            && !new_currency
            && (old_kind == new_kind
                || (is_time_context(prefix)
                    && matches!(
                        (old_kind, new_kind),
                        (NumberKind::Integer, NumberKind::Time)
                            | (NumberKind::Time, NumberKind::Integer)
                    )));
    }
    if !old_currency
        && !new_currency
        && ((old.chars().all(|ch| ch.is_ascii_digit()) && is_small_number_word(new))
            || (new.chars().all(|ch| ch.is_ascii_digit()) && is_small_number_word(old)))
    {
        return true;
    }
    // Proper names can be corrected to another capitalized name. Requiring
    // capitalization on both sides avoids turning ordinary prose into guesses.
    is_name_correction(old, new)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NumberKind {
    Integer,
    Decimal,
    Thousands,
    Time,
}

fn numeric_kind(value: &str) -> Option<NumberKind> {
    if value.is_empty()
        || !value
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, ':' | '.' | ','))
    {
        return None;
    }
    if value.contains(':') {
        Some(NumberKind::Time)
    } else if value.contains('.') {
        Some(NumberKind::Decimal)
    } else if value.contains(',') {
        if value.split_once(',').is_some_and(|(head, tail)| {
            (1..=3).contains(&head.len())
                && head.chars().all(|ch| ch.is_ascii_digit())
                && tail
                    .split(',')
                    .all(|group| group.len() == 3 && group.chars().all(|ch| ch.is_ascii_digit()))
        }) {
            Some(NumberKind::Thousands)
        } else {
            Some(NumberKind::Decimal)
        }
    } else {
        Some(NumberKind::Integer)
    }
}

fn is_name_correction(old: &str, new: &str) -> bool {
    is_plain_capitalized_name(old)
        && is_plain_capitalized_name(new)
        && !is_single_pronoun(old)
        && !is_single_pronoun(new)
        && new.split_whitespace().count() <= 3
}

fn is_plain_capitalized_name(word: &str) -> bool {
    !word.is_empty()
        && word.chars().count() <= 40
        && word.split(['-', '\'', '’']).all(|part| {
            let mut chars = part.chars();
            chars.next().is_some_and(char::is_uppercase)
                && chars.all(char::is_lowercase)
                && part.chars().count() <= 20
        })
        && !word
            .chars()
            .any(|ch| ch.is_numeric() || matches!(ch, '_' | '/' | '@' | '.'))
}

fn is_time_context(prefix: &str) -> bool {
    matches!(
        last_context_word(prefix).as_str(),
        "at" | "around" | "by" | "until" | "before" | "after"
    )
}

fn is_small_number_word(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "one"
            | "two"
            | "three"
            | "four"
            | "five"
            | "six"
            | "seven"
            | "eight"
            | "nine"
            | "ten"
            | "eleven"
            | "twelve"
            | "thirteen"
            | "fourteen"
            | "fifteen"
            | "sixteen"
            | "seventeen"
            | "eighteen"
            | "nineteen"
    )
}

fn is_make_that(cue: &str) -> bool {
    cue.to_ascii_lowercase().contains("make")
}

fn is_new_cue(cue: &str) -> bool {
    let cue = cue.to_ascii_lowercase();
    cue.contains("sorry") || cue.contains("make")
}

fn last_context_word(prefix: &str) -> String {
    prefix
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim_matches(|ch: char| !ch.is_alphanumeric())
        .to_ascii_lowercase()
}

fn is_contact_context(prefix: &str) -> bool {
    let words: Vec<_> = prefix
        .split_whitespace()
        .rev()
        .take(3)
        .map(|word| {
            word.trim_matches(|ch: char| !ch.is_alphanumeric())
                .to_ascii_lowercase()
        })
        .collect();
    words.iter().any(|word| {
        matches!(
            word.as_str(),
            "call" | "email" | "contact" | "text" | "message"
        )
    })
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

fn is_weekday(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"
    )
}

fn is_month(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "january"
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
            ("It is $15.25, no, I mean $20.75.", "It is $20.75."),
            ("Pay $15, no, I mean $20.75.", "Pay $20.75."),
            ("Pay $15.75, no, I mean $20.", "Pay $20."),
            ("Pay $1,000, no I mean $2,000.", "Pay $2,000."),
            ("Meet at 10, no I mean 10:30.", "Meet at 10:30."),
            ("Call Anne-Marie, no I mean Mary-Jane.", "Call Mary-Jane."),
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
    fn handles_chained_sorry_and_make_that_corrections() {
        let cases = [
            (
                "The flight is Friday, no, I mean Saturday, no, I mean Sunday.",
                "The flight is Sunday.",
            ),
            (
                "Meet on Tuesday, sorry, I mean Wednesday.",
                "Meet on Wednesday.",
            ),
            ("It costs $20, make that $30.", "It costs $30."),
            ("It costs$20, make that$30.", "It costs $30."),
            (
                "Meet Tuesday. Actually, make that Wednesday.",
                "Meet Wednesday.",
            ),
            ("Call Alex, actually make that Jordan.", "Call Jordan."),
            ("Meet Monday, make that Tuesday.", "Meet Tuesday."),
            (
                "We need 10, make that twelve chairs.",
                "We need twelve chairs.",
            ),
            ("Call Alex, make that Jordan.", "Call Jordan."),
        ];
        for (raw, expected) in cases {
            assert_eq!(autocorrect(raw, CleanupLevel::Medium), expected, "{raw:?}");
        }
        assert_eq!(
            autocorrect(
                &["Meet Tuesday, no I mean Wednesday."; 10].join(" "),
                CleanupLevel::Medium
            ),
            ["Meet Wednesday."; 10].join(" ")
        );
    }

    #[test]
    fn make_that_rejects_mixed_mentions_urls_codes_and_ordinary_prose() {
        for text in [
            "Call Alex, make that Jordan@example.org.",
            "Go to https://foo.dev/Friday, make that Saturday.",
            "Use build-15, make that 17.",
            "I love Paris, make that Parisian dish.",
            "The docs say Monday, make that Tuesday.",
            "In June, make that July report public.",
            "Visit foo.Friday, make that Sunday.",
            "Ship on Friday, make that July.",
            "View PR123, make that 456.",
            "Use #123, make that 456.",
            "Use 0x10, make that 20.",
            "Meet 12:30, make that $15.",
            "Use $10, make that 12:30.",
            "‘It costs 20, make that 30.’",
            "The phrase 20, make that 30 is in the example.",
            "I am sorry, I mean I should call Alex.",
        ] {
            assert_eq!(autocorrect(text, CleanupLevel::High), text, "{text:?}");
        }
        assert_eq!(
            autocorrect(
                "Use 10. Actually make that twelve items.",
                CleanupLevel::Medium
            ),
            "Use twelve items."
        );
        for raw in [
            "Meet Tuesday, sorry, I mean Wednesday.",
            "It costs $20, make that $30.",
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::Light), raw);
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
