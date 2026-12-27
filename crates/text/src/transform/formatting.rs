//! Turns explicit spoken punctuation and layout cues into text formatting.

use regex::Regex;
use std::sync::OnceLock;

use super::{is_command_discussion, is_protected_literal_or_comment};

fn formatting_commands() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(
            r"(?i)\b(insert)[ \t]+(new[ \t]+paragraph|new[ \t]+line|next[ \t]+line|comma|period|full[ \t]+stop|question[ \t]+mark|exclamation[ \t]+point|colon|semicolon)\b[,.;:!?]*[ \t]*",
        )
        .unwrap()
    })
}

/// Apply explicit spoken punctuation/layout commands in prose. Code and
/// terminal contexts are intentionally excluded by the caller because words
/// such as `period` and `comma` are often meaningful there.
pub(super) fn format_spoken_punctuation(text: &str, prose: bool) -> String {
    if !prose {
        return text.to_string();
    }

    let mut result = String::with_capacity(text.len());
    let mut end = 0;
    for captures in formatting_commands().captures_iter(text) {
        let command = captures.get(0).unwrap();
        result.push_str(&text[end..command.start()]);
        if is_protected_literal_or_comment(text, command.start())
            || is_command_discussion(text, command.start())
            || is_literal_explanation(text, command.end())
        {
            result.push_str(command.as_str());
            end = command.end();
            continue;
        }

        let kind = captures[2]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let next = text[command.end()..].chars().find(|c| !c.is_whitespace());
        let layout = matches!(kind.as_str(), "new paragraph" | "new line" | "next line");
        trim_horizontal_end(&mut result);
        if layout {
            // Keep a sentence terminator before a line cue, but remove a
            // dangling comma or colon that ASR may have inserted.
            trim_soft_punctuation(&mut result);
            let count = if kind == "new paragraph" { 2 } else { 1 };
            while result.ends_with('\n') {
                result.pop();
            }
            result.extend(std::iter::repeat_n('\n', count));
        } else {
            let punctuation = match kind.as_str() {
                "comma" => ',',
                "period" | "full stop" => '.',
                "question mark" => '?',
                "exclamation point" => '!',
                "colon" => ':',
                "semicolon" => ';',
                _ => {
                    result.push_str(command.as_str());
                    end = command.end();
                    continue;
                }
            };
            if result.ends_with(['.', '!', '?']) {
                // The explicit cue wins when ASR already supplied a different
                // sentence ending; repeating the same cue remains idempotent.
                if !result.ends_with(punctuation) {
                    result.pop();
                    result.push(punctuation);
                }
            } else if result.ends_with([',', ';', ':']) && matches!(punctuation, '.' | '!' | '?') {
                result.pop();
                result.push(punctuation);
            } else if !result.ends_with(['.', '!', '?', ',', ';', ':']) {
                result.push(punctuation);
            }
            // A punctuation cue usually terminates a phrase. Avoid adding a
            // second space before punctuation or a line break.
            if next.is_some_and(|c| !matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\n')) {
                result.push(' ');
            }
        }
        end = command.end();
    }
    result.push_str(&text[end..]);
    result
}

fn is_literal_explanation(text: &str, byte_index: usize) -> bool {
    static EXPLANATION: OnceLock<Regex> = OnceLock::new();
    EXPLANATION
        .get_or_init(|| {
            Regex::new(r"(?i)^\s*(?:is|was|means|meant|refers(?:\s+to)?|describes?|appears\s+in)\b")
                .unwrap()
        })
        .is_match(&text[byte_index..])
}

fn trim_horizontal_end(text: &mut String) {
    text.truncate(text.trim_end_matches([' ', '\t']).len());
}

fn trim_soft_punctuation(text: &mut String) {
    while text.ends_with([',', ';', ':']) {
        text.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AppContext, CleanupLevel, TextEngine};
    use super::*;

    fn format(text: &str) -> String {
        format_spoken_punctuation(text, true)
    }

    #[test]
    fn formats_common_spoken_punctuation_with_clean_spacing() {
        assert_eq!(
            format("Hello insert comma world insert period"),
            "Hello, world."
        );
        assert_eq!(
            format("Is it ready insert question mark Yes insert exclamation point"),
            "Is it ready? Yes!"
        );
        assert_eq!(
            format("Items insert colon apples insert semicolon pears"),
            "Items: apples; pears"
        );
        assert_eq!(format("Done insert period Next"), "Done. Next");
    }

    #[test]
    fn formats_line_and_paragraph_commands() {
        assert_eq!(format("Title insert new line subtitle"), "Title\nsubtitle");
        assert_eq!(
            format("Title insert   new   line subtitle"),
            "Title\nsubtitle"
        );
        assert_eq!(
            format("First line insert next line second line"),
            "First line\nsecond line"
        );
        assert_eq!(
            format("Intro insert comma insert new paragraph Details"),
            "Intro\n\nDetails"
        );
        assert_eq!(format("A new line of products"), "A new line of products");
        assert_eq!(
            format("The trial period ends today"),
            "The trial period ends today"
        );
        assert_eq!(
            format("Colon cancer is treatable"),
            "Colon cancer is treatable"
        );
        assert_eq!(
            format("Read the next line aloud"),
            "Read the next line aloud"
        );
    }

    #[test]
    fn preserves_mentions_quotes_and_literal_discussion() {
        for text in [
            "The docs say comma means a separator.",
            "The phrase new line appears in the transcript.",
            "Type period to finish the command.",
            "The label says new paragraph on the button.",
            "The note says ‘comma’ after the greeting.",
            "The example is `new line` in Markdown.",
            "Insert comma is a command.",
            "Insert new paragraph means a blank line.",
        ] {
            assert_eq!(format(text), text, "changed mention: {text:?}");
        }
        assert_eq!(
            format_spoken_punctuation("hello comma there", false),
            "hello comma there"
        );
    }

    #[test]
    fn retains_existing_punctuation_and_is_safe_for_replay() {
        assert_eq!(format("Already done. insert period"), "Already done.");
        assert_eq!(format("Wait insert comma insert question mark"), "Wait?");
        assert_eq!(format("Ready. Insert question mark."), "Ready?");
        let once = format("Hello insert comma world insert period");
        assert_eq!(format(&once), once);
    }

    #[test]
    fn engine_applies_commands_before_lists_and_leaves_code_and_cleanup_none_alone() {
        let engine = TextEngine::default();
        let plain = AppContext::default();
        assert_eq!(
            engine
                .process(
                    "Intro insert new paragraph start numbered list first next point second end list",
                    CleanupLevel::None,
                    &plain,
                )
                .text,
            "Intro\n\n1. first\n2. second\n"
        );
        assert_eq!(
            engine
                .process(
                    "Keep um text insert new line next",
                    CleanupLevel::None,
                    &plain
                )
                .text,
            "Keep um text\nnext"
        );
        assert_eq!(
            format("Hello insert comma, Sam insert period."),
            "Hello, Sam."
        );
        assert_eq!(
            format("Hello. Insert new paragraph. Next."),
            "Hello.\n\nNext."
        );

        let code = AppContext {
            bundle_id: "com.todesktop.cursor".into(),
            window_title: "main.rs".into(),
        };
        let source = "let period = \"insert comma\";";
        assert_eq!(
            engine.process(source, CleanupLevel::None, &code).text,
            source
        );
    }
}
