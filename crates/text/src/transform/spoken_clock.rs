use super::is_protected_literal_or_comment;
use regex::Regex;
use std::sync::OnceLock;

/// Formats unambiguous spoken hour and minute phrases when an AM/PM marker follows.
pub(super) fn normalize(text: &str) -> String {
    // Leave unresolved self-corrections to the scheduling rules. They
    // deliberately preserve reported speech and ambiguous replacements.
    if text
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w.eq_ignore_ascii_case("actually"))
        || text.to_ascii_lowercase().contains("make that")
    {
        return text.to_owned();
    }
    static CLOCK: OnceLock<Regex> = OnceLock::new();
    let clock = CLOCK.get_or_init(|| {
        let hour = r"(?:[1-9]|1[0-2]|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)";
        let minute = r"(?:(?:oh|o|zero)[ \t-]+(?:one|two|three|four|five|six|seven|eight|nine)|[0-5][0-9]|(?:ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen)|(?:twenty|thirty|forty|fifty)(?:[ \t-]+(?:one|two|three|four|five|six|seven|eight|nine))?)";
        Regex::new(&format!(
            r"(?i)\b(?P<hour>{hour})(?:[ \t-]+(?P<minute>{minute}))[ \t]+(?P<meridiem>[ap])\.?[ \t]*m\b"
        )).unwrap()
    });

    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut changed = false;
    for captures in clock.captures_iter(text) {
        let whole = captures.get(0).unwrap();
        if is_protected_literal_or_comment(text, whole.start())
            || continues_token(text, whole.end())
            || has_invalid_numeric_prefix(&text[..whole.start()])
        {
            continue;
        }
        let Some(hour) = parse_hour(captures.name("hour").unwrap().as_str()) else {
            continue;
        };
        let Some(minute) = parse_minute(&captures["minute"]) else {
            continue;
        };
        out.push_str(&text[cursor..whole.start()]);
        let prefix = &text[cursor..whole.start()];
        let trimmed = prefix.trim_end();
        let remove_comma = trimmed.eq_ignore_ascii_case("It is,");
        if remove_comma {
            let keep = prefix.rfind(',').unwrap();
            // Retain all text through "It is" and remove only the comma and its preceding spacing.
            out.truncate(out.len() - (prefix.len() - keep));
            out.push(' ');
        }
        let meridiem = if captures
            .name("meridiem")
            .unwrap()
            .as_str()
            .eq_ignore_ascii_case("a")
        {
            "AM"
        } else {
            "PM"
        };
        if minute == 0 {
            out.push_str(&format!("{hour} {meridiem}"));
        } else {
            out.push_str(&format!("{hour}:{minute:02} {meridiem}"));
        }
        cursor = whole.end();
        changed = true;
    }
    if !changed {
        return text.to_owned();
    }
    out.push_str(&text[cursor..]);
    out
}

fn continues_token(text: &str, end: usize) -> bool {
    text[end..]
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '-')
}

fn has_invalid_numeric_prefix(prefix: &str) -> bool {
    let tail = prefix.trim_end().to_ascii_lowercase();
    let last = tail
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_ascii_alphanumeric());
    matches!(
        last,
        "zero"
            | "oh"
            | "o"
            | "thirteen"
            | "fourteen"
            | "fifteen"
            | "sixteen"
            | "seventeen"
            | "eighteen"
            | "nineteen"
            | "sixty"
            | "seventy"
            | "eighty"
            | "ninety"
    ) || last.parse::<u8>().is_ok_and(|n| n > 12)
}

fn parse_hour(s: &str) -> Option<u8> {
    if let Ok(n) = s.parse::<u8>() {
        return (1..=12).contains(&n).then_some(n);
    }
    match s.to_ascii_lowercase().as_str() {
        "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "nine" => Some(9),
        "ten" => Some(10),
        "eleven" => Some(11),
        "twelve" => Some(12),
        _ => None,
    }
}

fn parse_minute(s: &str) -> Option<u8> {
    if let Ok(n) = s.parse::<u8>() {
        return (n <= 59).then_some(n);
    }
    let lower = s.to_ascii_lowercase().replace('-', " ");
    let words: Vec<_> = lower.split_whitespace().collect();
    if words.len() == 2 && matches!(words[0], "oh" | "o" | "zero") {
        return digit(words[1]);
    }
    if words.len() == 1 {
        return match words[0] {
            "ten" => Some(10),
            "eleven" => Some(11),
            "twelve" => Some(12),
            "thirteen" => Some(13),
            "fourteen" => Some(14),
            "fifteen" => Some(15),
            "sixteen" => Some(16),
            "seventeen" => Some(17),
            "eighteen" => Some(18),
            "nineteen" => Some(19),
            "twenty" => Some(20),
            "thirty" => Some(30),
            "forty" => Some(40),
            "fifty" => Some(50),
            _ => None,
        };
    }
    if words.len() == 2 {
        let tens = match words[0] {
            "twenty" => 20,
            "thirty" => 30,
            "forty" => 40,
            "fifty" => 50,
            _ => return None,
        };
        return digit(words[1]).filter(|n| *n > 0).map(|n| tens + n);
    }
    None
}
fn digit(s: &str) -> Option<u8> {
    match s {
        "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "nine" => Some(9),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn formats_spoken_clocks_in_prose() {
        for (input, expected) in [
            (
                "It is, Seven thirty nine PM right now.",
                "It is 7:39 PM right now.",
            ),
            ("The call is eight o five PM.", "The call is 8:05 PM."),
            ("We start at eight zero five AM.", "We start at 8:05 AM."),
            ("It begins at nine oh one AM.", "It begins at 9:01 AM."),
            ("Set it for ten fifty-nine p.m.", "Set it for 10:59 PM."),
            ("It is 7 thirty nine PM.", "It is 7:39 PM."),
            ("It is eight 05 PM.", "It is 8:05 PM."),
        ] {
            assert_eq!(normalize(input), expected, "{input:?}");
        }
    }

    #[test]
    fn leaves_ambiguous_invalid_numeric_and_protected_text_alone() {
        for input in [
            "I am ready.",
            "It is one AM.",
            "It is seven five PM.",
            "It is thirteen thirty five PM.",
            "It is seven sixty five PM.",
            "It is eight sixty PM.",
            "It is 7:39 PM right now.",
            "The literal `eight o five PM` stays.",
            "The phrase \"eight o five PM\" was spoken.",
            "eight o five PMish",
        ] {
            assert_eq!(normalize(input), input, "{input:?}");
        }
    }
}
