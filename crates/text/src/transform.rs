use crate::{Snippet, VocabularyEntry};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CleanupLevel {
    None,
    Light,
    #[default]
    Medium,
    High,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AppContext {
    pub bundle_id: String,
    pub window_title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Chat,
    Email,
    Code,
    Terminal,
}

impl AppContext {
    pub fn tone(&self) -> Tone {
        let bundle = self.bundle_id.to_lowercase();
        let title = self.window_title.to_lowercase();
        if ["terminal", "iterm", "warp", "ghostty", "alacritty", "kitty"]
            .iter()
            .any(|s| bundle.contains(s))
        {
            Tone::Terminal
        } else if [
            "cursor",
            "windsurf",
            "vscode",
            "com.microsoft.vs",
            "xcode",
            "zed",
            "jetbrains",
            "sublimetext",
            "neovim",
        ]
        .iter()
        .any(|s| bundle.contains(s))
        {
            Tone::Code
        } else if ["mail", "outlook", "superhuman", "mimestream"]
            .iter()
            .any(|s| bundle.contains(s))
            || title.contains("gmail")
        {
            Tone::Email
        } else if [
            "slack", "discord", "messages", "telegram", "whatsapp", "teams",
        ]
        .iter()
        .any(|s| bundle.contains(s))
        {
            Tone::Chat
        } else {
            Tone::Plain
        }
    }

    pub fn preserves_whitespace(&self) -> bool {
        matches!(self.tone(), Tone::Code | Tone::Terminal)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessedText {
    pub text: String,
    /// A snippet's bytes are deliberate; bypass LLM editing for this result.
    pub snippet_expanded: bool,
}

/// Carries raw segments, so a later correction can revise earlier segments before
/// the caller commits the complete draft to the focused application.
#[derive(Clone, Debug, Default)]
pub struct DraftBuffer {
    raw: String,
}

impl DraftBuffer {
    pub fn append(&mut self, segment: &str) {
        if !self.raw.is_empty()
            && !self.raw.ends_with(char::is_whitespace)
            && !segment.starts_with(char::is_whitespace)
        {
            self.raw.push(' ');
        }
        self.raw.push_str(segment);
    }
    pub fn raw(&self) -> &str {
        &self.raw
    }
    pub fn clear(&mut self) {
        self.raw.clear();
    }
}

pub struct TextEngine {
    mappings: Vec<VocabularyEntry>,
    mapping_pattern: Option<Regex>,
    snippets: Vec<Snippet>,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new(Vec::new(), Vec::new())
    }
}

impl TextEngine {
    pub fn new(mut vocabulary: Vec<VocabularyEntry>, snippets: Vec<Snippet>) -> Self {
        vocabulary.retain(|entry| !entry.spoken.is_empty());
        vocabulary.sort_by_key(|entry| std::cmp::Reverse(entry.spoken.len()));
        let mapping_pattern = if vocabulary.is_empty() {
            None
        } else {
            Regex::new(&format!(
                "(?i)(?:{})",
                vocabulary
                    .iter()
                    .map(|entry| regex::escape(&entry.spoken))
                    .collect::<Vec<_>>()
                    .join("|")
            ))
            .ok()
        };
        Self {
            mappings: vocabulary,
            mapping_pattern,
            snippets,
        }
    }

    /// Processes the complete draft. Repeat freely on partial STT hypotheses:
    /// nothing is persisted or injected and commands are replayed from raw input.
    pub fn process(&self, raw: &str, level: CleanupLevel, context: &AppContext) -> ProcessedText {
        // Exact invocation prevents macros expanding inside ordinary conversation.
        // Match before all transformations so snippet code/whitespace is untouched.
        let invocation = raw
            .trim()
            .trim_end_matches(['.', '!', '?', ',', ';', ':', '。', '！', '？', '，'])
            .trim();
        if let Some(trigger) = strip_prefix_ascii(invocation, "insert snippet ") {
            if let Some(snippet) = self
                .snippets
                .iter()
                .find(|s| s.trigger.to_lowercase() == trigger.trim().to_lowercase())
            {
                return ProcessedText {
                    text: snippet.body.clone(),
                    snippet_expanded: true,
                };
            }
        }
        let mut text = backtrack(raw);
        text = format_numbered_list(&text);
        if let Some(pattern) = &self.mapping_pattern {
            text = replace_mappings(&text, pattern, &self.mappings);
        }
        if matches!(context.tone(), Tone::Code | Tone::Terminal) {
            text = format_identifiers(&text);
            // Existing code may intentionally use lowercase brand names as
            // identifiers. Jargon casing is only for prose-like dictation.
            if context.tone() == Tone::Code
                && !text.contains(['=', ';', '{', '}', '(', ')', '[', ']', '`'])
            {
                text = developer_jargon(&text);
            }
            if context.bundle_id.to_lowercase().contains("cursor")
                || context.bundle_id.to_lowercase().contains("windsurf")
            {
                text = file_tags()
                    .replace_all(&text, |captures: &Captures| {
                        let whole = captures.get(0).unwrap();
                        if is_protected_literal_or_comment(&text, whole.start()) {
                            whole.as_str().to_string()
                        } else {
                            format!("@{}", &captures[1])
                        }
                    })
                    .into_owned();
            }
        } else if level != CleanupLevel::None {
            text = remove_fillers(&text);
        }
        ProcessedText {
            text,
            snippet_expanded: false,
        }
    }
}

fn strip_prefix_ascii<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    value
        .get(..prefix.len())
        .filter(|s| s.eq_ignore_ascii_case(prefix))
        .and_then(|_| value.get(prefix.len()..))
}

fn commands() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(
            r"(?i)\bscratch that\b[,.!?;: ]*|\breplace\s+([^.!?\n]+?)\s+with\s+([^.!?\n]+)[.!?]?",
        )
        .unwrap()
    })
}

