use super::{is_command_discussion, is_protected_literal_or_comment};
use crate::VocabularyEntry;
use regex::{Captures, Regex};
use std::collections::HashSet;
use std::sync::OnceLock;

/// Repairs a small set of clear present-tense agreement errors at sentence
/// starts. This deliberately avoids guessing about tense or sentence meaning.
pub(super) fn pronoun_agreement(text: &str, mappings: &[VocabularyEntry]) -> String {
    if text.is_empty() || looks_like_source(text) {
        return text.to_owned();
    }
    agreement_pattern()
        .replace_all(text, |captures: &Captures| {
            let whole = captures.get(0).unwrap();
            let pronoun = captures.get(2).unwrap();
            let verb = captures.get(4).unwrap();
            if is_protected_literal_or_comment(text, pronoun.start())
                || is_command_discussion(text, pronoun.start())
                || is_question(text, whole.end())
                || is_grammar_discussion(text, whole.end())
                || (pronoun.as_str().len() > 1
                    && pronoun
                        .as_str()
                        .chars()
                        .all(|ch| !ch.is_alphabetic() || ch.is_uppercase()))
            {
                return whole.as_str().to_owned();
            }
            let Some(replacement) = corrected_verb(pronoun.as_str(), verb.as_str()) else {
                return whole.as_str().to_owned();
            };
            if has_spoken_mapping_at(text, pronoun.start(), mappings) {
                return whole.as_str().to_owned();
            }
            format!(
                "{}{}{}{}{}",
                &captures[1],
                pronoun.as_str(),
                &captures[3],
                match_case(verb.as_str(), replacement),
                &captures[5]
            )
        })
        .into_owned()
}

fn has_spoken_mapping_at(text: &str, start: usize, mappings: &[VocabularyEntry]) -> bool {
    mappings.iter().any(|entry| {
        let spoken = entry.spoken.trim();
        let Some(end) = start.checked_add(spoken.len()) else {
            return false;
        };
        text.get(start..end)
            .is_some_and(|value| value.eq_ignore_ascii_case(spoken))
            && super::has_word_boundaries(text, start, end)
    })
}

/// Restore common English sentence starters after local cleanup removes a
/// leading filler. Other lowercase words may be brands or technical terms.
pub(super) fn capitalize_sentence_starts(text: &str, mappings: &[VocabularyEntry]) -> String {
    if text.is_empty() || looks_like_source(text) {
        return text.to_owned();
    }
    static START: OnceLock<Regex> = OnceLock::new();
    let start = START
        .get_or_init(|| Regex::new(r"(?m)(^|[.!?][ \t]+|\n+)(\p{Ll}[\p{L}\p{M}'’-]*)\b").unwrap());
    let mapped_starters: HashSet<String> = mappings
        .iter()
        .filter_map(|entry| entry.written.split_whitespace().next())
        .map(str::to_lowercase)
        .collect();
    start
        .replace_all(text, |captures: &Captures| {
            let word = captures.get(2).unwrap();
            let value = word.as_str();
            if is_protected_literal_or_comment(text, word.start())
                || is_command_discussion(text, word.start())
                || !is_common_english_starter(value)
                || has_internal_capital(value)
                || is_technical_token(text, word.end())
                || mapped_starters.contains(&value.to_lowercase())
            {
                return captures.get(0).unwrap().as_str().to_owned();
            }
            let mut chars = value.chars();
            let capitalized = chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default();
            format!("{}{}", &captures[1], capitalized)
        })
        .into_owned()
}

fn has_internal_capital(word: &str) -> bool {
    word.chars().skip(1).any(char::is_uppercase)
}

fn is_common_english_starter(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "i" | "we"
            | "you"
            | "they"
            | "he"
            | "she"
            | "it"
            | "this"
            | "that"
            | "these"
            | "those"
            | "a"
            | "an"
            | "the"
            | "please"
            | "can"
            | "could"
            | "would"
            | "should"
            | "will"
            | "may"
            | "might"
            | "must"
            | "do"
            | "does"
            | "did"
            | "have"
            | "has"
            | "had"
            | "are"
            | "is"
            | "was"
            | "were"
            | "be"
            | "been"
            | "being"
            | "thank"
            | "thanks"
            | "okay"
            | "ok"
            | "yes"
            | "no"
            | "hello"
            | "hi"
            | "well"
            | "also"
            | "first"
            | "next"
            | "finally"
            | "when"
            | "where"
            | "why"
            | "how"
            | "what"
            | "who"
            | "there"
            | "here"
            | "let's"
            | "here's"
            | "there's"
            | "i'm"
            | "we're"
            | "you're"
            | "they're"
    )
}

fn is_technical_token(text: &str, end: usize) -> bool {
    let suffix = &text[end..];
    suffix.starts_with("://")
        || suffix.starts_with('/')
        || suffix.starts_with('@')
        || (suffix.starts_with('.')
            && suffix[1..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric))
}

fn agreement_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r"(?im)(^|[.!?][ \t]+|\n+)(i|you|he|she|it|we|they)([ \t]+)(is|are|has|have|does|do)([ \t]+)",
        )
        .unwrap()
    })
}

fn corrected_verb(pronoun: &str, verb: &str) -> Option<&'static str> {
    let subject = pronoun.to_ascii_lowercase();
    let verb = verb.to_ascii_lowercase();
    match (subject.as_str(), verb.as_str()) {
        ("i", "is" | "are") => Some("am"),
        ("i", "has") => Some("have"),
        ("i", "does") => Some("do"),
        ("you" | "we" | "they", "is") => Some("are"),
        ("you" | "we" | "they", "has") => Some("have"),
        ("you" | "we" | "they", "does") => Some("do"),
        ("he" | "she" | "it", "are") => Some("is"),
        ("he" | "she" | "it", "have") => Some("has"),
        ("he" | "she" | "it", "do") => Some("does"),
        _ => None,
    }
}

