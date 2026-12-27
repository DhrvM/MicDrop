//! Resolve explicit spoken spelling commands without changing ordinary replacements.

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SpelledTarget {
    /// The replacement does not appear to be a spelling command.
    NotSpelling,
    /// The explicit spelling was unambiguous and resolved to this written name.
    Resolved(String),
    /// A spelling command was attempted, but its spelling was malformed.
    Invalid,
}

/// Interpret only explicit `spelled ...` or NATO `letter(s) ...` replacement
/// targets. `Invalid` lets the caller preserve the entire command and avoid
/// recording it as dictionary evidence.
pub(crate) fn resolve(original: &str, target: &str) -> SpelledTarget {
    let cleaned = target.trim().trim_end_matches(['.', '!', '?', ',']).trim();
    let Some((kind, rest)) = first_word(cleaned) else {
        return SpelledTarget::NotSpelling;
    };

    if kind.eq_ignore_ascii_case("spelled") {
        let Some(letters) = parse_explicit_letters(rest) else {
            return SpelledTarget::Invalid;
        };
        return SpelledTarget::Resolved(render_name(original, &letters));
    }

    if kind.eq_ignore_ascii_case("letter") || kind.eq_ignore_ascii_case("letters") {
        let words: Vec<_> = rest
            .split_whitespace()
            .map(|word| word.trim_matches([',', ';', ':']))
            .filter(|word| !word.is_empty())
            .collect();
        let has_nato_token = words.iter().any(|word| nato_letter(word).is_some());
        if !has_nato_token {
            return SpelledTarget::NotSpelling;
        }
        if !(2..=32).contains(&words.len()) {
            return SpelledTarget::Invalid;
        }
        let Some(letters) = words
            .iter()
            .map(|word| nato_letter(word))
            .collect::<Option<String>>()
        else {
            return SpelledTarget::Invalid;
        };
        return SpelledTarget::Resolved(render_name(original, &letters));
    }

    SpelledTarget::NotSpelling
}

fn first_word(value: &str) -> Option<(&str, &str)> {
    let value = value.trim_start();
    let end = value.find(char::is_whitespace).unwrap_or(value.len());
    Some((
        value.get(..end)?,
        value.get(end..).unwrap_or_default().trim(),
    ))
}

fn parse_explicit_letters(value: &str) -> Option<String> {
    let value = value.trim();
    if value.len() > 95 || !value.is_ascii() {
        return None;
    }

    if value.bytes().all(|byte| byte.is_ascii_uppercase()) {
        if !(2..=32).contains(&value.len()) {
            return None;
        }
        return Some(value.to_ascii_lowercase());
    }

    if value.starts_with('-') || value.ends_with('-') || value.contains("--") {
        return None;
    }

    let parts: Vec<_> = value
        .split(['-', ' '])
        .filter(|part| !part.is_empty())
        .collect();
    if !(2..=32).contains(&parts.len())
        || parts
            .iter()
            .any(|part| part.len() != 1 || !part.as_bytes()[0].is_ascii_alphabetic())
    {
        return None;
    }
    Some(parts.iter().map(|part| part.to_ascii_lowercase()).collect())
}

fn nato_letter(word: &str) -> Option<char> {
    if word.contains('-') && !word.eq_ignore_ascii_case("x-ray") {
        return None;
    }
    let normalized = word.to_ascii_lowercase().replace('-', "");
    Some(match normalized.as_str() {
        "alpha" | "alfa" => 'a',
        "bravo" => 'b',
        "charlie" => 'c',
        "delta" => 'd',
        "echo" => 'e',
        "foxtrot" => 'f',
        "golf" => 'g',
        "hotel" => 'h',
        "india" => 'i',
        "juliet" | "juliett" => 'j',
        "kilo" => 'k',
        "lima" => 'l',
        "mike" => 'm',
        "november" => 'n',
        "oscar" => 'o',
        "papa" => 'p',
        "quebec" => 'q',
        "romeo" => 'r',
        "sierra" => 's',
        "tango" => 't',
        "uniform" => 'u',
        "victor" => 'v',
        "whiskey" => 'w',
        "xray" => 'x',
        "yankee" => 'y',
        "zulu" => 'z',
        _ => return None,
    })
}

fn render_name(original: &str, letters: &str) -> String {
    if original.trim().len() > 1
        && original
            .trim()
            .bytes()
            .all(|byte| byte.is_ascii_uppercase())
    {
        letters.to_ascii_uppercase()
    } else {
        let mut chars = letters.chars();
        let Some(first) = chars.next() else {
            return String::new();
        };
        first.to_ascii_uppercase().to_string() + chars.as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::{resolve, SpelledTarget};

    #[test]
    fn resolves_hyphenated_and_compact_explicit_spellings() {
        assert_eq!(
            resolve("Sarah", "spelled S-A-R-A."),
            SpelledTarget::Resolved("Sara".into())
        );
        assert_eq!(
            resolve("John", "spelled SARA"),
            SpelledTarget::Resolved("Sara".into())
        );
        assert_eq!(
            resolve("API", "spelled A-P-I"),
            SpelledTarget::Resolved("API".into())
        );
        assert_eq!(
            resolve("Jon", "letters Juliet Oscar November."),
            SpelledTarget::Resolved("Jon".into())
        );
    }

    #[test]
    fn resolves_nato_variants_and_comma_separated_asr() {
        assert_eq!(
            resolve("Alfa", "letters Alfa, X-ray, Juliett"),
            SpelledTarget::Resolved("Axj".into())
        );
    }

    #[test]
    fn leaves_ordinary_replacements_and_rejects_bad_attempts() {
        assert_eq!(
            resolve("home", "letters from home"),
            SpelledTarget::NotSpelling
        );
        assert_eq!(resolve("name", "spelled S-A-R-"), SpelledTarget::Invalid);
        assert_eq!(resolve("name", "spelled S--A"), SpelledTarget::Invalid);
        assert_eq!(
            resolve("name", "spelled A-B-C-D-E-F-G-H-I-J-K-L-M-N-O-P-Q"),
            SpelledTarget::Resolved("Abcdefghijklmnopq".into())
        );
        assert_eq!(
            resolve("name", "letters Juliet Bob November"),
            SpelledTarget::Invalid
        );
        assert_eq!(resolve("name", "Sarah"), SpelledTarget::NotSpelling);
    }
}
