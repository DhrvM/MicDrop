use super::is_protected_literal_or_comment;
use regex::Regex;
use std::sync::OnceLock;

/// Normalizes narrowly contextual ASR variants of the product names ChatGPT and MicDrop.
pub(super) fn normalize(text: &str) -> String {
    static NAME: OnceLock<Regex> = OnceLock::new();
    let name = NAME.get_or_init(|| {
        Regex::new(r"(?i)\b(?:chat[ \t]+gpt|mac[ \t]+drop|mic[ \t]+drop)\b").unwrap()
    });
    let mut output = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut changed = false;
    for found in name.find_iter(text) {
        if is_protected_literal_or_comment(text, found.start()) {
            continue;
        }
        let raw = found.as_str();
        let lower = raw.to_ascii_lowercase();
        let replacement = if lower.starts_with("chat") {
            Some("ChatGPT")
        } else if is_micdrop_product_context(
            text,
            found.start(),
            found.end(),
            lower.starts_with("mac"),
        ) {
            Some("MicDrop")
        } else {
            None
        };
        let Some(replacement) = replacement else {
            continue;
        };
        output.push_str(&text[cursor..found.start()]);
        output.push_str(replacement);
        cursor = found.end();
        changed = true;
    }
    if !changed {
        return text.to_owned();
    }
    output.push_str(&text[cursor..]);
    output
}

fn is_micdrop_product_context(text: &str, start: usize, end: usize, mac_variant: bool) -> bool {
    let prefix = text[..start].to_ascii_lowercase();
    let suffix = text[end..].to_ascii_lowercase();
    let trimmed = prefix.trim_end();
    // Keep idioms and physical drops intact, especially "a mic drop".
    if ["a", "an", "the", "one", "that", "this"]
        .iter()
        .any(|article| {
            trimmed.ends_with(article)
                && trimmed
                    .chars()
                    .rev()
                    .nth(article.len())
                    .is_none_or(char::is_whitespace)
        })
    {
        return false;
    }
    let sentence_prefix = prefix
        .rsplit(['.', '!', '?', ';'])
        .next()
        .unwrap_or(&prefix);
    let sentence_suffix = suffix.split(['.', '!', '?', ';']).next().unwrap_or(&suffix);
    let product_context = matches!(
        sentence_prefix.split_whitespace().next_back(),
        Some("using" | "with" | "on" | "in" | "via")
    ) || [
        "insert text",
        "dictate",
        "dictation",
        "speech to text",
        "transcribe",
    ]
    .iter()
    .any(|cue| sentence_suffix.contains(cue));
    if !product_context {
        return false;
    }
    // The "Mac Drop" variant is accepted when the surrounding sentence describes text entry.
    !mac_variant
        || ["insert text", "type", "dictate", "dictation", "transcribe"]
            .iter()
            .any(|cue| sentence_suffix.contains(cue) || sentence_prefix.contains(cue))
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn normalizes_contextual_product_names() {
        assert_eq!(
            normalize("Hey I'm Marra and I'm trying to type on chat GPT using mic drop."),
            "Hey I'm Marra and I'm trying to type on ChatGPT using MicDrop."
        );
        assert_eq!(
            normalize("I'm testing whether Mac Drop can successfully insert text into chat GPT."),
            "I'm testing whether MicDrop can successfully insert text into ChatGPT."
        );
    }

    #[test]
    fn keeps_generic_mic_drop_phrases() {
        for input in [
            "That was a mic drop.",
            "He made a dramatic mic drop at the end.",
            "A mic drop is a gesture.",
            "The phrase mic drop is an idiom.",
        ] {
            assert_eq!(normalize(input), input);
        }
    }
}
