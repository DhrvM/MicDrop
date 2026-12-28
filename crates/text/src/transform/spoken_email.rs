//! Normalize clearly dictated email addresses in prose.

use regex::Regex;
use std::sync::OnceLock;

fn address_pattern() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        let local = r"[a-z0-9]+(?:(?:[._+-]|[ \t]+(?:dot|plus|underscore|hyphen)[ \t]+)[a-z0-9]+)*";
        let domain = r"(?:[a-z0-9-]+(?:\.[a-z0-9-]+)+|[a-z0-9-]+(?:[ \t]+[a-z0-9-]+)??(?:[ \t]+dot[ \t]+[a-z0-9-]+)+)";
        Regex::new(&format!(r"(?i)\b(?P<local>{local})[ \t]+at[ \t]+(?P<domain>{domain})\b")).unwrap()
    })
}

/// Only join a plain username with an explicit email cue. A separated
/// username is already strong evidence, including mixed spoken/literal forms.
pub(super) fn normalize(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut end = 0;
    for parts in address_pattern().captures_iter(text) {
        let matched = parts.get(0).unwrap();
        let prefix = &text[..matched.start()];
        let suffix = &text[matched.end()..];
        if super::is_protected_literal_or_comment(text, matched.start())
            || prefix.ends_with(['@', '/', '.', '+', '-'])
            || suffix.starts_with(['@', '/', '+', '-'])
            || suffix
                .strip_prefix('.')
                .and_then(|s| s.chars().next())
                .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        let local = spoken_part(&parts["local"]);
        if !local.contains(['.', '+', '_', '-']) {
            let cue = prefix.trim_end().to_ascii_lowercase();
            if ![
                "email",
                "email to",
                "email is",
                "email address is",
                "e-mail to",
            ]
            .iter()
            .any(|intro| cue.ends_with(intro))
            {
                continue;
            }
        }
        let domain = spoken_part(&parts["domain"]);
        if !domain
            .rsplit('.')
            .next()
            .is_some_and(|s| s.len() >= 2 && s.bytes().all(|b| b.is_ascii_alphabetic()))
            || domain
                .split('.')
                .any(|s| s.starts_with('-') || s.ends_with('-'))
        {
            continue;
        }
        result.push_str(&text[end..matched.start()]);
        result.push_str(&local);
        result.push('@');
        result.push_str(&domain);
        end = matched.end();
    }
    result.push_str(&text[end..]);
    result
}

fn spoken_part(part: &str) -> String {
    let mut out = String::new();
    let mut words = part.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let separator = match word.to_ascii_lowercase().as_str() {
            "dot" => Some('.'),
            "plus" => Some('+'),
            "underscore" => Some('_'),
            "hyphen" => Some('-'),
            _ => None,
        };
        if let Some(separator) = separator {
            if !out.is_empty() && words.peek().is_some() {
                out.push(separator);
            }
        } else {
            out.push_str(spoken_digit(word).unwrap_or(word));
        }
    }
    out
}

fn spoken_digit(word: &str) -> Option<&'static str> {
    match word.to_ascii_lowercase().as_str() {
        "zero" | "oh" => Some("0"),
        "one" => Some("1"),
        "two" => Some("2"),
        "three" => Some("3"),
        "four" => Some("4"),
        "five" => Some("5"),
        "six" => Some("6"),
        "seven" => Some("7"),
        "eight" => Some("8"),
        "nine" => Some("9"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn normalizes_clear_spoken_addresses() {
        assert_eq!(
            normalize("Email Alex dot Shah at Example Labs dot com."),
            "Email Alex.Shah@ExampleLabs.com."
        );
        assert_eq!(
            normalize("Send an email to alex.smith at example.com."),
            "Send an email to alex.smith@example.com."
        );
        assert_eq!(
            normalize("my email is alex dot smith at example dot com"),
            "my email is alex.smith@example.com"
        );
        assert_eq!(
            normalize("my email is alex at example dot com"),
            "my email is alex@example.com"
        );
        assert_eq!(
            normalize("my email is alex plus team underscore two at example dot com"),
            "my email is alex+team_2@example.com"
        );
        assert_eq!(
            normalize("my email is alex hyphen smith at example dot com"),
            "my email is alex-smith@example.com"
        );
    }

    #[test]
    fn leaves_ordinary_or_literal_text_alone() {
        for text in [
            "We can meet at the cafe tomorrow.",
            "Say \"alex dot smith at example dot com\" aloud.",
            "Visit https://example.com/alex at home.",
            "Contact alex@example.com for help.",
            "The phrase \"email is alex dot smith at example dot com\" was quoted.",
        ] {
            assert_eq!(normalize(text), text);
        }
    }
}
