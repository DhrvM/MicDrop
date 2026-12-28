//! Format spoken addresses without changing case-sensitive URL paths.
use super::is_protected_literal_or_comment;
use regex::Regex;
use std::sync::OnceLock;

fn address_pattern() -> &'static Regex {
    static ADDRESS: OnceLock<Regex> = OnceLock::new();
    ADDRESS.get_or_init(|| {
        // Prefer sequences of individually dictated characters to a single
        // word. Never concatenate arbitrary prose before "at".
        let chars = r"[a-z0-9](?:[ \t]+[a-z0-9]\b)+";
        let name = format!(r"(?:{chars}|[a-z0-9]+)(?:[ \t]+(?:zero|one|two|three|four|five|six|seven|eight|nine)\b)*");
        let local =
            format!(r"{name}(?:(?:[._+-]|[ \t]+(?:dot|plus(?:[ \t]+(?:sign|symbol))?|\+|underscore|hyphen)[ \t]+){name})*");
        let dot = r"(?:\.|[ \t]+dot[ \t]+)";
        let host = format!(
            r"(?:{chars}|[a-z0-9-]+(?:[ \t]+[a-z0-9-]+)??)(?:{dot}(?:{chars}|[a-z0-9-]+))+"
        );
        Regex::new(&format!(
            r"(?i)\b(?P<local>{local})(?P<at>[ \t]*@[ \t]*|[ \t]+at[ \t]+)(?P<domain>{host})\b"
        ))
        .unwrap()
    })
}

fn valid_host(host: &str) -> bool {
    host.rsplit('.')
        .next()
        .is_some_and(|s| s.len() >= 2 && s.bytes().all(|c| c.is_ascii_alphabetic()))
        && host
            .split('.')
            .all(|s| !s.is_empty() && !s.starts_with('-') && !s.ends_with('-'))
}

pub(super) fn normalize(text: &str) -> String {
    let mut result = String::new();
    let mut end = 0;
    for parts in address_pattern().captures_iter(text) {
        let m = parts.get(0).unwrap();
        let prefix = &text[..m.start()];
        let suffix = &text[m.end()..];
        if is_protected_literal_or_comment(text, m.start())
            || prefix.ends_with(['@', '/', '.', '+', '-'])
            || suffix.starts_with(['@', '/', '+', '-'])
            || suffix
                .strip_prefix('.')
                .and_then(|s| s.chars().next())
                .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        let local = spoken_part(&parts["local"], true);
        let host = spoken_part(&parts["domain"], false);
        if !valid_host(&host) {
            continue;
        }
        if !parts["at"].contains('@')
            && !local.contains(['.', '+', '_', '-'])
            && !parts["local"].contains(' ')
        {
            let cue = prefix.trim_end().to_ascii_lowercase();
            if ![
                "email",
                "email to",
                "email is",
                "email address is",
                "e-mail to",
            ]
            .iter()
            .any(|s| cue.ends_with(s))
            {
                continue;
            }
        }
        result.push_str(&text[end..m.start()]);
        result.push_str(&local);
        result.push('@');
        result.push_str(&host);
        end = m.end();
    }
    result.push_str(&text[end..]);
    urls(&result)
}

