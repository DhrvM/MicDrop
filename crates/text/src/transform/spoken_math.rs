//! Converts explicit, standalone spoken arithmetic into a readable expression.

/// Normalize a complete spoken arithmetic expression without evaluating it.
/// Requiring the whole trimmed sentence to be an expression keeps ordinary
/// prose, identifiers, and partially recognized number phrases untouched.
pub(super) fn normalize(text: &str) -> String {
    let prefix_len = text.len() - text.trim_start().len();
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| matches!(c, '`' | '@' | '/' | '\\' | ':'))
        || trimmed.to_ascii_lowercase().contains("http")
    {
        return text.to_string();
    }
    let (body, ending) = split_ending(trimmed);
    // ASR often emits a large operand and its following operator in separate
    // chunks. Converting only unmistakable large cardinals makes those chunks
    // compose cleanly while leaving ordinary "one" / "plus one" prose alone.
    if let Some(rest) = body
        .strip_prefix("Plus ")
        .or_else(|| body.strip_prefix("plus "))
    {
        if let Some(n) =
            parse_operand(&rest.split_whitespace().collect::<Vec<_>>()).filter(|n| *n >= 100)
        {
            return format!("{}+ {}{}", &text[..prefix_len], n, ending);
        }
    }
    if let Some(n) = parse_operand(&body.split_whitespace().collect::<Vec<_>>())
        .filter(|n| *n >= 100 && body.chars().any(|c| c.is_ascii_alphabetic()))
    {
        return format!("{}{}", &text[..prefix_len], n);
    }
    let Some((left, op, right)) = parse_expression(body) else {
        return text.to_string();
    };
    format!("{}{} {} {}{}", &text[..prefix_len], left, op, right, ending)
}

fn split_ending(s: &str) -> (&str, &str) {
    let n = s.trim_end_matches(['.', '!', '?']).len();
    (&s[..n], &s[n..])
}

fn parse_expression(s: &str) -> Option<(u128, &'static str, u128)> {
    let mut words = Vec::new();
    for word in s.split_whitespace() {
        if let Some(number) = word.strip_suffix("Plus") {
            if !number.is_empty() {
                words.push(number);
                words.push("Plus");
            } else {
                words.push(word);
            }
        } else {
            words.push(word);
        }
    }
    if words.len() < 3 {
        return None;
    }
    // Operators must divide the entire expression into two valid operands.
    for i in 1..words.len() {
        let (op, consumed) = match words[i].to_ascii_lowercase().as_str() {
            "plus" => ("+", 1),
            "minus" => ("-", 1),
            "times" => ("×", 1),
            "divided"
                if words
                    .get(i + 1)
                    .is_some_and(|w| w.eq_ignore_ascii_case("by")) =>
            {
                ("÷", 2)
            }
            _ => continue,
        };
        if i + consumed >= words.len() {
            continue;
        }
        let left = parse_operand(&words[..i]);
        let right = parse_operand(&words[i + consumed..]);
        if let (Some(a), Some(b)) = (left, right) {
            return Some((a, op, b));
        }
    }
    None
}

pub(super) fn parse_operand(words: &[&str]) -> Option<u128> {
    if words.len() == 1 {
        if let Ok(n) = words[0].parse::<u128>() {
            return Some(n);
        }
    }
    let lower: Vec<String> = words.iter().map(|w| w.to_ascii_lowercase()).collect();
    let mut total = 0u128;
    let mut group = 0u128;
    let mut saw = false;
    let mut prev_and = false;
    let mut last_small_rank = 3u8;
    let mut last_scale = u128::MAX;
    for (i, word) in lower.iter().enumerate() {
        if word == "and" {
            if !saw || last_small_rank != 3 || prev_and || i + 1 == lower.len() {
                return None;
            }
            prev_and = true;
            continue;
        }
        if prev_and && small(word).is_none() {
            return None;
        }
        prev_and = false;
        if let Some(v) = small(word) {
            let rank = if v >= 20 { 2 } else { 1 };
            if (v == 0 && words.len() > 1)
                || rank >= last_small_rank
                || (last_small_rank == 2 && !(1..=9).contains(&v))
            {
                return None;
            }
            group = group.checked_add(v)?;
            saw = true;
            last_small_rank = rank;
        } else if word == "hundred" {
            if group == 0 || group > 9 {
                return None;
            }
            group = group.checked_mul(100)?;
            saw = true;
            last_small_rank = 3;
        } else {
            let scale = scale(word)?;
            if group == 0 || scale >= last_scale {
                return None;
            }
            total = total.checked_add(group.checked_mul(scale)?)?;
            group = 0;
            saw = true;
            last_scale = scale;
            last_small_rank = 3;
        }
    }
    if saw {
        total.checked_add(group)
    } else {
        None
    }
}

fn small(w: &str) -> Option<u128> {
    Some(match w {
        "zero" => 0,
        "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        "thirteen" => 13,
        "fourteen" => 14,
        "fifteen" => 15,
        "sixteen" => 16,
        "seventeen" => 17,
        "eighteen" => 18,
        "nineteen" => 19,
        "twenty" => 20,
        "thirty" => 30,
        "forty" => 40,
        "fifty" => 50,
        "sixty" => 60,
        "seventy" => 70,
        "eighty" => 80,
        "ninety" => 90,
        _ => return None,
    })
}

fn scale(w: &str) -> Option<u128> {
    Some(match w {
        "thousand" => 1_000,
        "lakh" | "lakhs" => 100_000,
        "crore" | "crores" => 10_000_000,
        "million" => 1_000_000,
        "billion" => 1_000_000_000,
        "trillion" => 1_000_000_000_000,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn formats_spoken_cardinal_expressions_without_evaluating() {
        assert_eq!(
            normalize("three hundred and fiftyPlus six hundred and sixty."),
            "350 + 660."
        );
        assert_eq!(
            normalize("one thousand two hundred thirty four divided by 2"),
            "1234 ÷ 2"
        );
        assert_eq!(normalize("9 times twenty one!"), "9 × 21!");
        assert_eq!(normalize("one million minus ninety nine"), "1000000 - 99");
        assert_eq!(normalize("three hundred and fifty."), "350");
        assert_eq!(normalize("Plus six hundred and sixty."), "+ 660.");
    }

    #[test]
    fn leaves_non_expression_or_risky_contexts_unchanged() {
        for s in [
            "I have three hundred and fifty plus six hundred and sixty dollars.",
            "three hundred and",
            "three hundred cats plus six",
            "call 555 times 2",
            "a/b plus c",
            "`three plus four`",
            "three divided by four and five",
        ] {
            assert_eq!(normalize(s), s, "{s}");
        }
        assert_eq!(normalize("Plus one"), "Plus one");
        assert_eq!(normalize("One."), "One.");
    }
}
