use regex::Regex;
use std::sync::OnceLock;

/// Light cleanup for long dictated prose. The pass deliberately acts only on
/// unstructured prose: explicit line breaks, lists, code, and URLs stay intact.
pub(super) fn normalize(text: &str) -> String {
    if text.trim().is_empty() || has_explicit_structure(text) || word_count(text) < 40 {
        return text.to_owned();
    }

    let mut result = text.trim().to_owned();
    // Sentence-level transitions are reliable paragraph boundaries in long
    // dictation. Only split when punctuation already marks the sentence edge.
    static TRANSITION: OnceLock<Regex> = OnceLock::new();
    let transition = TRANSITION.get_or_init(|| {
        Regex::new(r#"(?i)([.!?]["'”’)]*)[ \t]+((?:However|By contrast|On the other hand|Meanwhile|In addition|Additionally|Furthermore|Finally|In conclusion|For example|For instance|As a result|More importantly)\b)"#).unwrap()
    });
    result = transition
        .replace_all(&result, |caps: &regex::Captures| {
            let lead = &caps[2];
            let tail = &result[caps.get(0).unwrap().end()..];
            let comma = if matches!(lead.to_ascii_lowercase().as_str(), "however" | "finally")
                && tail.split_whitespace().next().is_some_and(|w| {
                    matches!(
                        w.to_ascii_lowercase().as_str(),
                        "i" | "we" | "they" | "you" | "it" | "he" | "she" | "the"
                    )
                }) {
                ","
            } else {
                ""
            };
            format!(
                "{}\n\n{}{}{comma}",
                &caps[1],
                lead[..1].to_ascii_uppercase(),
                &lead[1..]
            )
        })
        .into_owned();

    // Remove accidental spaces before punctuation and collapse repeated
    // horizontal spaces. Avoid broad sentence rewriting that can alter voice.
    static BEFORE_PUNCT: OnceLock<Regex> = OnceLock::new();
    let before_punct = BEFORE_PUNCT.get_or_init(|| Regex::new(r"[ \t]+([,.;!?])").unwrap());
    result = before_punct.replace_all(&result, "$1").into_owned();
    static MULTI_SPACE: OnceLock<Regex> = OnceLock::new();
    let multi_space = MULTI_SPACE.get_or_init(|| Regex::new(r"[ \t]{2,}").unwrap());
    result = multi_space.replace_all(&result, " ").into_owned();
    // For uninterrupted narration without a transition, wait for a real
    // sentence boundary and leave a full thought for the next paragraph.
    if !result.contains('\n') && word_count(&result) >= 90 {
        let mut start = 0;
        let mut paragraphs = Vec::new();
        for (end, _) in result.match_indices(' ') {
            if result[..end].ends_with(['.', '!', '?'])
                && word_count(&result[start..end]) >= 60
                && word_count(&result[end..]) >= 20
            {
                paragraphs.push(&result[start..end]);
                start = end + 1;
            }
        }
        paragraphs.push(&result[start..]);
        result = paragraphs.join("\n\n");
    }
    if result.ends_with(char::is_alphabetic) && !result.contains('@') {
        result.push('.');
    }
    result
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

fn has_explicit_structure(text: &str) -> bool {
    if text.contains(['"', '“', '”', '‘'])
        || text.contains('\n')
        || text.contains("```")
        || text.contains('`')
    {
        return true;
    }
    static STRUCTURE: OnceLock<Regex> = OnceLock::new();
    STRUCTURE
        .get_or_init(|| {
            Regex::new(r"(?m)^\s*(?:[-*+]\s|\d+[.)]\s|>\s)|(?:https?|ftp)://|\bwww\.").unwrap()
        })
        .is_match(text)
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn breaks_long_prose_at_clear_transitions_and_cleans_punctuation_spacing() {
        let input = "This is a long dictated paragraph with enough words to qualify for the careful long form cleanup. It continues through several connected thoughts so that the transition appears after the threshold. However, this next sentence starts a distinct point and should begin a new paragraph. The final sentence remains in that paragraph to preserve the flow of the thought.";
        let expected = "This is a long dictated paragraph with enough words to qualify for the careful long form cleanup. It continues through several connected thoughts so that the transition appears after the threshold.\n\nHowever, this next sentence starts a distinct point and should begin a new paragraph. The final sentence remains in that paragraph to preserve the flow of the thought.";
        assert_eq!(normalize(input), expected);

        let messy = "word ".repeat(80) + "This has a space before a comma , and then continues.";
        assert!(!normalize(&messy).contains("comma ,"));
    }

    #[test]
    fn restores_transition_punctuation_after_filler_removal() {
        let input =
            "word ".repeat(41) + "here. However I have a new plan. finally I want to share it.";
        assert!(normalize(&input)
            .ends_with("here.\n\nHowever, I have a new plan.\n\nFinally, I want to share it."));
    }
    #[test]
    fn leaves_short_or_explicitly_structured_text_alone() {
        let short = "A short note. However, keep its single paragraph.";
        assert_eq!(normalize(short), short);

        let list = "A long lead-in that is intentionally followed by a list.\n- First item.\n- Second item.";
        assert_eq!(normalize(list), list);

        let code = format!("{} `x , y`", "word ".repeat(80));
        assert_eq!(normalize(&code), code);

        let url = format!("{} https://example.com/a,b", "word ".repeat(80));
        assert_eq!(normalize(&url), url);
    }
}
