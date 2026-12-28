use regex::Regex;
use std::sync::OnceLock;

/// Formats phone numbers only when a nearby phrase clearly identifies one.
pub(super) fn normalize(text: &str) -> String {
    static CUE: OnceLock<Regex> = OnceLock::new();
    let cue = CUE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:phone(?: number)?(?: is)?|mobile(?: number)?(?: is)?|call(?: me)?(?: at)?|text(?: me)?(?: at)?|reach me at|my number is|the number is|contact number is)\b[ \t]*[:,-]?[ \t]*").unwrap()
    });
    let mut out = String::with_capacity(text.len());
    let mut end = 0;
    for found in cue.find_iter(text) {
        if super::is_protected_literal_or_comment(text, found.start()) {
            continue;
        }
        let tail = &text[found.end()..];
        let Some((consumed, digits)) = parse_number(tail) else {
            continue;
        };
        let Some(formatted) = format_number(&digits) else {
            continue;
        };
        if found.start() < end {
            continue;
        }
        out.push_str(&text[end..found.end()]);
        out.push_str(&formatted);
        end = found.end() + consumed;
    }
    if end == 0 {
        return text.to_owned();
    }
    out.push_str(&text[end..]);
    out
}

fn parse_number(text: &str) -> Option<(usize, String)> {
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    let token = TOKEN.get_or_init(|| Regex::new(r"(?i)\+|\d+|[a-z]+|[().,-]").unwrap());
    let mut digits = String::new();
    let mut consumed = 0;
    let mut duplicate = 1;
    let mut expect_digit = false;
    let mut started = false;
    let mut last = 0;
    for m in token.find_iter(text) {
        if !text[last..m.start()]
            .chars()
            .all(|c| matches!(c, ' ' | '\t'))
        {
            break;
        }
        last = m.end();
        if digits.len() > 12 {
            return None;
        }
        if !text[..m.start()].chars().all(char::is_whitespace) && !started {
            return None;
        }
        let s = m.as_str().to_ascii_lowercase();
        let value = match s.as_str() {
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
        };
        if s == "+" || s == "plus" {
            if started || !digits.is_empty() {
                break;
            }
            started = true;
            continue;
        }
        if s == "double" || s == "triple" {
            if expect_digit {
                break;
            }
            duplicate = if s == "double" { 2 } else { 3 };
            expect_digit = true;
            started = true;
            continue;
        }
        if let Some(v) = value {
            digits.push_str(&v.repeat(duplicate));
            duplicate = 1;
            expect_digit = false;
            started = true;
            consumed = m.end();
            continue;
        }
        if s.bytes().all(|b| b.is_ascii_digit()) && !s.is_empty() {
            if expect_digit {
                break;
            }
            digits.push_str(&s);
            started = true;
            consumed = m.end();
            continue;
        }
        if s == "(" && !started {
            started = true;
            continue;
        }
        if matches!(s.as_str(), "(" | ")" | "." | "," | "-") && started {
            continue;
        }
        break;
    }
    if expect_digit || digits.len() < 10 || digits.len() > 12 {
        return None;
    }
    // Do not consume a prefix of a longer digit sequence.
    if text[consumed..]
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric())
    {
        return None;
    }
    Some((consumed, digits))
}

fn format_number(digits: &str) -> Option<String> {
    match digits.len() {
        10 => Some(format!(
            "{}-{}-{}",
            &digits[..3],
            &digits[3..6],
            &digits[6..]
        )),
        11 if digits.starts_with('1') => Some(format!(
            "+1 {}-{}-{}",
            &digits[1..4],
            &digits[4..7],
            &digits[7..]
        )),
        12 if digits.starts_with("91") => Some(format!("+91 {} {}", &digits[2..7], &digits[7..])),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn formats_us_indian_and_spoken_numbers() {
        assert_eq!(
            normalize("Call me at 415.555.2671."),
            "Call me at 415-555-2671."
        );
        assert_eq!(
            normalize("Phone number is +1 (415) 555-2671"),
            "Phone number is +1 415-555-2671"
        );
        assert_eq!(
            normalize("Text me at +91 98765 43210."),
            "Text me at +91 98765 43210."
        );
        assert_eq!(
            normalize("Mobile number is nine eight seven six five four three two one oh."),
            "Mobile number is 987-654-3210."
        );
        assert_eq!(
            normalize("Call me at four one five, double five five, two six seven one."),
            "Call me at 415-555-2671."
        );
    }

    #[test]
    fn leaves_unrelated_quoted_and_incomplete_numbers_untouched() {
        for s in [
            "The build ID is 4155552671.",
            "Say \"call me at 4155552671\" as an example.",
            "Call me at 415 555.",
            "Call me at 415555267199.",
            "Call me at four one five tomorrow.",
        ] {
            assert_eq!(normalize(s), s, "{s:?}");
        }
    }
}
