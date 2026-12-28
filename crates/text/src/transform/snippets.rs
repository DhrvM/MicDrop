use super::{is_command_discussion, is_protected_literal_or_comment};
use crate::{Snippet, VocabularyEntry};
use regex::Regex;
use std::sync::OnceLock;

const MAX_INLINE_EXPANSIONS: usize = 32;
const MAX_INLINE_BODY_BYTES: usize = 1024 * 1024;

/// Replaces explicit inline snippet commands with opaque tokens. The caller
/// restores the bodies only after all prose transforms have completed.
pub(super) fn protect_inline(
    raw: &str,
    snippets: &[Snippet],
    mappings: &[VocabularyEntry],
) -> (String, Vec<(String, String)>) {
    if snippets.is_empty() {
        return (raw.to_owned(), Vec::new());
    }
    static COMMAND: OnceLock<Regex> = OnceLock::new();
    static NESTED: OnceLock<Regex> = OnceLock::new();
    let command = COMMAND.get_or_init(|| {
        Regex::new(r"(?i)\binsert[ \t]+snippet\b([\s\S]*?)\b(?:finish|end)[ \t]+snippet\b").unwrap()
    });
    let nested = NESTED.get_or_init(|| {
        Regex::new(r"(?i)\b(?:insert[ \t]+snippet|(?:finish|end)[ \t]+snippet)\b").unwrap()
    });
    let mut text = String::with_capacity(raw.len());
    let mut replacements = Vec::new();
    let mut body_bytes = 0usize;
    let mut end = 0;
    for found in command.captures_iter(raw) {
        let whole = found.get(0).unwrap();
        if is_protected_literal_or_comment(raw, whole.start())
            || is_question_discussion(raw, whole.start())
            || is_reported_command(raw, whole.start())
            || (is_command_discussion(raw, whole.start())
                && !is_polite_imperative(raw, whole.start()))
        {
            continue;
        }
        let Some(name) = found.get(1) else { continue };
        let mut name_text = name
            .as_str()
            .trim_matches(|c: char| c == ',' || c == '.' || c.is_ascii_whitespace());
        // ASR punctuation may sit at the boundary between marker words and the
        // trigger. It is syntax here, while punctuation after the closing marker
        // remains in the surrounding prose.
        name_text = name_text.trim_matches(|c: char| c == ',' || c == '.');
        if name_text.is_empty() || nested.is_match(name_text) {
            continue;
        }
        let Some(snippet) = snippets
            .iter()
            .find(|s| normalized(&s.trigger) == normalized(name_text))
        else {
            continue;
        };
        let Some(next_body_bytes) = body_bytes.checked_add(snippet.body.len()) else {
            continue;
        };
        if replacements.len() >= MAX_INLINE_EXPANSIONS || next_body_bytes > MAX_INLINE_BODY_BYTES {
            continue;
        }
        text.push_str(&raw[end..whole.start()]);
        let mut token = format!("\u{e000}MICDROP_SNIPPET_{}\u{e001}", replacements.len());
        while raw.contains(&token)
            || replacements.iter().any(|(old, _)| old == &token)
            || snippets
                .iter()
                .any(|s| s.body.contains(&token) || s.trigger.contains(&token))
            || mappings
                .iter()
                .any(|m| m.spoken.contains(&token) || m.written.contains(&token))
        {
            token.push('\u{e002}');
        }
        text.push_str(&token);
        replacements.push((token, snippet.body.clone()));
        body_bytes = next_body_bytes;
        end = whole.end();
    }
    text.push_str(&raw[end..]);
    (text, replacements)
}

pub(super) fn restore(text: &str, replacements: &[(String, String)]) -> String {
    if replacements.is_empty() {
        return text.to_owned();
    }
    let mut result = String::with_capacity(text.len());
    let mut cursor = 0;
    while cursor < text.len() {
        if let Some((token, body)) = replacements
            .iter()
            .find(|(token, _)| text[cursor..].starts_with(token))
        {
            result.push_str(body);
            cursor += token.len();
        } else {
            let c = text[cursor..].chars().next().unwrap();
            result.push(c);
            cursor += c.len_utf8();
        }
    }
    result
}