fn backtrack(raw: &str) -> String {
    replay_commands(raw).0
}

/// Returns only explicit spoken `replace X with Y` commands that actually
/// matched an earlier whole-word phrase in this draft at the point they were
/// spoken. Scratch commands are replayed first, so removed text cannot become
/// learning evidence. Never call this on LLM output. Record each result once per
/// original completed session; retries of the same audio are not new evidence.
pub fn extract_corrections(raw: &str) -> Vec<(String, String)> {
    replay_commands(raw).1
}

fn replay_commands(raw: &str) -> (String, Vec<(String, String)>) {
    let mut result = String::new();
    let mut corrections = Vec::new();
    let mut correction_positions = Vec::new();
    let mut end = 0;
    for captures in commands().captures_iter(raw) {
        let command = captures.get(0).unwrap();
        result.push_str(&raw[end..command.start()]);
        if is_protected_literal_or_comment(raw, command.start()) {
            result.push_str(command.as_str());
        } else if let (Some(old), Some(new)) = (captures.get(1), captures.get(2)) {
            let pattern =
                Regex::new(&format!("(?i){}", regex::escape(old.as_str().trim()))).unwrap();
            if let Some(found) = pattern
                .find_iter(&result)
                .filter(|m| has_word_boundaries(&result, m.start(), m.end()))
                .last()
            {
                result.replace_range(found.range(), new.as_str().trim());
                let correction = (old.as_str().trim().into(), new.as_str().trim().into());
                if !corrections.contains(&correction) {
                    corrections.push(correction);
                    correction_positions.push(result.len());
                }
                result = result.trim_end_matches(' ').to_string();
            } else {
                result.push_str(command.as_str());
            }
        } else {
            // "Scratch that" removes only the most recent clause/sentence. A
            // trailing sentence delimiter belongs to that clause, not an empty one.
            let trimmed =
                result.trim_end_matches(|c: char| c.is_whitespace() || ".!?;,:".contains(c));
            let boundary = trimmed
                .rfind(['.', '!', '?', ';', ',', '\n'])
                .map(|i| i + 1)
                .unwrap_or(0);
            result.truncate(boundary);
            let mut kept = Vec::new();
            let mut kept_positions = Vec::new();
            for (correction, position) in corrections.into_iter().zip(correction_positions) {
                if position <= boundary {
                    kept.push(correction);
                    kept_positions.push(position);
                }
            }
            corrections = kept;
            correction_positions = kept_positions;
            if !result.is_empty() && !result.ends_with('\n') {
                result.push(' ');
            }
        }
        end = command.end();
    }
    result.push_str(&raw[end..]);
    (result, corrections)
}

