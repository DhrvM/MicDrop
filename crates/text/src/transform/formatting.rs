//! Turns explicit spoken punctuation and layout cues into text formatting.

use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

use super::{
    is_command_discussion, is_inside_spoken_quote, is_reported_quote_introduction,
    is_source_literal_or_comment,
};

fn formatting_commands() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(
            r"(?i)\b(insert)[ \t]+(new[ \t]+paragraph|new[ \t]+line|next[ \t]+line|comma|period|full[ \t]+stop|question[ \t]+mark|exclamation[ \t]+point|colon|semicolon|open[ \t]+quote|close[ \t]+quote|open[ \t]+parenthesis|close[ \t]+parenthesis|em[ \t]+dash|m[ \t]+dash)\b([,.;:!?]*)[ \t]*",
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
    let valid_pairs = valid_paired_positions(text);
    let mut quote_stack = Vec::new();
    let mut parenthesis_depth = 0usize;
    for captures in formatting_commands().captures_iter(text) {
        let command = captures.get(0).unwrap();
        result.push_str(&text[end..command.start()]);
        let kind = captures[2]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let paired_command = valid_pairs.contains(&command.start())
            && matches!(
                kind.as_str(),
                "open quote" | "close quote" | "open parenthesis" | "close parenthesis"
            );
        let pair_command = matches!(
            kind.as_str(),
            "open quote" | "close quote" | "open parenthesis" | "close parenthesis"
        );
        if pair_command && !paired_command {
            result.push_str(command.as_str());
            end = command.end();
            continue;
        }
        let paired_close = valid_pairs.contains(&command.start())
            && matches!(kind.as_str(), "close quote" | "close parenthesis");
        let command_discussion = is_command_discussion(text, command.start());
        let reported_quote = kind == "open quote"
            && paired_command
            && is_reported_quote_introduction(text, command.start());
        let follows_pair_close = paired_close
            || (is_command_discussion(text, command.start())
                && follows_paired_close(text, command.start(), &valid_pairs));
        if is_source_literal_or_comment(text, command.start())
            || (is_inside_spoken_quote(text, command.start()) && !paired_command)
            || (command_discussion && !reported_quote && !follows_pair_close)
            || (is_literal_explanation(text, command.end()) && !paired_command)
        {
            result.push_str(command.as_str());
            end = command.end();
            continue;
        }

        let next = text[command.end()..].chars().find(|c| !c.is_whitespace());
        let layout = matches!(kind.as_str(), "new paragraph" | "new line" | "next line");
        trim_horizontal_end(&mut result);
        if kind == "open quote" {
            if !result.is_empty() && !result.ends_with(['\n', '“', '‘', '(', '[', '{']) {
                result.push(' ');
            }
            let mark = if quote_stack.len() % 2 == 0 {
                '“'
            } else {
                '‘'
            };
            quote_stack.push(mark);
            result.push(mark);
        } else if kind == "close quote" {
            let mark = match quote_stack.pop() {
                Some('“') => '”',
                Some('‘') => '’',
                _ => {
                    result.push_str(command.as_str());
                    end = command.end();
                    continue;
                }
            };
            result.push(mark);
            result.push_str(&captures[3]);
            if next
                .is_some_and(|c| !matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\n' | ')' | ']'))
            {
                result.push(' ');
            }
        } else if kind == "open parenthesis" {
            if !result.is_empty() && !result.ends_with(['\n', '(', '[', '{', '“', '‘']) {
                result.push(' ');
            }
            parenthesis_depth += 1;
            result.push('(');
        } else if kind == "close parenthesis" {
            if parenthesis_depth == 0 {
                result.push_str(command.as_str());
                end = command.end();
                continue;
            }
            trim_horizontal_end(&mut result);
            result.push(')');
            result.push_str(&captures[3]);
            parenthesis_depth -= 1;
            if next
                .is_some_and(|c| !matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\n' | ')' | ']'))
            {
                result.push(' ');
            }
        } else if matches!(kind.as_str(), "em dash" | "m dash") {
            if !result.is_empty() && !result.ends_with('\n') {
                result.push(' ');
            }
            result.push('—');
            if next.is_some_and(|c| !matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\n')) {
                result.push(' ');
            }
        } else if layout {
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

fn valid_paired_positions(text: &str) -> HashSet<usize> {
    let mut stack: Vec<(&'static str, usize)> = Vec::new();
    let mut paired_positions = Vec::new();
    let mut invalid = false;
    for captures in formatting_commands().captures_iter(text) {
        let command = captures.get(0).unwrap();
        let kind = captures[2]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let reported_quote =
            kind == "open quote" && is_reported_quote_introduction(text, command.start());
        if is_source_literal_or_comment(text, command.start()) {
            continue;
        }
        match kind.as_str() {
            "open quote" => {
                if !is_command_discussion(text, command.start()) || reported_quote {
                    stack.push(("quote", command.start()));
                }
            }
            "open parenthesis" => {
                if !is_command_discussion(text, command.start()) {
                    stack.push(("parenthesis", command.start()));
                }
            }
            "close quote" | "close parenthesis" => {
                let expected = if kind == "close quote" {
                    "quote"
                } else {
                    "parenthesis"
                };
                if stack
                    .last()
                    .is_none_or(|(open_kind, _)| *open_kind != expected)
                {
                    if is_command_discussion(text, command.start()) {
                        continue;
                    }
                    invalid = true;
                    continue;
                }
                match stack.pop() {
                    Some((open_kind, open_position)) if open_kind == expected => {
                        paired_positions.push(open_position);
                        paired_positions.push(command.start());
                    }
                    _ => invalid = true,
                }
            }
            _ => {}
        }
    }
    if invalid || !stack.is_empty() {
        HashSet::new()
    } else {
        paired_positions.into_iter().collect()
    }
}

fn follows_paired_close(text: &str, byte_index: usize, paired: &HashSet<usize>) -> bool {
    let mut close_end = None;
    for captures in formatting_commands().captures_iter(&text[..byte_index]) {
        let command = captures.get(0).unwrap();
        if paired.contains(&command.start())
            && matches!(
                captures[2]
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_ascii_lowercase()
                    .as_str(),
                "close quote" | "close parenthesis"
            )
        {
            close_end = Some(command.end());
        }
    }
    close_end.is_some_and(|end| text[end..byte_index].trim().is_empty())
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
    fn formats_paired_quotes_parentheses_and_em_dash() {
        let engine = TextEngine::default();
        let plain = AppContext::default();
        for (input, expected) in [
            (
                "She said insert open quote see you soon insert close quote insert period",
                "She said “see you soon”.",
            ),
            (
                "Alex said insert open quote see you soon insert close quote insert period",
                "Alex said “see you soon”.",
            ),
            (
                "Alex said, insert open quote see you soon insert close quote insert period",
                "Alex said, “see you soon”.",
            ),
            (
                "Insert open quote hello insert close quote is the title.",
                "“hello” is the title.",
            ),
            (
                "Insert open quote is this good insert close quote?",
                "“is this good”?",
            ),
            (
                "I like insert open parenthesis is this right insert close parenthesis.",
                "I like (is this right).",
            ),
            (
                "Keep this. Insert open quote do not insert close quote.",
                "Keep this. “do not”.",
            ),
            (
                "The meeting insert open parenthesis tomorrow insert close parenthesis is confirmed.",
                "The meeting (tomorrow) is confirmed.",
            ),
            (
                "We need a plan insert M dash today.",
                "We need a plan — today.",
            ),
            (
                "We need a plan insert M- today.",
                "We need a plan insert M- today.",
            ),
            (
                "Nested insert open quote outer insert open quote inner insert close quote end insert close quote",
                "Nested “outer ‘inner’ end”",
            ),
        ] {
            assert_eq!(
                engine.process(input, CleanupLevel::None, &plain).text,
                expected,
                "input: {input:?}"
            );
        }
    }

    #[test]
    fn malformed_pairs_and_discussion_remain_literal_and_protect_commands() {
        let engine = TextEngine::default();
        let plain = AppContext::default();
        for text in [
            "The phrase insert open quote is a command.",
            "The phrase insert open quote hello insert close quote is a command.",
            "Keep insert open quote an unfinished phrase",
            "Keep insert close quote without an opener",
            "Keep insert open parenthesis an unfinished phrase",
            "Keep insert open quote x insert open parenthesis y insert close quote insert close parenthesis",
        ] {
            assert_eq!(engine.process(text, CleanupLevel::None, &plain).text, text);
        }
        assert_eq!(
            engine
                .process(
                    "The phrase insert open quote is a command. Now insert comma please.",
                    CleanupLevel::None,
                    &plain,
                )
                .text,
            "The phrase insert open quote is a command. Now, please."
        );
        assert_eq!(
            engine
                .process(
                    "Keep this. insert open quote remove this scratch that insert close quote. End.",
                    CleanupLevel::None,
                    &plain,
                )
                .text,
            "Keep this. “remove this scratch that”. End."
        );
        assert!(super::super::extract_corrections(
            "Meet blue. insert open quote replace blue with red insert close quote"
        )
        .is_empty());
        assert_eq!(
            engine
                .process(
                    "Keep this. insert open quote remove this scratch that",
                    CleanupLevel::None,
                    &plain,
                )
                .text,
            "Keep this. insert open quote remove this scratch that"
        );
        assert_eq!(
            engine
                .process(
                    "Keep this. Insert open  quote remove this scratch that insert close quote.",
                    CleanupLevel::None,
                    &plain,
                )
                .text,
            "Keep this. “remove this scratch that”."
        );

        let code = AppContext {
            bundle_id: "com.todesktop.cursor".into(),
            window_title: "main.rs".into(),
        };
        let source = "insert open quote text insert close quote insert M dash";
        assert_eq!(
            engine.process(source, CleanupLevel::None, &code).text,
            source
        );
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
