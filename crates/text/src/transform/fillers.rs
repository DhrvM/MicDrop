use super::is_protected_literal_or_comment;
use regex::{Match, Regex};
use std::sync::OnceLock;

/// Remove unambiguous spoken hesitations while retaining literal and discussed
/// occurrences. All ranges refer to the original input and are merged before
/// applying edits, so neighboring fillers do not invalidate byte offsets.
pub(super) fn remove_fillers(text: &str) -> String {
    static FILLER: OnceLock<Regex> = OnceLock::new();
    let filler = FILLER.get_or_init(|| Regex::new(r"(?i)\b(?:u+m+|u+h+|erm)\b").unwrap());
    let mut removals = Vec::new();

    for matched in filler.find_iter(text) {
        if is_protected(text, matched) {
            continue;
        }
        removals.push(removal_range(text, matched));
    }
    if removals.is_empty() {
        return text.to_owned();
    }

    removals.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in removals {
        if let Some(last) = merged.last_mut() {
            if start <= last.1 {
                last.1 = last.1.max(end);
                continue;
            }
        }
        merged.push((start, end));
    }

    let mut result = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end) in merged {
        result.push_str(&text[cursor..start]);
        let previous = result.chars().next_back();
        let next = text[end..].chars().next();
        if previous.is_some_and(char::is_alphanumeric) && next.is_some_and(char::is_alphanumeric) {
            result.push(' ');
        }
        cursor = end;
    }
    result.push_str(&text[cursor..]);
    result.trim_end_matches([' ', '\t']).to_owned()
}

fn is_protected(text: &str, matched: Match<'_>) -> bool {
    let start = matched.start();
    if is_protected_literal_or_comment(text, start)
        || is_explicit_mention(text, start)
        || text[..start].trim_end().ends_with('@')
        || is_inside_block_comment(text, start)
        || is_inside_url(text, start)
        || is_mentioned_definition(text, matched)
    {
        return true;
    }

    // Hyphenated phrases such as "uh-oh" carry meaning as a unit.
    text[..start].ends_with('-') || text[matched.end()..].starts_with('-')
}

fn is_mentioned_definition(text: &str, matched: Match<'_>) -> bool {
    static DEFINITION: OnceLock<Regex> = OnceLock::new();
    DEFINITION
        .get_or_init(|| {
            Regex::new(r"(?i)^\s*(?:is\s+(?:a\s+)?(?:filler|hesitation|word)\b|means?\b|refers?\b|denotes?\b|stands?\s+for\b)").unwrap()
        })
        .is_match(&text[matched.end()..])
}

fn is_explicit_mention(text: &str, byte_index: usize) -> bool {
    let raw_prefix = &text[..byte_index];
    let prefix = raw_prefix.trim_end_matches(char::is_whitespace);
    let previous = prefix
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim_matches(|ch: char| !ch.is_alphanumeric())
        .to_ascii_lowercase();
    if matches!(
        previous.as_str(),
        "please" | "to" | "can" | "could" | "would" | "should" | "will" | "might" | "must"
    ) {
        return false;
    }
    static MENTION: OnceLock<Regex> = OnceLock::new();
    MENTION
        .get_or_init(|| {
            Regex::new(r"(?ix)(?:\b(?:the\s+)?(?:word|phrase|term|token|literal|example|label|caption)\s+|\b(?:write|writes|wrote|type|types|typed|say|says|said|read|reads|quote|quoted|mention|mentions|mentioned|spell|spells|spelled)\s+(?:the\s+)?(?:word\s+)?|\b(?:literally|verbatim)\s+)$").unwrap()
        })
        .is_match(raw_prefix)
}

fn is_inside_block_comment(text: &str, byte_index: usize) -> bool {
    let prefix = &text[..byte_index];
    prefix
        .rfind("/*")
        .is_some_and(|open| prefix.rfind("*/").is_none_or(|close| close < open))
}

fn is_inside_url(text: &str, byte_index: usize) -> bool {
    static URL: OnceLock<Regex> = OnceLock::new();
    let url = URL.get_or_init(|| Regex::new(r"(?i)\b(?:https?|ftp)://[^\s<>]+").unwrap());
    url.find_iter(text)
        .any(|matched| matched.start() <= byte_index && byte_index < matched.end())
}