/// Command words inside source literals/comments are content, not controls.
fn is_protected_literal_or_comment(text: &str, byte_index: usize) -> bool {
    let prefix = &text[..byte_index];
    let line_start = prefix.rfind('\n').map_or(0, |i| i + 1);
    let line = &prefix[line_start..];
    if line.contains("//") || line.trim_start().starts_with('#') {
        return true;
    }
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < byte_index {
        let c = text[i..].chars().next().unwrap();
        let width = c.len_utf8();
        if escaped {
            escaped = false;
        } else if c == '\\' && quote.is_some() {
            escaped = true;
        } else if c == '`' {
            if i + 3 <= byte_index && bytes.get(i..i + 3) == Some(b"```") {
                quote = if quote == Some('f') { None } else { Some('f') };
                i += 3;
                continue;
            }
            quote = if quote == Some('`') {
                None
            } else if quote.is_none() {
                Some('`')
            } else {
                quote
            };
        } else if c == '"' || c == '\'' {
            if quote == Some(c) {
                quote = None;
            } else if quote.is_none()
                && (c == '"'
                    || !text[..i]
                        .chars()
                        .next_back()
                        .is_some_and(|previous| previous.is_alphanumeric()))
            {
                quote = Some(c);
            }
        }
        i += width;
    }
    quote.is_some()
}

fn list_commands() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"(?i)\b(start numbered list|next point|end list)\b[,:; ]*").unwrap()
    })
}

fn format_numbered_list(text: &str) -> String {
    let mut result = String::new();
    let mut end = 0;
    let mut point = 0;
    for captures in list_commands().captures_iter(text) {
        let command = captures.get(0).unwrap();
        result.push_str(&text[end..command.start()]);
        if is_protected_literal_or_comment(text, command.start()) {
            result.push_str(command.as_str());
        } else {
            match captures[1].to_ascii_lowercase().as_str() {
                "start numbered list" if point == 0 => {
                    trim_spaces_end(&mut result);
                    if !result.is_empty() && !result.ends_with('\n') {
                        result.push('\n');
                    }
                    result.push_str("1. ");
                    point = 1;
                }
                "next point" if point > 0 => {
                    trim_spaces_end(&mut result);
                    point += 1;
                    result.push_str(&format!("\n{point}. "));
                }
                "end list" if point > 0 => {
                    trim_spaces_end(&mut result);
                    result.push('\n');
                    point = 0;
                }
                _ => result.push_str(command.as_str()),
            }
        }
        end = command.end();
    }
    result.push_str(&text[end..]);
    result
}

fn trim_spaces_end(text: &mut String) {
    text.truncate(text.trim_end_matches([' ', '\t']).len());
}

fn has_word_boundaries(text: &str, start: usize, end: usize) -> bool {
    // Use the regex Unicode definition of word characters (including combining
    // marks), rather than ASCII boundaries that corrupt non-English proper nouns.
    static WORD: OnceLock<Regex> = OnceLock::new();
    let word = WORD.get_or_init(|| Regex::new(r"^\w$").unwrap());
    let is_word = |c: char| word.is_match(c.encode_utf8(&mut [0; 4]));
    let first = text[start..end].chars().next().is_some_and(is_word);
    let last = text[start..end].chars().next_back().is_some_and(is_word);
    (!first || !text[..start].chars().next_back().is_some_and(is_word))
        && (!last || !text[end..].chars().next().is_some_and(is_word))
}

fn replace_mappings(text: &str, pattern: &Regex, entries: &[VocabularyEntry]) -> String {
    pattern
        .replace_all(text, |captures: &Captures| {
            let matched = captures.get(0).unwrap();
            if is_protected_literal_or_comment(text, matched.start()) {
                return matched.as_str().to_string();
            }
            if has_word_boundaries(text, matched.start(), matched.end()) {
                let key = matched.as_str().to_lowercase();
                if let Some(entry) = entries.iter().find(|e| e.spoken.to_lowercase() == key) {
                    return entry.written.clone();
                }
            }
            matched.as_str().to_string()
        })
        .into_owned()
}

fn remove_fillers(text: &str) -> String {
    static FILLER: OnceLock<Regex> = OnceLock::new();
    static BEFORE_PUNCTUATION: OnceLock<Regex> = OnceLock::new();
    let filler =
        FILLER.get_or_init(|| Regex::new(r"(?i)\b(?:u+m+|u+h+|erm)\b[ \t]*[,;]?[ \t]*").unwrap());
    let punctuation = BEFORE_PUNCTUATION.get_or_init(|| Regex::new(r"[ \t]+([,.!?;:])").unwrap());
    // "Like" is meaningful in too many sentences for unconditional stripping;
    // the optional editor removes it only when it is an actual discourse filler.
    let result = filler.replace_all(text, "");
    punctuation.replace_all(&result, "$1").into_owned()
}

