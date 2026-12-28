//! Render numbers with explicit currency, percentage and measurement cues.
use super::{is_protected_literal_or_comment, spoken_math::parse_operand};
use regex::Regex;
use std::sync::OnceLock;

pub(super) fn normalize(text: &str) -> String {
    static TOKENS: OnceLock<Regex> = OnceLock::new();
    let tokens: Vec<_> = TOKENS
        .get_or_init(|| Regex::new(r"\S+").unwrap())
        .find_iter(text)
        .collect();
    let mut result = String::new();
    let mut cursor = 0;
    let mut first = 0usize;
    for (i, token) in tokens.iter().enumerate() {
        let unit = token
            .as_str()
            .trim_end_matches(['.', ',', '!', '?', ':', ';']);
        if let Some(amount) = unit.strip_prefix('₹') {
            if amount.starts_with(|c: char| c.is_ascii_digit())
                && !is_protected_literal_or_comment(text, token.start())
            {
                if let Some(value) = parse_amount(amount) {
                    result.push_str(&text[cursor..token.start()]);
                    result.push('₹');
                    result.push_str(&group_indian(&value));
                    cursor = token.start() + unit.len();
                    first = i + 1;
                    continue;
                }
            }
        }
        let suffix = match unit.to_ascii_lowercase().as_str() {
            "dollar" | "dollars" | "usd" => "$",
            "rupee" | "rupees" | "inr" => "₹",
            "euro" | "euros" => "€",
            "percent" => "%",
            "kilograms" | "kilogram" | "kg" | "grams" | "meters" | "miles" | "hours"
            | "minutes" | "seconds" | "items" | "boxes" | "apples" => "",
            _ => continue,
        };
        for start in &tokens[first.max(i.saturating_sub(16))..i] {
            let offset = start.start();
            let source = &text[offset..token.start()];
            if source.contains(['\n', '\r']) {
                continue;
            }
            let amount = source.trim_end();
            let amount = amount.strip_prefix(suffix).unwrap_or(amount).trim_start();
            let Some(value) = parse_amount(amount) else {
                continue;
            };
            let before = text[..offset].trim_end().to_ascii_lowercase();
            if before
                .split_whitespace()
                .next_back()
                .is_some_and(|last| parse_operand(&[last]).is_some())
                || is_protected_literal_or_comment(text, offset)
                || ["i mean", "make that", "actually", "point"]
                    .iter()
                    .any(|cue| before.ends_with(cue))
            {
                break;
            }
            result.push_str(&text[cursor..offset]);
            match suffix {
                "%" => result.push_str(&format!("{value}%")),
                "" => result.push_str(&format!("{value} {unit}")),
                "₹" if !value.contains(' ') => {
                    result.push_str(&format!("₹{}", group_indian(&value)))
                }
                _ => result.push_str(&format!("{suffix}{value}")),
            }
            cursor = token.start() + unit.len();
            first = i + 1;
            break;
        }
    }
    result.push_str(&text[cursor..]);
    result
}

fn parse_amount(amount: &str) -> Option<String> {
    if amount.starts_with('-') || amount.ends_with('-') || amount.contains("--") {
        return None;
    }
    let lower = amount.to_ascii_lowercase().replace('-', " ");
    let mut words: Vec<_> = lower.split_whitespace().collect();
    let scale = match words.last().copied()? {
        "million" | "billion" | "trillion" if words.len() > 1 => words.pop(),
        _ => None,
    };
    let mut value = if let Some(point) = words.iter().position(|w| *w == "point") {
        if words.len() <= point + 1 {
            return None;
        }
        let mut number = format!("{}.", parse_operand(&words[..point])?);
        for digit in &words[point + 1..] {
            let n = parse_operand(&[digit])?;
            if n > 9 {
                return None;
            }
            number.push(char::from_digit(n as u32, 10)?);
        }
        number
    } else if words.len() == 1 && words[0].as_bytes().first()?.is_ascii_digit() {
        static NUMBER: OnceLock<Regex> = OnceLock::new();
        if !NUMBER.get_or_init(||Regex::new(r"^(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+|[0-9]{1,2}(?:,[0-9]{2})+,[0-9]{3})(?:\.[0-9]+)?$").unwrap()).is_match(words[0]) {return None;}
        words[0].replace(',', "")
    } else if let [n, unit @ ("lakh" | "lakhs" | "crore" | "crores")] = words.as_slice() {
        let n = parse_operand(&[n])?;
        n.checked_mul(if unit.starts_with("lakh") {
            100_000
        } else {
            10_000_000
        })?
        .to_string()
    } else {
        parse_operand(&words)?.to_string()
    };
    if let Some(unit) = scale {
        value.push(' ');
        value.push_str(unit);
    }
    Some(value)
}

fn group_indian(value: &str) -> String {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let chars: Vec<char> = whole.chars().collect();
    let mut out = String::new();
    if chars.len() > 3 {
        let head = &chars[..chars.len() - 3];
        for (i, c) in head.iter().enumerate() {
            if i > 0 && (head.len() - i).is_multiple_of(2) {
                out.push(',');
            }
            out.push(*c);
        }
        out.push(',');
        out.extend(&chars[chars.len() - 3..]);
    } else {
        out.push_str(whole);
    }
    if !fraction.is_empty() {
        out.push('.');
        out.push_str(fraction);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::normalize;
    #[test]
    fn formats_money_percent_and_quantities() {
        assert_eq!(normalize("one lakh fifty thousand rupees"), "₹1,50,000");
        assert_eq!(normalize("two point five million dollars"), "$2.5 million");
        assert_eq!(normalize("ninety five percent"), "95%");
        assert_eq!(normalize("three kilograms"), "3 kilograms");
        assert_eq!(normalize("$1,500 dollars"), "$1500");
    }
    #[test]
    fn preserves_unattached_numbers_and_prose() {
        for s in [
            "I have five cats",
            "three hundred and fifty",
            "call me at 5551234",
        ] {
            assert_eq!(normalize(s), s);
        }
    }
}