fn removal_range(text: &str, matched: Match<'_>) -> (usize, usize) {
    let mut start = matched.start();
    let mut end = matched.end();

    let before = &text[..start];
    let left_space_start = before
        .char_indices()
        .rev()
        .take_while(|(_, ch)| is_horizontal(*ch))
        .last()
        .map(|(index, _)| index)
        .unwrap_or(start);
    let left_punctuation = if left_space_start > 0 {
        text[..left_space_start]
            .chars()
            .next_back()
            .filter(|ch| matches!(ch, ',' | ';'))
            .map(|_| text[..left_space_start].len() - 1)
    } else {
        None
    };
    let right_space_end = text[end..]
        .char_indices()
        .take_while(|(_, ch)| is_horizontal(*ch))
        .last()
        .map(|(index, ch)| end + index + ch.len_utf8())
        .unwrap_or(end);
    let right = text[right_space_end..].chars().next();
    if matches!(right, Some(',' | ';')) {
        // A filler between an auxiliary and its verb needs neither comma.
        if let Some(comma) = left_punctuation {
            let previous = text[..comma]
                .split_whitespace()
                .next_back()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if right == Some(',')
                && text.as_bytes()[comma] == b','
                && matches!(
                    previous.as_str(),
                    "should" | "would" | "could" | "will" | "can" | "have" | "has" | "had" | "must"
                )
            {
                start = comma;
            }
        }
        end = right_space_end + right.unwrap().len_utf8();
    } else {
        // A sentence mark after a filler-only utterance belongs to the removed
        // utterance. Keep punctuation after a filler embedded in a real clause.
        let clause_start = text[..matched.start()]
            .rfind(['.', '!', '?', '\n'])
            .map_or(0, |index| index + 1);
        if text[clause_start..matched.start()].trim().is_empty()
            && matches!(right, Some('.' | '!' | '?'))
        {
            end = right_space_end + right.unwrap().len_utf8();
        } else if matches!(right, Some('.' | '!' | '?')) {
            start = left_punctuation.unwrap_or(left_space_start);
        }
    }

    // Eat horizontal whitespace after the removed material. This joins words
    // cleanly without changing line breaks or paragraph spacing.
    while end < text.len() {
        let ch = text[end..].chars().next().unwrap();
        if !is_horizontal(ch) {
            break;
        }
        end += ch.len_utf8();
    }
    (start, end)
}

fn is_horizontal(ch: char) -> bool {
    ch == ' ' || ch == '\t'
}

#[cfg(test)]
mod tests {
    use super::remove_fillers;

    #[test]
    fn removes_standalone_and_mid_clause_hesitations_cleanly() {
        assert_eq!(remove_fillers("Um. We should go."), "We should go.");
        assert_eq!(remove_fillers("Please, um, check."), "Please, check.");
        assert_eq!(remove_fillers("Please, uh, check."), "Please, check.");
        assert_eq!(
            remove_fillers("um I like plum and hummus, uh, very much."),
            "I like plum and hummus, very much."
        );
        assert_eq!(remove_fillers("Um."), "");
        assert_eq!(remove_fillers("I was um."), "I was.");
        assert_eq!(remove_fillers("We should, um."), "We should.");
    }

    #[test]
    fn preserves_explicit_mentions_and_meaningful_uses() {
        for text in [
            "The word um is a filler.",
            "Um is a filler.",
            "What does um mean?",
            "Please write uh exactly here.",
            "Say erm as the example.",
            "Send @um a message.",
            "This is uh-oh territory.",
        ] {
            assert_eq!(remove_fillers(text), text, "{text:?}");
        }
    }

    #[test]
    fn protects_quoted_code_comment_and_url_text() {
        for text in [
            "The label says ‘um’ in the recording.",
            "Use `uh` as the literal token.",
            "// um should remain in this comment",
            "/* uh should remain in this comment */",
            "Visit https://example.com/um for details.",
        ] {
            assert_eq!(remove_fillers(text), text, "{text:?}");
        }
    }

    #[test]
    fn punctuation_and_ordinary_sentences_survive() {
        assert_eq!(remove_fillers("Really? Um. Yes!"), "Really? Yes!");
        assert_eq!(
            remove_fillers("That is plum, not a filler."),
            "That is plum, not a filler."
        );
        assert_eq!(remove_fillers("Well, um; check this."), "Well, check this.");
    }
}