fn format_identifiers(text: &str) -> String {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    let regex = REGEX.get_or_init(|| {
        Regex::new(r"(?i)\b(camel case|snake case)\s+([\p{L}\p{N}_ ]+?)\s+end name\b").unwrap()
    });
    regex
        .replace_all(text, |captures: &Captures| {
            let whole = captures.get(0).unwrap();
            if is_protected_literal_or_comment(text, whole.start()) {
                return whole.as_str().to_string();
            }
            let words: Vec<String> = captures[2]
                .split_whitespace()
                .map(str::to_lowercase)
                .collect();
            if captures[1].eq_ignore_ascii_case("snake case") {
                words.join("_")
            } else {
                words
                    .into_iter()
                    .enumerate()
                    .map(|(index, word)| {
                        if index == 0 {
                            word
                        } else {
                            let mut chars = word.chars();
                            chars
                                .next()
                                .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
                                .unwrap_or_default()
                        }
                    })
                    .collect()
            }
        })
        .into_owned()
}

fn developer_jargon(text: &str) -> String {
    static ENTRIES: OnceLock<Vec<VocabularyEntry>> = OnceLock::new();
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let entries = ENTRIES.get_or_init(|| {
        [
            ("kubernetes", "Kubernetes"),
            ("neovim", "Neovim"),
            ("rust", "Rust"),
            ("typescript", "TypeScript"),
            ("javascript", "JavaScript"),
            ("postgresql", "PostgreSQL"),
            ("github", "GitHub"),
        ]
        .into_iter()
        .map(|(spoken, written)| VocabularyEntry {
            spoken: spoken.into(),
            written: written.into(),
        })
        .collect()
    });
    let pattern = PATTERN.get_or_init(|| {
        Regex::new("(?i)kubernetes|neovim|rust|typescript|javascript|postgresql|github").unwrap()
    });
    replace_mappings(text, pattern, entries)
}