fn urls(text: &str) -> String {
    static URL: OnceLock<Regex> = OnceLock::new();
    let pattern=URL.get_or_init(||{
        let label=r"(?:[a-z0-9](?:[ \t]+[a-z0-9]\b)+|[a-z0-9-]+)";
        Regex::new(&format!(r"(?i)\b(?:(?P<scheme>https?|ftp)(?:://|[ \t]+colon[ \t]+slash[ \t]+slash[ \t]+))?(?P<host>{label}(?:(?:\.|[ \t]+dot[ \t]+){label})+)\b(?P<path>(?:[ \t]+slash[ \t]+(?:spelled[ \t]+[a-z0-9](?:[ \t]+[a-z0-9]\b)+|[a-z0-9._~%!$&'()*+,;=:@/?#-]+))*)")).unwrap()
    });
    let mut out = String::new();
    let mut cursor = 0;
    for cap in pattern.captures_iter(text) {
        let m = cap.get(0).unwrap();
        let prefix = &text[..m.start()];
        if prefix.ends_with(['@', '/', '.', '+', '-'])
            || is_protected_literal_or_comment(text, m.start())
        {
            continue;
        }
        let host = spoken_part(&cap["host"], false);
        if !valid_host(&host) {
            continue;
        }
        let cue = prefix.trim_end().to_ascii_lowercase();
        if cap.name("scheme").is_none()
            && !host.starts_with("www.")
            && ![
                "visit",
                "go to",
                "open",
                "website is",
                "url is",
                "browse",
                "link is",
            ]
            .iter()
            .any(|s| cue.ends_with(s))
            && !(prefix.is_empty()
                && cap["host"].contains(' ')
                && ["com", "org", "net", "io", "ai", "dev", "co", "in"]
                    .contains(&host.rsplit('.').next().unwrap_or("")))
        {
            continue;
        }
        out.push_str(&text[cursor..m.start()]);
        if let Some(scheme) = cap.name("scheme") {
            out.push_str(&scheme.as_str().to_ascii_lowercase());
            out.push_str("://");
        }
        out.push_str(&host);
        let mut path = cap["path"].split_whitespace().peekable();
        while path.next().is_some() {
            let Some(segment) = path.next() else { break };
            out.push('/');
            if segment.eq_ignore_ascii_case("spelled") && path.peek().is_some_and(|s| s.len() == 1)
            {
                while let Some(letter) = path.next_if(|s| s.len() == 1) {
                    out.push_str(&letter.to_ascii_lowercase());
                }
            } else {
                out.push_str(segment);
            }
        }
        cursor = m.end();
    }
    out.push_str(&text[cursor..]);
    out
}

fn spoken_part(part: &str, local: bool) -> String {
    if !part.contains([' ', '\t']) {
        return part.to_ascii_lowercase();
    }
    let mut out = String::new();
    let mut words = part.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let lower = word.to_ascii_lowercase();
        out.push_str(match lower.as_str() {
            "dot" => ".",
            "plus" if local => {
                if words.peek().is_some_and(|w| {
                    w.eq_ignore_ascii_case("sign") || w.eq_ignore_ascii_case("symbol")
                }) && words.clone().nth(1).is_some()
                {
                    words.next();
                }
                "+"
            }
            "underscore" if local => "_",
            "hyphen" if local => "-",
            _ if local => spoken_digit(word).unwrap_or(&lower),
            _ => &lower,
        });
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
            "Email alex.shah@examplelabs.com."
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

    #[test]
    fn lowercases_addresses_and_normalizes_spoken_urls() {
        assert_eq!(
            normalize("Email Alex dot Shah at Example Labs dot COM."),
            "Email alex.shah@examplelabs.com."
        );
        assert_eq!(
            normalize("Email user dot one at GMAIL dot COM"),
            "Email user.1@gmail.com"
        );
        assert_eq!(
            normalize("Visit HTTPS colon slash slash Example dot COM slash MyPath"),
            "Visit https://example.com/MyPath"
        );
    }

    #[test]
    fn lowercases_literal_addresses_and_spelled_domains() {
        assert_eq!(
            normalize("Send an email to Alex.Smith@EXAMPLE.com."),
            "Send an email to alex.smith@example.com."
        );
        assert_eq!(
            normalize("Email A L E X dot S at E X A M P L E dot C O M."),
            "Email alex.s@example.com."
        );
        assert_eq!(
            normalize("Visit E X A M P L E dot com slash Start."),
            "Visit example.com/Start."
        );
        assert_eq!(
            normalize("HTTPS://Example.COM/Start?Key=Value"),
            "https://example.com/Start?Key=Value"
        );
    }
}
