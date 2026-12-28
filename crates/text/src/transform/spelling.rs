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

/// Recover a narrowly misheard NATO token in an explicit spelling command.
/// This is separate from `resolve` so ordinary replacement handling stays strict.
pub(super) fn recover_nato(original: &str, target: &str) -> Option<String> {
    let cleaned = target.trim().trim_end_matches(['.', '!', '?', ',']).trim();
    let (kind, rest) = first_word(cleaned)?;
    if !kind.eq_ignore_ascii_case("letter") && !kind.eq_ignore_ascii_case("letters") {
        return None;
    }
    let raw: Vec<_> = rest
        .split_whitespace()
        .map(|word| word.trim_matches([',', ';', ':']))
        .filter(|word| !word.is_empty())
        .collect();
    let mut words = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        if raw[i].eq_ignore_ascii_case("c")
            && raw
                .get(i + 1)
                .is_some_and(|word| word.eq_ignore_ascii_case("era"))
        {
            words.push("C era");
            i += 2;
        } else {
            words.push(raw[i]);
            i += 1;
        }
    }
    if !(2..=32).contains(&words.len()) {
        return None;
    }
    let variants = words.iter().filter(|word| is_sierra_variant(word)).count();
    let exact_tokens = words
        .iter()
        .filter(|word| nato_letter(word).is_some())
        .count();
    if variants != 1 || exact_tokens < 2 {
        return None;
    }
    let candidate: String = words
        .iter()
        .map(|word| {
            if is_sierra_variant(word) {
                Some('s')
            } else {
                nato_letter(word)
            }
        })
        .collect::<Option<_>>()?;
    let spelled = candidate.to_ascii_lowercase();
    let source = original.trim().to_ascii_lowercase();
    if spelled.len() < 4
        || source.is_empty()
        || spelled.chars().next() != source.chars().next()
        || spelled == source
        || (edit_distance_at_most_one(&source, &spelled).is_none()
            && !v_ph_variant(&source, &spelled))
    {
        return None;
    }
    Some(render_name(original, &spelled))
}

/// Match a replacement spelling to a nearby name that was probably dictated
/// correctly in the source text. Only a single spelling edit after a small
/// set of direct name-taking cues is enough evidence to do this.
pub(super) fn nearby_name(prefix: &str, requested: &str, replacement: &str) -> Option<String> {
    let requested = requested.trim();
    let replacement = replacement.trim();
    if requested.is_empty()
        || !requested.bytes().all(|b| b.is_ascii_alphabetic())
        || !replacement.eq_ignore_ascii_case(requested)
    {
        return None;
    }

    let mut words = prefix
        .trim_end()
        .trim_end_matches(['.', '!'])
        .split_whitespace()
        .rev();
    let actual = words.next()?;
    let cue = words.next()?;
    if !name_cue(cue)
        || !actual.bytes().all(|b| b.is_ascii_alphabetic())
        || actual.len() < 3
        || !actual
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_uppercase)
        || actual.eq_ignore_ascii_case(requested)
    {
        return None;
    }
    edit_distance_at_most_one(
        &actual.to_ascii_lowercase(),
        &requested.to_ascii_lowercase(),
    )?;
    Some(actual.to_owned())
}

fn name_cue(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "call"
            | "calls"
            | "called"
            | "meet"
            | "meets"
            | "met"
            | "email"
            | "emails"
            | "emailed"
            | "text"
            | "texts"
            | "texted"
            | "tell"
            | "tells"
            | "told"
            | "ask"
            | "asks"
            | "asked"
            | "invite"
            | "invites"
            | "invited"
            | "contact"
            | "contacts"
            | "contacted"
    )
}

fn v_ph_variant(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() + 1 == b.len() {
        (a, b)
    } else if b.len() + 1 == a.len() {
        (b, a)
    } else {
        return false;
    };
    for index in 0..short.len() {
        if !short.is_char_boundary(index) {
            continue;
        }
        if short.as_bytes()[index].eq_ignore_ascii_case(&b'v')
            && long.get(..index) == short.get(..index)
            && long
                .get(index..index + 2)
                .is_some_and(|part| part.eq_ignore_ascii_case("ph"))
            && long.get(index + 2..) == short.get(index + 1..)
        {
            return true;
        }
    }
    false
}

fn is_sierra_variant(word: &str) -> bool {
    word.eq_ignore_ascii_case("zierra") || word.eq_ignore_ascii_case("c era")
}

fn edit_distance_at_most_one(a: &str, b: &str) -> Option<()> {
    let a: Vec<_> = a.chars().collect();
    let b: Vec<_> = b.chars().collect();
    if a.len().abs_diff(b.len()) > 1 {
        return None;
    }
    let (mut i, mut j, mut edits) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
            continue;
        }
        edits += 1;
        if edits > 1 {
            return None;
        }
        if a.len() == b.len() {
            i += 1;
            j += 1;
        } else if a.len() > b.len() {
            i += 1;
        } else {
            j += 1;
        }
    }
    if i < a.len() || j < b.len() {
        edits += 1;
    }
    (edits <= 1).then_some(())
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

    #[test]
    fn narrowly_recovers_sierra_asr_variants_with_evidence() {
        use super::recover_nato;
        assert_eq!(
            recover_nato(
                "Steven",
                "letters Zierra Tango Echo Papa Hotel Echo November"
            ),
            Some("Stephen".into())
        );
        assert!(super::v_ph_variant("steven", "stephen"));
        assert!(!super::v_ph_variant("steven", "stephens"));
        assert_eq!(
            recover_nato("Sarah", "letter C era Alpha Romeo Alpha"),
            Some("Sara".into())
        );
        assert_eq!(
            recover_nato("Sierra", "letter Zierra Alpha Romeo Alpha"),
            None
        );
        assert_eq!(
            recover_nato(
                "Steven",
                "letters Zierra Zierra Echo Papa Hotel Echo November"
            ),
            None
        );
        assert_eq!(
            recover_nato(
                "Xavier",
                "letters Zierra Tango Echo Papa Hotel Echo November"
            ),
            None
        );
        assert_eq!(
            resolve(
                "Steven",
                "letters Zierra Tango Echo Papa Hotel Echo November"
            ),
            SpelledTarget::Invalid
        );
        assert_eq!(
            recover_nato(
                "Steven",
                "letters Sierra Tango Echo Papa Hotel Echo November"
            ),
            None
        );
    }

    #[test]
    fn nearby_name_requires_a_direct_unique_cued_name_match() {
        use super::nearby_name;
        assert_eq!(
            nearby_name("Call Sarah. ", "Sara", "Sara"),
            Some("Sarah".into())
        );
        assert_eq!(nearby_name("Meet Jon", "John", "John"), Some("Jon".into()));
        assert_eq!(nearby_name("Email Sarah tomorrow", "Sara", "Sara"), None);
        assert_eq!(nearby_name("Called Sara.", "Sarah", "Sard"), None);
        assert_eq!(nearby_name("Call sara.", "Sarah", "Sarah"), None);
        assert_eq!(nearby_name("Call home.", "hone", "hone"), None);
        assert_eq!(nearby_name("Call Sarah.", "Sara", "Sard"), None);
        assert_eq!(nearby_name("Summarize Sarah.", "Sara", "Sara"), None);
        assert_eq!(nearby_name("Call Sara or Sarah.", "Sarah", "Sarah"), None);
    }
}