fn file_tags() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| Regex::new(r"(?i)\bmention file\s+([\w./-]+)\s+end file\b").unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plain(text: &str) -> String {
        TextEngine::default()
            .process(text, CleanupLevel::Light, &AppContext::default())
            .text
    }

    #[test]
    fn filler_removal_keeps_semantic_like_and_substrings() {
        assert_eq!(
            plain("um I like plum and hummus, uh, very much."),
            "I like plum and hummus, very much."
        );
        assert_eq!(
            TextEngine::default()
                .process("um I like it", CleanupLevel::None, &AppContext::default())
                .text,
            "um I like it"
        );
    }

    #[test]
    fn scratch_that_revises_a_previous_segment_and_repeated_commands() {
        let mut draft = DraftBuffer::default();
        draft.append("Keep this sentence. Meet on Tuesday.");
        draft.append("scratch that Meet on Wednesday.");
        assert_eq!(plain(draft.raw()), "Keep this sentence. Meet on Wednesday.");
        assert_eq!(
            plain("First. Second. scratch that scratch that Third."),
            "Third."
        );
    }

    #[test]
    fn targeted_correction_replaces_last_whole_word_only() {
        assert_eq!(
            plain("Tuesday works. Tuesday. replace Tuesday with Wednesday."),
            "Tuesday works. Wednesday."
        );
        assert_eq!(
            plain("Tuesdayish. replace Tuesday with Wednesday."),
            "Tuesdayish. replace Tuesday with Wednesday."
        );
    }

    #[test]
    fn learning_evidence_requires_an_applied_explicit_spoken_correction() {
        assert_eq!(
            extract_corrections("Meet José. replace José with Josée."),
            vec![("José".into(), "Josée".into())]
        );
        assert!(extract_corrections("replace Tuesday with Wednesday.").is_empty());
        assert!(extract_corrections("Tuesdayish. replace Tuesday with Wednesday.").is_empty());
        assert!(
            extract_corrections("Meet Tuesday. scratch that replace Tuesday with Wednesday.")
                .is_empty()
        );
        assert_eq!(
            extract_corrections("n cube. replace n cube with NCube. replace NCube with NCUBE."),
            vec![
                ("n cube".into(), "NCube".into()),
                ("NCube".into(), "NCUBE".into())
            ]
        );
    }

    #[test]
    fn numbered_lists_require_explicit_start_and_can_end() {
        assert_eq!(
            plain("The next point is subtle."),
            "The next point is subtle."
        );
        assert_eq!(
            plain("Tasks: start numbered list ship it next point test it end list Thanks."),
            "Tasks:\n1. ship it\n2. test it\nThanks."
        );
    }

    #[test]
    fn vocabulary_respects_unicode_and_never_cascades() {
        let engine = TextEngine::new(
            vec![
                VocabularyEntry {
                    spoken: "cafe".into(),
                    written: "Café".into(),
                },
                VocabularyEntry {
                    spoken: "Café".into(),
                    written: "coffee".into(),
                },
                VocabularyEntry {
                    spoken: "c++".into(),
                    written: "C++".into(),
                },
            ],
            vec![],
        );
        assert_eq!(
            engine
                .process(
                    "cafe cafee cafe\u{301} cafeté c++ Café",
                    CleanupLevel::None,
                    &AppContext::default()
                )
                .text,
            "Café cafee cafe\u{301} cafeté C++ coffee"
        );
    }

    #[test]
    fn exact_snippets_preserve_every_byte_and_do_not_expand_in_prose() {
        let body = "\nfn um() {\n\t// scratch that\n}\n";
        let engine = TextEngine::new(
            vec![],
            vec![Snippet {
                trigger: "sample".into(),
                body: body.into(),
            }],
        );
        let result = engine.process(
            "Insert snippet sample.",
            CleanupLevel::High,
            &AppContext::default(),
        );
        assert!(result.snippet_expanded);
        assert_eq!(result.text, body);
        assert_eq!(
            engine
                .process(
                    "insert snippet sample,",
                    CleanupLevel::Light,
                    &AppContext::default()
                )
                .text,
            body
        );
        assert!(
            !engine
                .process(
                    "please insert snippet sample",
                    CleanupLevel::High,
                    &AppContext::default()
                )
                .snippet_expanded
        );
    }

    #[test]
    fn coding_preserves_whitespace_and_has_bounded_identifier_commands() {
        let context = AppContext {
            bundle_id: "com.todesktop.cursor".into(),
            window_title: "main.rs".into(),
        };
        let engine = TextEngine::default();
        assert_eq!(
            engine
                .process("\n\tlet um = 2;\n", CleanupLevel::High, &context)
                .text,
            "\n\tlet um = 2;\n"
        );
        assert_eq!(engine.process("camel case request user id end name snake case HTTP response end name mention file src/main.rs end file", CleanupLevel::High, &context).text, "requestUserId http_response @src/main.rs");
    }

    #[test]
    fn literal_command_words_are_not_executed_and_terminal_case_is_exact() {
        let context = AppContext {
            bundle_id: "com.googlecode.iterm2".into(),
            window_title: "shell".into(),
        };
        assert_eq!(
            TextEngine::default()
                .process(
                    r#"let message = "scratch that";"#,
                    CleanupLevel::None,
                    &context
                )
                .text,
            r#"let message = "scratch that";"#
        );
        assert_eq!(
            TextEngine::default()
                .process("git checkout rust", CleanupLevel::Medium, &context)
                .text,
            "git checkout rust"
        );
        let code = AppContext {
            bundle_id: "com.todesktop.cursor".into(),
            window_title: "main.rs".into(),
        };
        let source = r#"let s = "start numbered list next point camel case name end name mention file x.rs end file scratch that"; // don't scratch that"#;
        assert_eq!(
            TextEngine::default()
                .process(source, CleanupLevel::None, &code)
                .text,
            source
        );
    }

    #[test]
    fn scratch_discards_corrections_and_repeated_observations_are_deduplicated() {
        assert!(
            extract_corrections("Meet Tuesday. replace Tuesday with Wednesday. scratch that")
                .is_empty()
        );
        assert_eq!(
            extract_corrections(
                "Meet Tuesday. replace Tuesday with Wednesday. replace Tuesday with Wednesday."
            ),
            vec![("Tuesday".into(), "Wednesday".into())]
        );
    }

    #[test]
    fn tone_routes_by_known_bundle_and_email_window() {
        assert_eq!(
            AppContext {
                bundle_id: "com.googlecode.iterm2".into(),
                window_title: "".into()
            }
            .tone(),
            Tone::Terminal
        );
        assert_eq!(
            AppContext {
                bundle_id: "com.google.Chrome".into(),
                window_title: "Inbox - Gmail".into()
            }
            .tone(),
            Tone::Email
        );
    }
}