fn normalized(value: &str) -> String {
    value
        .split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn is_polite_imperative(text: &str, byte_index: usize) -> bool {
    let prefix =
        text[..byte_index].trim_end_matches(|c: char| c.is_whitespace() || ",:;".contains(c));
    let sentence_start = prefix.rfind(['.', '!', '?', '\n']).map_or(0, |i| i + 1);
    prefix[sentence_start..]
        .trim()
        .eq_ignore_ascii_case("please")
}

fn is_question_discussion(text: &str, byte_index: usize) -> bool {
    let prefix =
        text[..byte_index].trim_end_matches(|c: char| c.is_whitespace() || ",:;".contains(c));
    let sentence_start = prefix.rfind(['.', '!', '?', '\n']).map_or(0, |i| i + 1);
    let lead = prefix[sentence_start..].trim().to_lowercase();
    static QUESTION: OnceLock<Regex> = OnceLock::new();
    QUESTION
        .get_or_init(|| {
            Regex::new(
                r"(?i)^(?:(?:what|how|why)\s+(?:does|do|is|are|can|could|should|would|will|did)|(?:can|could|should|would|will|does|do)\s+(?:i|you|we|they|he|she|it)|(?:what|how|why))(?:\s|$)",
            )
            .unwrap()
        })
        .is_match(&lead)
}

fn is_reported_command(text: &str, byte_index: usize) -> bool {
    let prefix =
        text[..byte_index].trim_end_matches(|c: char| c.is_whitespace() || ",:;".contains(c));
    let sentence_start = prefix.rfind(['.', '!', '?', '\n']).map_or(0, |i| i + 1);
    let tail = prefix[sentence_start..].trim();
    static REPORTED: OnceLock<Regex> = OnceLock::new();
    REPORTED
        .get_or_init(|| {
            Regex::new(r"(?i)\b(?:heard|read|reads|wrote|writes|said|says|say|mention(?:ed|s)?|asked)\b(?:\s+\w+){0,3}\s*$").unwrap()
        })
        .is_match(tail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(body: &str) -> Snippet {
        Snippet {
            trigger: "office address".into(),
            body: body.into(),
        }
    }

    #[test]
    fn expansion_limits_leave_excess_commands_literal() {
        let snippets = vec![snippet("x")];
        let command = "insert snippet office address end snippet";
        let raw = std::iter::repeat_n(command, MAX_INLINE_EXPANSIONS + 1)
            .collect::<Vec<_>>()
            .join(" ");
        let (protected, replacements) = protect_inline(&raw, &snippets, &[]);
        assert_eq!(replacements.len(), MAX_INLINE_EXPANSIONS);
        assert!(protected.contains(command));
    }

    #[test]
    fn oversized_body_is_not_cloned_or_expanded() {
        let snippets = vec![snippet(&"x".repeat(MAX_INLINE_BODY_BYTES + 1))];
        let raw = "insert snippet office address end snippet";
        let (protected, replacements) = protect_inline(raw, &snippets, &[]);
        assert_eq!(protected, raw);
        assert!(replacements.is_empty());
    }

    #[test]
    fn restore_does_not_expand_tokens_inside_bodies() {
        let first = "\u{e000}MICDROP_SNIPPET_1\u{e001}";
        let second = "\u{e000}MICDROP_SNIPPET_2\u{e001}";
        let text = format!("{first}{second}");
        let restored = restore(
            &text,
            &[
                (first.into(), second.into()),
                (second.into(), "body".into()),
            ],
        );
        assert_eq!(restored, format!("{second}body"));
    }

    #[test]
    fn protects_common_question_leads() {
        let command = "insert snippet office address end snippet";
        for prefix in [
            "What does ",
            "How can ",
            "Why should ",
            "Can you ",
            "Should we ",
            "Would it ",
        ] {
            let raw = format!("{prefix}{command} mean?");
            let (_, replacements) = protect_inline(&raw, &[snippet("x")], &[]);
            assert!(replacements.is_empty(), "{raw}");
        }
    }

    #[test]
    fn accepts_finish_or_end_but_not_and_as_the_closing_marker() {
        let snippets = [snippet("x")];
        for closing in ["finish snippet", "end snippet"] {
            let raw = format!("insert snippet office address {closing}");
            let (_, replacements) = protect_inline(&raw, &snippets, &[]);
            assert_eq!(replacements.len(), 1, "{raw}");
        }
        let raw = "insert snippet office address and snippet";
        let (_, replacements) = protect_inline(raw, &snippets, &[]);
        assert!(replacements.is_empty());
    }
}