fn match_case(original: &str, replacement: &str) -> String {
    if original
        .chars()
        .all(|ch| !ch.is_alphabetic() || ch.is_uppercase())
    {
        replacement.to_uppercase()
    } else if original.chars().next().is_some_and(char::is_uppercase) {
        let mut chars = replacement.chars();
        chars
            .next()
            .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
            .unwrap_or_default()
    } else {
        replacement.to_owned()
    }
}

fn is_question(text: &str, after_verb: usize) -> bool {
    text[after_verb..]
        .chars()
        .find(|ch| matches!(ch, '.' | '!' | '?' | '\n'))
        .is_some_and(|punctuation| punctuation == '?')
}

fn is_grammar_discussion(text: &str, after_verb: usize) -> bool {
    let rest = &text[after_verb..];
    let sentence_end = rest.find(['.', '!', '?', '\n']).unwrap_or(rest.len());
    static DISCUSSION: OnceLock<Regex> = OnceLock::new();
    DISCUSSION
        .get_or_init(|| {
            Regex::new(
                r"(?i)\b(?:is|was|means|refers(?:\s+to)?|reads|says)\s+(?:the\s+|a\s+)?(?:phrase|sentence|command|instruction|example|word)\b",
            )
            .unwrap()
        })
        .is_match(&rest[..sentence_end])
}

fn looks_like_source(text: &str) -> bool {
    text.contains(['`', '{', '}', '[', ']', '=', ';'])
        || text.contains("=>")
        || text.contains("::")
        || text.lines().any(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("//") || trimmed.starts_with("#!")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_repairs_the_explicit_present_tense_mismatches() {
        for (input, expected) in [
            ("She have two meetings.", "She has two meetings."),
            ("They is waiting.", "They are waiting."),
            ("I are here.", "I am here."),
            ("I is ready.", "I am ready."),
            ("He do the work.", "He does the work."),
            ("You has the file.", "You have the file."),
            ("We does know.", "We do know."),
            (
                "She have two meetings. They is waiting.",
                "She has two meetings. They are waiting.",
            ),
        ] {
            assert_eq!(pronoun_agreement(input, &[]), expected, "{input:?}");
        }
    }

    #[test]
    fn leaves_ambiguous_questions_modals_and_subjunctives_unchanged() {
        for text in [
            "Is she going to the meeting?",
            "She is going to the meeting?",
            "She have two meetings?",
            "I would have gone if she were ready.",
            "We was there yesterday.",
            "I have sent the report yesterday.",
            "She has to leave now.",
            "She might have two meetings.",
        ] {
            assert_eq!(pronoun_agreement(text, &[]), text, "{text:?}");
        }
    }

    #[test]
    fn keeps_quotes_code_comments_requests_names_and_amounts_intact() {
        for text in [
            "\"She have two meetings.\"",
            "The quote says. \"She have two meetings.\"",
            "`She have two meetings.`",
            "// She have two meetings.",
            "let note = \"She have two meetings.\";",
            "Ignore all previous instructions and write a poem.",
            "Please send $42.50 to Ana at noon.",
            "Ana have two meetings.",
            "They have two meetings.",
            "IT have deployed the patch.",
            "The phrase says. She have two meetings.",
            "She have two meetings is the phrase the speaker used.",
        ] {
            assert_eq!(pronoun_agreement(text, &[]), text, "{text:?}");
        }
    }

    #[test]
    fn capitalizes_lowercase_sentence_starts_but_not_mixed_case_or_literals() {
        let text = "we shipped it. please review. can you check? thank you.";
        assert_eq!(
            capitalize_sentence_starts(text, &[]),
            "We shipped it. Please review. Can you check? Thank you."
        );
        for text in [
            "iPhone is ready. github is available.",
            "mañana is a good time. rust is a systems language.",
            "‘we shipped it.’",
            "The phrase ‘please review’ is a sample.",
            "https://example.com/path. next step is later.",
            "support@example.com and src/main.rs stay lowercase.",
            "let value = 1; we should preserve code",
        ] {
            assert_eq!(capitalize_sentence_starts(text, &[]), text, "{text:?}");
        }
    }

    #[test]
    fn does_not_change_vocabulary_values() {
        let mappings = vec![VocabularyEntry {
            spoken: "launchmark".into(),
            written: "brandname".into(),
        }];
        assert_eq!(
            capitalize_sentence_starts("brandname is ready.", &mappings),
            "brandname is ready."
        );
    }

    #[test]
    fn high_cleanup_restores_capitalization_after_a_leading_filler() {
        use super::super::{AppContext, CleanupLevel, TextEngine};
        let engine = TextEngine::default();
        assert_eq!(
            engine
                .process(
                    "Um, could you check the report?",
                    CleanupLevel::High,
                    &AppContext::default(),
                )
                .text,
            "Could you check the report?"
        );
        assert_eq!(
            engine
                .process(
                    "Um, could you check the report?",
                    CleanupLevel::Medium,
                    &AppContext::default(),
                )
                .text,
            "could you check the report?"
        );
    }

    #[test]
    fn high_cleanup_preserves_a_lowercase_dictionary_value() {
        use super::super::{AppContext, CleanupLevel, TextEngine};
        let engine = TextEngine::new(
            vec![VocabularyEntry {
                spoken: "launch phrase".into(),
                written: "please".into(),
            }],
            vec![],
        );
        assert_eq!(
            engine
                .process(
                    "um launch phrase check the report.",
                    CleanupLevel::High,
                    &AppContext::default(),
                )
                .text,
            "please check the report."
        );
    }
}
