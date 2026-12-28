use crate::{Snippet, VocabularyEntry};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

mod autocorrect;
mod fillers;
mod formatting;
mod grammar;
mod long_form;
mod phone;
mod quantities;
mod snippets;
mod spelling;
mod spoken_clock;
mod spoken_email;
mod spoken_math;
mod spoken_names;

pub(crate) use autocorrect::is_explicit_clock_context;
pub use autocorrect::{confirms_clock_review, needs_clock_review};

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
            "com.todesktop.230313mzl4w4u92",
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
    /// A replace command matched text that was already byte-for-byte identical.
    pub unchanged_replacement: bool,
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
                    unchanged_replacement: false,
                };
            }
        }
        let (protected_raw, snippet_replacements) = if context.preserves_whitespace() {
            (raw.to_owned(), Vec::new())
        } else {
            snippets::protect_inline(raw, &self.snippets, &self.mappings)
        };
        let (mut text, _, unchanged_replacement) = replay_commands(
            &protected_raw,
            !context.preserves_whitespace(),
            level == CleanupLevel::High && !context.preserves_whitespace(),
        );
        text = formatting::format_spoken_punctuation(&text, !context.preserves_whitespace());
        text = format_numbered_list(&text);
        if !context.preserves_whitespace() {
            text = format_bullet_list(&text);
        }
        let high_prose_cleaned = level == CleanupLevel::High && !context.preserves_whitespace();
        if high_prose_cleaned {
            text = fillers::remove_fillers(&text);
            text = autocorrect::autocorrect(&text, level);
            text = grammar::pronoun_agreement(&text, &self.mappings);
        }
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
            if !high_prose_cleaned {
                text = fillers::remove_fillers(&text);
                let revised = autocorrect::autocorrect(&text, level);
                text = if level == CleanupLevel::Medium
                    && revised != text
                    && raw.starts_with(char::is_uppercase)
                    && text.starts_with(char::is_lowercase)
                {
                    grammar::capitalize_sentence_starts(&revised, &self.mappings)
                } else {
                    revised
                };
            }
            if level == CleanupLevel::High {
                text = grammar::capitalize_sentence_starts(&text, &self.mappings);
            }
        }
        if matches!(level, CleanupLevel::Medium | CleanupLevel::High)
            && !context.preserves_whitespace()
        {
            text = spoken_email::normalize(&text);
            text = spoken_clock::normalize(&text);
            text = spoken_math::normalize(&text);
            text = spoken_names::normalize(&text);
            text = phone::normalize(&text);
            text = quantities::normalize(&text);
            text = long_form::normalize(&text);
        }
        let snippet_expanded = !snippet_replacements.is_empty();
        let text = snippets::restore(&text, &snippet_replacements);
        ProcessedText {
            text,
            snippet_expanded,
            unchanged_replacement: unchanged_replacement && !context.preserves_whitespace(),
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
            r"(?i)\bscratch that\b[,.!?;: ]*|(?:\breplace\s+([^.!?\n]+?)\s+with\s+([^.!?\n]+)|\bchange\s+((?:the\s+)?last\s+word)\s+to\s+([^.!?\n]+))[.!?]?",
        )
        .unwrap()
    })
}

/// Returns only explicit spoken `replace X with Y` commands that actually
/// matched an earlier whole-word phrase in this draft at the point they were
/// spoken. Scratch commands are replayed first, so removed text cannot become
/// learning evidence. Never call this on LLM output. Record each result once per
/// original completed session; retries of the same audio are not new evidence.
pub fn extract_corrections(raw: &str) -> Vec<(String, String)> {
    replay_commands(raw, true, false).1
}

fn replay_commands(
    raw: &str,
    prose: bool,
    allow_variant_recovery: bool,
) -> (String, Vec<(String, String)>, bool) {
    let mut result = String::new();
    let mut corrections = Vec::new();
    let mut correction_positions = Vec::new();
    let mut positional_edit_seen = false;
    let mut unchanged_replacement = false;
    let mut end = 0;
    for captures in commands().captures_iter(raw) {
        let command = captures.get(0).unwrap();
        result.push_str(&raw[end..command.start()]);
        if is_protected_literal_or_comment(raw, command.start())
            || is_command_discussion(raw, command.start())
            || (captures.get(1).is_none()
                && captures.get(3).is_none()
                && !command.as_str().contains(['.', '!', '?'])
                && is_literal_scratch_phrase(raw, command.end()))
        {
            result.push_str(command.as_str());
        } else if let Some((old, new, is_replace)) = captures
            .get(1)
            .zip(captures.get(2))
            .map(|(old, new)| (old, new, true))
            .or_else(|| {
                captures
                    .get(3)
                    .zip(captures.get(4))
                    .map(|(old, new)| (old, new, false))
            })
        {
            if has_dot_embedded_suffix(raw, new.end()) {
                result.push_str(command.as_str());
                end = command.end();
                continue;
            }
            let (positional_target, _) = split_trailing_scratch(new.as_str());
            let spelling_attempt = !matches!(
                spelling::resolve("", positional_target),
                spelling::SpelledTarget::NotSpelling
            );
            let ordinary_positional = is_last_word_phrase(old.as_str())
                && is_single_alphabetic_word(positional_target)
                && !contains_phrase(&result, "last word")
                && has_clear_boundary_before(raw, command.start());
            if is_replace
                && is_last_word_phrase(old.as_str())
                && !spelling_attempt
                && !has_clear_boundary_before(raw, command.start())
            {
                result.push_str(command.as_str());
                end = command.end();
                continue;
            }
            if !is_replace && is_last_word_phrase(old.as_str()) && !ordinary_positional {
                result.push_str(command.as_str());
                end = command.end();
                continue;
            }
            if is_last_word_phrase(old.as_str()) && (spelling_attempt || ordinary_positional) {
                if !prose {
                    result.push_str(command.as_str());
                    end = command.end();
                    continue;
                }
                let next_end = if spelling_attempt {
                    apply_positional_spelling(
                        &mut result,
                        new.as_str(),
                        raw,
                        command,
                        &mut corrections,
                        &mut correction_positions,
                        prose,
                    )
                } else {
                    apply_positional_word(&mut result, new.as_str(), command, raw, prose)
                };
                let Some(next_end) = next_end else {
                    result.push_str(command.as_str());
                    end = command.end();
                    continue;
                };
                positional_edit_seen = true;
                unchanged_replacement = false;
                end = next_end;
                continue;
            }
            let (replacement, followed_by_scratch) = split_trailing_scratch(new.as_str());
            if has_unfinished_scratch_suffix(new.as_str()) {
                result.push_str(command.as_str());
                end = command.end();
                continue;
            }
            let pattern =
                Regex::new(&format!("(?i){}", regex::escape(old.as_str().trim()))).unwrap();
            let spelling_resolution = spelling::resolve(old.as_str().trim(), replacement);
            let is_spelling_resolution =
                spelling_resolution != spelling::SpelledTarget::NotSpelling;
            if !prose && is_spelling_resolution {
                result.push_str(command.as_str());
                end = command.end();
                continue;
            }
            let mut recovered_span = None;
            let replacement = if prose {
                match spelling_resolution {
                    spelling::SpelledTarget::NotSpelling => replacement.to_string(),
                    spelling::SpelledTarget::Resolved(value) => value,
                    spelling::SpelledTarget::Invalid => {
                        let exact_named_match = allow_variant_recovery
                            && is_replace
                            && is_single_alphabetic_word(old.as_str().trim())
                            && has_clear_boundary_before(raw, command.start());
                        let found = if exact_named_match {
                            pattern
                                .find_iter(&result)
                                .filter(|m| has_word_boundaries(&result, m.start(), m.end()))
                                .filter(|m| !is_dot_embedded_token(&result, m.start(), m.end()))
                                .filter(|m| !is_protected_literal_or_comment(&result, m.start()))
                                .filter(|m| has_plain_word_edges(&result, m.start(), m.end()))
                                .last()
                                .filter(|m| m.as_str() == old.as_str().trim())
                        } else {
                            None
                        };
                        let Some(found) = found else {
                            result.push_str(command.as_str());
                            end = command.end();
                            continue;
                        };
                        let Some(value) = spelling::recover_nato(found.as_str(), replacement)
                        else {
                            result.push_str(command.as_str());
                            end = command.end();
                            continue;
                        };
                        recovered_span = Some((found.start(), found.end()));
                        value
                    }
                }
            } else {
                replacement.to_string()
            };
            // A spoken spelling can clarify a near-homophone, but only for
            // an unambiguous name immediately preceding this command.
            let nearby = if prose
                && is_replace
                && is_spelling_resolution
                && recovered_span.is_none()
                && has_clear_boundary_before(raw, command.start())
                && !pattern
                    .find_iter(&result)
                    .any(|m| has_word_boundaries(&result, m.start(), m.end()))
            {
                spelling::nearby_name(&result, old.as_str(), &replacement)
            } else {
                None
            };
            let nearby_span = nearby.as_ref().and_then(|name| {
                let start = result.rfind(name)?;
                let end = start + name.len();
                (has_word_boundaries(&result, start, end)
                    && !is_protected_literal_or_comment(&result, start)
                    && !is_dot_embedded_token(&result, start, end)
                    && result[end..].trim().chars().all(|c| matches!(c, '.' | '!')))
                .then_some((start, end))
            });
            if followed_by_scratch && replacement.trim().is_empty() {
                result.push_str(command.as_str());
            } else if let Some((found_start, found_end)) =
                recovered_span.or(nearby_span).or_else(|| {
                    pattern
                        .find_iter(&result)
                        .filter(|m| has_word_boundaries(&result, m.start(), m.end()))
                        .filter(|m| !is_dot_embedded_token(&result, m.start(), m.end()))
                        .last()
                        .filter(|m| !is_protected_literal_or_comment(&result, m.start()))
                        .map(|m| (m.start(), m.end()))
                })
            {
                let before_replace = followed_by_scratch.then(|| result.clone());
                let correction_count = corrections.len();
                let position_count = correction_positions.len();
                let exact_noop = prose
                    && is_replace
                    && !is_spelling_resolution
                    && result[found_start..found_end] == replacement;
                if result[found_start..found_end] != replacement {
                    result.replace_range(found_start..found_end, &replacement);
                    unchanged_replacement = false;
                    if is_replace && recovered_span.is_none() {
                        let correction = (
                            nearby.unwrap_or_else(|| old.as_str().trim().into()),
                            replacement,
                        );
                        if !corrections.contains(&correction) {
                            corrections.push(correction);
                            correction_positions.push(result.len());
                        }
                    }
                } else {
                    unchanged_replacement = exact_noop && !followed_by_scratch;
                }
                if followed_by_scratch {
                    let (removed, next_end) = apply_scratch(
                        &mut result,
                        &mut corrections,
                        &mut correction_positions,
                        raw,
                        command,
                        prose,
                    );
                    if removed {
                        unchanged_replacement = false;
                        if let Some(next_end) = next_end {
                            end = next_end;
                            continue;
                        }
                    } else {
                        result = before_replace.unwrap_or_default();
                        corrections.truncate(correction_count);
                        correction_positions.truncate(position_count);
                        unchanged_replacement = false;
                        result.push_str(command.as_str());
                    }
                    end = command.end();
                    continue;
                }
                apply_command_terminator(&mut result, command.as_str(), prose);
            } else {
                result.push_str(command.as_str());
            }
        } else {
            let (removed, next_end) = apply_scratch(
                &mut result,
                &mut corrections,
                &mut correction_positions,
                raw,
                command,
                prose,
            );
            if !removed {
                result.push_str(command.as_str());
            } else {
                unchanged_replacement = false;
                if let Some(next_end) = next_end {
                    end = next_end;
                    continue;
                }
            }
        }
        end = command.end();
    }
    result.push_str(&raw[end..]);
    if positional_edit_seen {
        corrections.clear();
    }
    (result, corrections, unchanged_replacement)
}

fn is_last_word_phrase(phrase: &str) -> bool {
    matches!(
        phrase.trim().to_ascii_lowercase().as_str(),
        "last word" | "the last word"
    )
}

fn is_single_alphabetic_word(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && value.chars().all(char::is_alphabetic)
}

fn contains_phrase(text: &str, phrase: &str) -> bool {
    let pattern = Regex::new(&format!("(?i){}", regex::escape(phrase.trim()))).unwrap();
    let found = pattern
        .find_iter(text)
        .any(|found| has_word_boundaries(text, found.start(), found.end()));
    found
}

fn has_clear_boundary_before(text: &str, byte_index: usize) -> bool {
    let prefix = text[..byte_index].trim_end();
    text[..byte_index]
        .trim_end()
        .chars()
        .next_back()
        .is_some_and(|ch| {
            matches!(ch, '.' | '!' | '?') || (ch == ',' && prefix.split_whitespace().count() >= 2)
        })
}

fn is_dot_embedded_token(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].chars().rev().take(2).collect::<Vec<_>>();
    let after = text[end..].chars().take(2).collect::<Vec<_>>();
    (before.len() == 2 && before[0] == '.' && before[1].is_alphanumeric())
        || (after.len() == 2 && after[0] == '.' && after[1].is_alphanumeric())
}

fn has_plain_word_edges(text: &str, start: usize, end: usize) -> bool {
    let safe_edge = |ch: Option<char>| {
        ch.is_none_or(|ch| ch.is_whitespace() || ".,!?:;’'\"()[]{}".contains(ch))
    };
    safe_edge(text[..start].chars().next_back()) && safe_edge(text[end..].chars().next())
}

fn has_dot_embedded_suffix(text: &str, byte_index: usize) -> bool {
    let suffix = &text[byte_index..];
    suffix
        .strip_prefix('.')
        .and_then(|rest| rest.chars().next())
        .is_some_and(char::is_alphanumeric)
}

fn apply_positional_word(
    result: &mut String,
    target: &str,
    command: regex::Match<'_>,
    raw: &str,
    prose: bool,
) -> Option<usize> {
    let (replacement, followed_by_scratch) = split_trailing_scratch(target);
    if !is_single_alphabetic_word(replacement) || has_unfinished_scratch_suffix(target) {
        return None;
    }
    let (word_start, word_end, old_word) = last_word_span(result)?;
    if matches!(old_word.to_ascii_lowercase().as_str(), "am" | "pm") {
        return None;
    }
    let before_replace = followed_by_scratch.then(|| result.clone());
    result.replace_range(word_start..word_end, replacement.trim());
    if followed_by_scratch {
        let mut corrections = Vec::new();
        let mut positions = Vec::new();
        let (removed, next_end) = apply_scratch(
            result,
            &mut corrections,
            &mut positions,
            raw,
            command,
            prose,
        );
        if !removed {
            *result = before_replace.unwrap_or_default();
            return None;
        }
        return Some(next_end.unwrap_or(command.end()));
    }
    apply_command_terminator(result, command.as_str(), prose);
    Some(command.end())
}

fn apply_command_terminator(result: &mut String, command: &str, prose: bool) {
    *result = result.trim_end_matches(' ').to_string();
    if let Some(punctuation @ ('.' | '!' | '?')) = command.chars().last() {
        if prose {
            if result.ends_with([',', ';', ':']) {
                result.pop();
                result.push(punctuation);
            } else if !result.ends_with(['.', '!', '?']) {
                result.push(punctuation);
            }
        }
    }
}

fn apply_positional_spelling(
    result: &mut String,
    target: &str,
    raw: &str,
    command: regex::Match<'_>,
    corrections: &mut Vec<(String, String)>,
    correction_positions: &mut Vec<usize>,
    prose: bool,
) -> Option<usize> {
    let (replacement, followed_by_scratch) = split_trailing_scratch(target);
    if has_unfinished_scratch_suffix(target) {
        return None;
    }
    let (word_start, word_end, old_word) = last_word_span(result)?;
    let spelling::SpelledTarget::Resolved(new_word) = spelling::resolve(&old_word, replacement)
    else {
        return None;
    };
    let before_replace = result.clone();
    result.replace_range(word_start..word_end, &new_word);
    if followed_by_scratch {
        let (removed, next_end) = apply_scratch(
            result,
            corrections,
            correction_positions,
            raw,
            command,
            prose,
        );
        if !removed {
            *result = before_replace;
            return None;
        }
        return Some(next_end.unwrap_or(command.end()));
    }
    apply_command_terminator(result, command.as_str(), prose);
    Some(command.end())
}

fn last_word_span(text: &str) -> Option<(usize, usize, String)> {
    let end = text
        .trim_end()
        .trim_end_matches([',', '.', '!', '?', ';', ':'])
        .len();
    let mut start = end;
    while start > 0 {
        let ch = text[..start].chars().next_back()?;
        if !ch.is_alphanumeric() && ch != '_' {
            break;
        }
        start -= ch.len_utf8();
    }
    if start == end || is_protected_literal_or_comment(text, start) {
        return None;
    }
    if text[..start]
        .chars()
        .next_back()
        .is_some_and(|ch| !ch.is_whitespace())
    {
        return None;
    }
    let word = text.get(start..end)?;
    if !word.chars().all(char::is_alphabetic) {
        return None;
    }
    Some((start, end, word.to_string()))
}

fn split_trailing_scratch(value: &str) -> (&str, bool) {
    let trimmed = value.trim_end();
    let Some(start) = trimmed.len().checked_sub("scratch that".len()) else {
        return (trimmed, false);
    };
    if !trimmed
        .get(start..)
        .is_some_and(|suffix| suffix.eq_ignore_ascii_case("scratch that"))
    {
        return (trimmed, false);
    }
    let Some(prefix) = trimmed.get(..start).map(str::trim_end) else {
        return (trimmed, false);
    };
    if let Some(replacement) = prefix.strip_suffix(',') {
        (replacement.trim_end(), true)
    } else {
        (trimmed, false)
    }
}

fn has_unfinished_scratch_suffix(value: &str) -> bool {
    let Some((_, suffix)) = value.trim_end().rsplit_once(',') else {
        return false;
    };
    let suffix = suffix.trim().to_ascii_lowercase();
    ["scratch", "scratch t", "scratch th", "scratch tha"].contains(&suffix.as_str())
}

fn apply_scratch(
    result: &mut String,
    corrections: &mut Vec<(String, String)>,
    correction_positions: &mut Vec<usize>,
    raw: &str,
    command: regex::Match<'_>,
    prose: bool,
) -> (bool, Option<usize>) {
    let trimmed = result.trim_end_matches(|c: char| c.is_whitespace() || ".!?;,:".contains(c));
    let boundary = trimmed
        .rfind(['.', '!', '?', ';', ',', '\n'])
        .map(|i| i + 1)
        .unwrap_or(0);
    let removed = &result[boundary..];
    if is_protected_literal_or_comment(result, boundary)
        || removed.contains(['"', '“', '”', '‘', '`'])
        || removed
            .split_whitespace()
            .any(|word| word.starts_with('\''))
    {
        return (false, None);
    }
    let sentence_start = boundary == 0 || result[..boundary].ends_with(['.', '!', '?', '\n']);
    result.truncate(boundary);
    if prose
        && command.end() == raw.len()
        && result.ends_with(',')
        && command.as_str().trim_end().ends_with(['.', '!', '?'])
    {
        result.pop();
        result.push('.');
    }
    let mut kept_corrections = Vec::new();
    let mut kept_positions = Vec::new();
    for (correction, position) in corrections.drain(..).zip(correction_positions.drain(..)) {
        if position <= boundary {
            kept_corrections.push(correction);
            kept_positions.push(position);
        }
    }
    *corrections = kept_corrections;
    *correction_positions = kept_positions;
    let tail = &raw[command.end()..];
    let tail_without_leading_space = tail.trim_start();
    let skipped_space = tail.len() - tail_without_leading_space.len();
    let word = tail_without_leading_space
        .split_whitespace()
        .next()
        .unwrap_or("");
    if !tail_without_leading_space.is_empty() && !result.is_empty() {
        if tail[..skipped_space].contains('\n') {
            result.push('\n');
        } else if !result.ends_with('\n') {
            result.push(' ');
        }
    }
    if prose
        && sentence_start
        && word.chars().all(|ch| ch.is_ascii_lowercase())
        && !matches!(word, "scratch" | "replace")
        && !word.is_empty()
    {
        result.push(word.as_bytes()[0].to_ascii_uppercase() as char);
        return (true, Some(command.end() + skipped_space + 1));
    }
    let next_end = (skipped_space > 0).then_some(command.end() + skipped_space);
    (true, next_end)
}

/// Spoken-command words are content when the speaker is describing, quoting,
/// or negating a command. Limit this check to the current sentence so earlier
/// prose does not disable a later dictation command.
fn is_command_discussion(text: &str, byte_index: usize) -> bool {
    // A segment boundary can insert punctuation after "says".
    let prefix =
        text[..byte_index].trim_end_matches(|c: char| c.is_whitespace() || ".!?".contains(c));
    let sentence_start = prefix
        .rfind(['.', '!', '?', '\n'])
        .map_or(0, |index| index + 1);
    let tail = &prefix[sentence_start..];
    static DISCUSSION: OnceLock<Regex> = OnceLock::new();
    let pattern = DISCUSSION.get_or_init(|| {
        Regex::new(
            r"(?ix)\b(?:
                    (?:say|says|said|saying|type|typed|read|reads|write|writes|wrote|literally|
                    quote[ds]?|discuss(?:es|ed|ing)?|phrase|words?|command|instruction|sentence|
                    caption|contains?|mention(?:ed|s)?|called|labelled|named)
                    (?:\s+(?:the|these|those|to|that|please|just|literally|words?|phrase|command)){0,3}
                |don['’]t|do\s+not|never|not|cannot|can['’]t|shouldn['’]t|wouldn['’]t
                |(?:should|could|would|will|might|must|can|please|to|let['’]s)
                |(?:how\s+do\s+i|(?:can|could|would|should|do)\s+(?:you|i|we|they|he|she))
            )[\s,:;–—-]*$",
        ).unwrap()
    });
    if pattern.is_match(tail) {
        return true;
    }
    static EXPLANATION: OnceLock<Regex> = OnceLock::new();
    EXPLANATION.get_or_init(|| Regex::new(
                r"(?i)^(?:scratch that|start numbered list|start(?: a)? bullet(?:ed)? list|end list|next point|next bullet)\s+(?:is|was|means|appears|refers|sounds|should be|used to be|should mention|comes next)\b"
    ).unwrap()).is_match(&text[byte_index..])
}

fn is_literal_scratch_phrase(text: &str, byte_index: usize) -> bool {
    static OBJECT: OnceLock<Regex> = OnceLock::new();
    OBJECT.get_or_init(|| Regex::new(
        r"(?i)^(?:itch|surface|coating|paint|finish|screen|glass|label|mark|spot|area|ticket|off|out)\b"
    ).unwrap()).is_match(text[byte_index..].trim_start())
}

/// Command words inside source literals/comments are content, not controls.
fn is_protected_literal_or_comment(text: &str, byte_index: usize) -> bool {
    is_source_literal_or_comment(text, byte_index) || is_inside_spoken_quote(text, byte_index)
}

fn is_source_literal_or_comment(text: &str, byte_index: usize) -> bool {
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
        } else if matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’') {
            let closes = matches!(
                (quote, c),
                (Some('“'), '”') | (Some('‘'), '’') | (Some('"'), '"') | (Some('\''), '\'')
            );
            // A contraction inside a single-quoted literal does not close it.
            if matches!(c, '\'' | '’')
                && text[..i].ends_with(char::is_alphanumeric)
                && text[i + width..].starts_with(char::is_alphanumeric)
            {
                i += width;
                continue;
            }
            if closes {
                quote = None;
            } else if quote.is_none()
                && (matches!(c, '"' | '“' | '‘')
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

fn is_inside_spoken_quote(text: &str, byte_index: usize) -> bool {
    static QUOTE_COMMAND: OnceLock<Regex> = OnceLock::new();
    let regex = QUOTE_COMMAND
        .get_or_init(|| Regex::new(r"(?i)\binsert[ \t]+(open|close)[ \t]+quote\b").unwrap());
    let mut depth = 0usize;
    for captures in regex.captures_iter(&text[..byte_index]) {
        let command = captures.get(0).unwrap();
        if is_source_literal_or_comment(text, command.start()) {
            continue;
        }
        if captures[1].eq_ignore_ascii_case("open") {
            if !is_command_discussion(text, command.start())
                || is_reported_quote_introduction(text, command.start())
            {
                depth += 1;
            }
        } else {
            depth = depth.saturating_sub(1);
        }
    }
    depth > 0
}

fn is_reported_quote_introduction(text: &str, byte_index: usize) -> bool {
    static INTRODUCTION: OnceLock<Regex> = OnceLock::new();
    let prefix = text[..byte_index]
        .trim_end_matches(char::is_whitespace)
        .trim_end_matches([',', ';', ':']);
    let sentence_start = prefix
        .rfind(['.', '!', '?', '\n'])
        .map_or(0, |index| index + 1);
    INTRODUCTION
        .get_or_init(|| Regex::new(r"(?i)\bsaid$").unwrap())
        .is_match(&prefix[sentence_start..])
}

fn list_commands() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"(?i)\b(start numbered list|next point|end list|and list)\b[,:; ]*").unwrap()
    })
}

fn bullet_list_commands() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(
            r"(?i)\b(start(?: a)? bullet(?:ed)? list|next point|next bullet|end list|and list)\b[,:;.!? \t]*",
        )
        .unwrap()
    })
}

fn format_bullet_list(text: &str) -> String {
    let mut result = String::new();
    let mut end = 0;
    let mut active = false;
    let mut item_start = 0;
    let mut marker_start = 0;
    let mut marker_added_newline = false;
    let mut completed_items = 0;

    for captures in bullet_list_commands().captures_iter(text) {
        let command = captures.get(0).unwrap();
        result.push_str(&text[end..command.start()]);
        let spoken = captures[1].to_ascii_lowercase();
        let active_text = active && !result[item_start..].trim().is_empty();
        let active_list_item = active
            && matches!(
                result[item_start..].trim().to_ascii_lowercase().as_str(),
                "read" | "write" | "type"
            );
        let ordinary_bullet_mention =
            spoken == "next bullet" && is_next_bullet_mention(text, command.start(), command.end());
        let terminal_and_list = spoken == "and list"
            && active
            && completed_items > 0
            && active_text
            && text[command.end()..]
                .trim()
                .trim_end_matches(['.', '!', '?', ',', ';', ':'])
                .is_empty();
        if is_protected_literal_or_comment(text, command.start())
            || ordinary_bullet_mention
            || is_bullet_start_discussion(text, command.start(), &spoken)
            || (is_command_discussion(text, command.start()) && !active_list_item)
        {
            result.push_str(command.as_str());
        } else if spoken.starts_with("start ") {
            if !active {
                trim_spaces_end(&mut result);
                if result.ends_with("\n.") && has_numbered_list_item(&result) {
                    result.pop();
                }
                marker_start = result.len();
                marker_added_newline = !result.is_empty() && !result.ends_with('\n');
                if marker_added_newline {
                    result.push('\n');
                }
                result.push_str("• ");
                item_start = result.len();
                active = true;
            } else {
                result.push_str(command.as_str());
            }
        } else if spoken == "next point" || spoken == "next bullet" {
            if active && active_text {
                trim_spaces_end(&mut result);
                if result.ends_with(',') {
                    result.pop();
                }
                completed_items += 1;
                result.push('\n');
                marker_start = result.len();
                marker_added_newline = true;
                result.push_str("• ");
                item_start = result.len();
            } else if !active {
                result.push_str(command.as_str());
            }
        } else if spoken == "end list" || terminal_and_list {
            if active {
                let has_item = !result[item_start..].trim().is_empty();
                trim_spaces_end(&mut result);
                if has_item && result.ends_with(',') {
                    result.pop();
                }
                if !has_item {
                    result.truncate(marker_start);
                    if completed_items == 0 && marker_added_newline && result.ends_with('\n') {
                        result.pop();
                    }
                    if !text[command.end()..].trim().is_empty()
                        && !text[command.end()..].starts_with('\n')
                        && !result.is_empty()
                        && !result.ends_with('\n')
                    {
                        result.push(' ');
                    }
                } else if !text[command.end()..].starts_with('\n') {
                    result.push('\n');
                }
                active = false;
            } else {
                result.push_str(command.as_str());
            }
        } else {
            result.push_str(command.as_str());
        }
        end = command.end();
    }
    result.push_str(&text[end..]);
    if active && result[item_start..].trim().is_empty() {
        result.truncate(marker_start);
        if completed_items == 0 && marker_added_newline && result.ends_with('\n') {
            result.pop();
        }
    }
    result
}

fn is_next_bullet_mention(text: &str, start: usize, end: usize) -> bool {
    let prefix = text[..start]
        .trim_end_matches(char::is_whitespace)
        .trim_end_matches([',', ';', ':']);
    let sentence_start = prefix
        .rfind(['.', '!', '?', '\n'])
        .map_or(0, |index| index + 1);
    let prior = prefix[sentence_start..]
        .split_whitespace()
        .last()
        .unwrap_or("")
        .to_ascii_lowercase();
    let following = text[end..].trim_start().to_ascii_lowercase();
    matches!(prior.as_str(), "the" | "a" | "an" | "this" | "that")
        || [
            "is ",
            "is.",
            "was ",
            "was.",
            "should ",
            "could ",
            "would ",
            "will ",
            "can ",
            "might ",
            "must ",
            "means ",
            "refers to ",
            "comes next",
            "point ",
        ]
        .iter()
        .any(|continuation| following.starts_with(continuation))
}

fn is_bullet_start_discussion(text: &str, start: usize, spoken: &str) -> bool {
    if !spoken.starts_with("start ") {
        return false;
    }
    let prefix = text[..start].trim_end_matches(char::is_whitespace);
    let sentence_start = prefix
        .rfind(['.', '!', '?', '\n'])
        .map_or(0, |index| index + 1);
    matches!(
        prefix[sentence_start..]
            .split_whitespace()
            .last()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "use" | "uses" | "used"
    )
}

fn has_numbered_list_item(text: &str) -> bool {
    static NUMBERED_ITEM: OnceLock<Regex> = OnceLock::new();
    NUMBERED_ITEM
        .get_or_init(|| Regex::new(r"(?m)^\d+\. ").unwrap())
        .is_match(text)
}

fn format_numbered_list(text: &str) -> String {
    let mut result = String::new();
    let mut end = 0;
    let mut point = 0;
    for captures in list_commands().captures_iter(text) {
        let command = captures.get(0).unwrap();
        result.push_str(&text[end..command.start()]);
        let spoken_command = captures[1].to_ascii_lowercase();
        let current_item = text[end..command.start()].trim().to_ascii_lowercase();
        let active_list_item =
            point > 0 && matches!(current_item.as_str(), "read" | "write" | "type");
        if is_protected_literal_or_comment(text, command.start())
            || (is_command_discussion(text, command.start()) && !active_list_item)
        {
            result.push_str(command.as_str());
        } else {
            let terminal_and_list = spoken_command == "and list"
                && point >= 2
                && text[command.end()..]
                    .trim()
                    .trim_end_matches(['.', '!', '?', ',', ';', ':'])
                    .is_empty();
            match spoken_command.as_str() {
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
                "end list" | "and list"
                    if point > 0 && (spoken_command == "end list" || terminal_and_list) =>
                {
                    trim_spaces_end(&mut result);
                    result.push('\n');
                    point = 0;
                    if matches!(text[command.end()..].trim(), "." | "!" | "?") {
                        end = text.len();
                        continue;
                    }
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

fn format_identifiers(text: &str) -> String {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    let regex = REGEX.get_or_init(|| {
        Regex::new(
            r"(?i)\b(camel|snake|pascal|kebab)[ \t]+case[ \t]+([\p{L}\p{N}_]+(?:[ \t]+[\p{L}\p{N}_]+)*?)[ \t]+(end[ \t]+name|and[ \t]+name)\b([.!?]?)",
        )
        .unwrap()
    });
    regex
        .replace_all(text, |captures: &Captures| {
            let whole = captures.get(0).unwrap();
            if is_protected_literal_or_comment(text, whole.start())
                || is_command_discussion(text, whole.start())
                || is_identifier_command_discussion(text, whole.start())
            {
                return whole.as_str().to_string();
            }
            let words: Vec<String> = captures[2]
                .split_whitespace()
                .map(str::to_lowercase)
                .collect();
            let and_name = captures[3]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .eq_ignore_ascii_case("and name");
            let after = text[whole.end()..].trim();
            let before = text[..whole.start()].trim();
            if and_name && (words.len() < 2 || !after.is_empty() || !before.is_empty()) {
                return whole.as_str().to_string();
            }
            let formatted = match captures[1].to_ascii_lowercase().as_str() {
                "snake" => words.join("_"),
                "kebab" => words.join("-"),
                "pascal" => words
                    .into_iter()
                    .map(|word| capitalize_identifier_word(&word))
                    .collect(),
                _ => words
                    .into_iter()
                    .enumerate()
                    .map(|(index, word)| {
                        if index == 0 {
                            word
                        } else {
                            capitalize_identifier_word(&word)
                        }
                    })
                    .collect(),
            };
            if and_name {
                formatted
            } else {
                formatted + &captures[4]
            }
        })
        .into_owned()
}

fn capitalize_identifier_word(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

fn is_identifier_command_discussion(text: &str, byte_index: usize) -> bool {
    static DISCUSSION: OnceLock<Regex> = OnceLock::new();
    let prefix = text[..byte_index].trim_end_matches(char::is_whitespace);
    let sentence_start = prefix
        .rfind(['.', '!', '?', '\n'])
        .map_or(0, |index| index + 1);
    DISCUSSION
        .get_or_init(|| {
            Regex::new(
                r"(?i)(?:\b(?:we|i|they|you)\s+(?:use|prefer|recommend|follow)|\b(?:the|this|our)\s+(?:docs?|documentation|guide|example|team|project|codebase|style|convention)\s+(?:say|says|use|uses|prefer|prefers|recommend|recommends|follow|follows))\s*$",
            )
            .unwrap()
        })
        .is_match(&prefix[sentence_start..])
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
        assert_eq!(plain("First. Second. scratch that"), "First.");
        assert_eq!(
            plain("Deploy the worker scratch that deploy the scheduler."),
            "Deploy the scheduler."
        );
    }

    #[test]
    fn command_words_in_reported_speech_and_prose_are_literals() {
        for text in [
            "The error says scratch that when the token expires.",
            "The docs said scratch that was the old command.",
            "Type scratch that to clear the draft.",
            "Read literally scratch that from the transcript.",
            "The phrase replace blue with green is only an example.",
            "Never replace blue with green in this example.",
            "I need to scratch that itch before the review.",
            "Polish the scratch that surface before painting.",
        ] {
            assert_eq!(plain(text), text, "unexpected command in {text:?}");
        }

        let text = "We shipped blue. The log says replace blue with green.";
        assert_eq!(plain(text), text);
        assert!(extract_corrections(text).is_empty());
    }

    #[test]
    fn commands_respect_curly_quotes_comments_and_quoted_targets() {
        let quoted = "The note says “scratch that” after the deploy.";
        assert_eq!(plain(quoted), quoted);
        let comment = "let color = \"blue\"; // replace blue with green";
        let context = AppContext {
            bundle_id: "com.todesktop.230313mzl4w4u92".into(),
            window_title: "main.rs".into(),
        };
        assert_eq!(
            TextEngine::default()
                .process(comment, CleanupLevel::None, &context)
                .text,
            comment
        );
        let quoted_target = "The config says ‘blue’. replace blue with green.";
        assert_eq!(plain(quoted_target), quoted_target);
        assert!(extract_corrections(quoted_target).is_empty());
    }

    #[test]
    fn successful_replace_preserves_terminator_and_following_prose() {
        assert_eq!(
            plain("The database is healthy replace database with primary cluster."),
            "The primary cluster is healthy."
        );
        assert_eq!(
            plain("The database is healthy replace database with primary cluster. Keep watching."),
            "The primary cluster is healthy. Keep watching."
        );
        assert_eq!(
            plain("Meet Tuesday, replace Tuesday with Wednesday."),
            "Meet Wednesday."
        );
    }

    #[test]
    fn comma_scratch_after_replace_discards_the_revised_sentence_without_learning() {
        let source = "Keep this. Book a room for Monday, replace Monday with Friday, scratch that.";
        assert_eq!(plain(source), "Keep this.");
        assert!(extract_corrections(source).is_empty());
        assert_eq!(
            plain("Book a room for Monday, replace Monday with Friday, scratch that."),
            ""
        );
        assert_eq!(
            plain("Keep this. Monday is coming, replace Monday with Friday, scratch that."),
            "Keep this."
        );
        assert_eq!(
            plain(
                "Keep this. Book Monday, replace Monday with Friday, scratch that. send it later."
            ),
            "Keep this. Send it later."
        );
        assert_eq!(
            plain("Keep this. Book Monday, replace Monday with Friday, scratch that.\u{00a0}send it later."),
            "Keep this. Send it later."
        );
        assert_eq!(
            plain(
                "Keep this. Book Monday, replace Monday with Friday, scratch that.\nsend it later."
            ),
            "Keep this.\nSend it later."
        );
        assert_eq!(
            plain(
                "Keep this. Book Monday, replace Monday with Friday, scratch that. Send it later."
            ),
            "Keep this. Send it later."
        );

        let unmatched =
            "Keep this. Book a room for Monday, replace Tuesday with Friday, scratch that.";
        assert_eq!(plain(unmatched), unmatched);
        assert!(extract_corrections(unmatched).is_empty());
        assert_eq!(
            plain("Book a room for Monday, replace Monday with Friday, scratch that itch."),
            "Book a room for Friday, scratch that itch."
        );
        assert_eq!(
            plain("Book a room for Monday, replace Monday with Friday, then call Ana."),
            "Book a room for Friday, then call Ana."
        );
        let malformed = "Meet Monday. replace Monday with , scratch that.";
        assert_eq!(plain(malformed), malformed);
        assert!(extract_corrections(malformed).is_empty());
        let unfinished = "Meet Monday. replace Monday with Friday, scratch";
        assert_eq!(plain(unfinished), unfinished);
        assert!(extract_corrections(unfinished).is_empty());
        let quoted = "The note says ‘replace Monday with Friday, scratch that.’";
        assert_eq!(plain(quoted), quoted);
        assert!(extract_corrections(quoted).is_empty());
        let code = AppContext {
            bundle_id: "com.todesktop.cursor".into(),
            window_title: "main.rs".into(),
        };
        let quoted =
            "let s = \"Book a room for Monday, replace Monday with Friday, scratch that.\";";
        assert_eq!(
            TextEngine::default()
                .process(quoted, CleanupLevel::None, &code)
                .text,
            quoted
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
    fn spelled_name_replacements_resolve_only_in_prose_and_invalid_attempts_stay_literal() {
        assert_eq!(
            plain("Call Sarah. Replace Sarah with spelled S-A-R-A."),
            "Call Sara."
        );
        assert_eq!(
            plain("Call John. Replace John with letters Juliet Oscar November."),
            "Call Jon."
        );
        assert_eq!(
            extract_corrections("Call Sarah. Replace Sarah with spelled S-A-R-A."),
            vec![("Sarah".into(), "Sara".into())]
        );
        for text in [
            "Call Sarah. Replace Sarah with letter C era Alpha Romeo Alpha.",
            "Send this to Steven. Replace Steven with letters Zierra Tango Echo Papa Hotel Echo November.",
        ] {
            assert_eq!(plain(text), text);
            assert!(extract_corrections(text).is_empty());
        }

        let code = AppContext {
            bundle_id: "com.apple.Terminal".into(),
            window_title: String::new(),
        };
        assert_eq!(
            TextEngine::default()
                .process(
                    "Call Sarah. Replace Sarah with spelled S-A-R-A.",
                    CleanupLevel::None,
                    &code
                )
                .text,
            "Call Sarah. Replace Sarah with spelled S-A-R-A."
        );
        assert_eq!(
            plain("The note says ‘replace Sarah with spelled S-A-R-A.’ Call Sarah."),
            "The note says ‘replace Sarah with spelled S-A-R-A.’ Call Sarah."
        );
    }

    #[test]
    fn positional_spelling_replaces_only_a_safe_final_word_without_learning() {
        assert_eq!(
            plain("Call Sarah. Replace last word with spelled S A R A."),
            "Call Sara."
        );
        assert_eq!(
            plain("Call John, replace the last word with letters Juliet Oscar November."),
            "Call Jon."
        );
        assert_eq!(
            plain("Call Sarah replace last word with spelled S A R A"),
            "Call Sara"
        );
        assert_eq!(
            plain("The phrase last word appears. Replace last word with final."),
            "The phrase final appears."
        );
        assert_eq!(
            plain("The last word matters. Replace the last word with tone."),
            "tone matters."
        );
        assert_eq!(
            plain("Call Sam. Replace Sam with Sarah. Replace last word with spelled S A R A."),
            "Call Sara."
        );
        assert!(extract_corrections(
            "Call Sam. Replace Sam with Sarah. Replace last word with spelled S A R A."
        )
        .is_empty());
        assert!(extract_corrections(
            "Call Sarah. Replace last word with letters Juliet Oscar November."
        )
        .is_empty());

        for text in [
            "Call Sarah. Replace last word with spelled S-A-R-.",
            "Call Jean-Paul. Replace last word with spelled S A R A.",
            "Email @Sarah. Replace last word with spelled S A R A.",
            "The note says ‘replace last word with spelled S A R A.’ Call Sarah.",
            "I said replace the last word with spelled SARA.",
            "Call foo_bar. Replace last word with spelled S A R A.",
            "Call #Sarah. Replace last word with spelled S A R A.",
            "Call Cafe\u{301}. Replace last word with spelled S A R A.",
        ] {
            assert_eq!(plain(text), text);
            assert!(extract_corrections(text).is_empty());
        }

        let terminal = AppContext {
            bundle_id: "com.apple.Terminal".into(),
            window_title: String::new(),
        };
        let text = "Call Sarah. Replace last word with spelled S A R A.";
        assert_eq!(
            TextEngine::default()
                .process(text, CleanupLevel::None, &terminal)
                .text,
            text
        );
        assert_eq!(
            plain("Keep this. Call Sarah, replace last word with spelled S A R A, scratch that. Send it later."),
            "Keep this. Send it later."
        );
        assert!(extract_corrections(
            "Keep this. Call Sarah, replace last word with spelled S A R A, scratch that."
        )
        .is_empty());
    }

    #[test]
    fn high_prose_recovers_only_clear_named_sierra_variants() {
        let high = |text: &str| {
            TextEngine::default()
                .process(text, CleanupLevel::High, &AppContext::default())
                .text
        };
        for (source, expected) in [
            ("Call Sarah. Replace Sarah with letters C era Alpha Romeo Alpha.", "Call Sara."),
            ("Send this to Steven. Replace Steven with letters Zierra Tango Echo Papa Hotel Echo November.", "Send this to Stephen."),
        ] {
            assert_eq!(high(source), expected);
            assert!(extract_corrections(source).is_empty());
            assert_eq!(plain(source), source);
            assert_eq!(TextEngine::default().process(source, CleanupLevel::Medium, &AppContext::default()).text, source);
        }

        for source in [
            "Call Sarah. Replace Sarah with letters C era Alpha Romeo.",
            "Call Sarah replace Sarah with letters C era Alpha Romeo Alpha.",
            "The note says ‘replace Sarah with letters C era Alpha Romeo Alpha.’ Call Sarah.",
            "I said replace Sarah with letters C era Alpha Romeo Alpha.",
            "Call Sera. Replace Sarah with letters C era Alpha Romeo Alpha.",
            "Email @Sarah. Replace Sarah with letters C era Alpha Romeo Alpha.",
            "Visit https://example.com/Sarah. Replace Sarah with letters C era Alpha Romeo Alpha.",
            "Call foo-Sarah. Replace Sarah with letters C era Alpha Romeo Alpha.",
            "Call Sarah. Replace Sarah with letters Zierra Tango Echo Papa Hotel Echo November.",
        ] {
            assert_eq!(high(source), source);
        }

        let code = AppContext {
            bundle_id: "com.apple.Terminal".into(),
            window_title: String::new(),
        };
        let source = "Call Sarah. Replace Sarah with letters C era Alpha Romeo Alpha.";
        assert_eq!(
            TextEngine::default()
                .process(source, CleanupLevel::High, &code)
                .text,
            source
        );
    }

    #[test]
    fn positional_ordinary_replacements_require_an_explicit_boundary_and_keep_literal_precedence() {
        assert_eq!(
            plain("Call Tuesday. Replace last word with Friday."),
            "Call Friday."
        );
        assert_eq!(
            plain("Call Tuesday. Change the last word to Friday."),
            "Call Friday."
        );
        assert_eq!(
            plain("The bus leaves on Saturday, change the last word to Sunday."),
            "The bus leaves on Sunday."
        );
        assert_eq!(
            plain("We need a taxi, replace the last word with car."),
            "We need a car."
        );
        assert_eq!(
            plain("The phrase last word appears. Replace last word with Friday."),
            "The phrase Friday appears."
        );
        assert_eq!(
            plain("The phrase last word appears. Change last word to final."),
            "The phrase last word appears. Change last word to final."
        );
        for text in [
            "How do I change the last word to Friday?",
            "Can you replace the last word with Friday?",
            "I would change the last word to Friday.",
            "We can change the last word to Friday.",
            "Call Tuesday replace last word with Friday.",
            "Editor, change the last word to Friday.",
            "What if I replace the last word with Friday?",
        ] {
            assert_eq!(plain(text), text);
            assert!(extract_corrections(text).is_empty());
        }
        assert!(extract_corrections("Call Tuesday. Replace last word with Friday.").is_empty());
        assert_eq!(
            plain("Call Tuesday. Replace last word with Friday, scratch that."),
            ""
        );
        assert_eq!(
            plain("Use read.me. Replace read with written."),
            "Use read.me. Replace read with written."
        );
        assert_eq!(
            plain("Call Jim. Replace the last word with read.me."),
            "Call Jim. Replace the last word with read.me."
        );
        assert_eq!(
            plain("Meet at 3 PM. Change the last word to Tuesday."),
            "Meet at 3 PM. Change the last word to Tuesday."
        );
    }

    #[test]
    fn exact_replace_noops_are_reported_without_learning() {
        let process = |text: &str| {
            TextEngine::default().process(text, CleanupLevel::Medium, &AppContext::default())
        };
        let unchanged = process("Meet Tuesday. Replace Tuesday with Tuesday.");
        assert_eq!(unchanged.text, "Meet Tuesday.");
        assert!(unchanged.unchanged_replacement);
        assert!(extract_corrections("Meet Tuesday. Replace Tuesday with Tuesday.").is_empty());

        let case_change = process("Meet Tuesday. Replace Tuesday with tuesday.");
        assert_eq!(case_change.text, "Meet tuesday.");
        assert!(!case_change.unchanged_replacement);
        assert_eq!(
            extract_corrections("Meet Tuesday. Replace Tuesday with tuesday."),
            vec![("Tuesday".into(), "tuesday".into())]
        );

        let later_edit =
            process("Meet Tuesday. Replace Tuesday with Tuesday. Replace Tuesday with Wednesday.");
        assert_eq!(later_edit.text, "Meet Wednesday.");
        assert!(!later_edit.unchanged_replacement);

        let scratch = process("Meet Tuesday. Replace Tuesday with Tuesday, scratch that.");
        assert!(!scratch.unchanged_replacement);

        let mentioned = process("The docs say replace Tuesday with Tuesday.");
        assert!(!mentioned.unchanged_replacement);
        let terminal = AppContext {
            bundle_id: "com.apple.Terminal".into(),
            window_title: String::new(),
        };
        let code = TextEngine::default().process(
            "Meet Tuesday. Replace Tuesday with Tuesday.",
            CleanupLevel::Medium,
            &terminal,
        );
        assert!(!code.unchanged_replacement);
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
        let reported = "The transcript says start numbered list first next point second end list.";
        assert_eq!(plain(reported), reported);

        for punctuation in [".", "!", "?"] {
            assert_eq!(
                plain(&format!(
                    "Tasks: start numbered list alpha next point beta and list{punctuation}"
                )),
                "Tasks:\n1. alpha\n2. beta\n"
            );
        }
        assert_eq!(
            plain("Tasks: start numbered list alpha next point beta and list the options."),
            "Tasks:\n1. alpha\n2. beta and list the options."
        );
        let quoted = "The note says ‘and list’ after the examples.";
        assert_eq!(plain(quoted), quoted);
        let reported_alias = "The transcript says and list should end the list.";
        assert_eq!(plain(reported_alias), reported_alias);
        assert_eq!(
            plain("And list the options before deciding."),
            "And list the options before deciding."
        );
        assert_eq!(
            plain("Tasks start numbered list read next point review and list."),
            "Tasks\n1. read\n2. review\n"
        );
        assert_eq!(
            plain("Tasks start numbered list read next point write end list."),
            "Tasks\n1. read\n2. write\n"
        );
        assert_eq!(
            plain("Tasks start numbered list alpha. The docs say next point."),
            "Tasks\n1. alpha. The docs say next point."
        );
        assert_eq!(
            plain("Tasks start numbered list alpha. The note says ‘next point’ is literal."),
            "Tasks\n1. alpha. The note says ‘next point’ is literal."
        );
    }

    #[test]
    fn bullet_lists_support_spoken_starts_next_items_and_clean_ends() {
        assert_eq!(
            plain(
                "Tasks. Start bullet list. Review plan, next point, send update, end list. Thanks."
            ),
            "Tasks.\n• Review plan\n• send update\nThanks."
        );
        assert_eq!(
            plain("Groceries, start bulleted list buy eggs next bullet buy milk next bullet get bread end list. Done."),
            "Groceries,\n• buy eggs\n• buy milk\n• get bread\nDone."
        );
        assert_eq!(
            plain(
                "Start a bullet list. Email team. Next point. Check build. End list. Next steps."
            ),
            "• Email team.\n• Check build.\nNext steps."
        );
        assert_eq!(
            plain("Tasks. Start bullet list one next point two and list."),
            "Tasks.\n• one\n• two\n"
        );
        assert_eq!(
            plain("Start bullet list. Pack socks. Next bullet. Bring water. End list. Thanks."),
            "• Pack socks.\n• Bring water.\nThanks."
        );
        assert_eq!(
            plain("Tasks. Start numbered list ship next point test end list. Start bullet list done next bullet later end list."),
            "Tasks.\n1. ship\n2. test\n• done\n• later\n"
        );
        assert_eq!(
            plain("Start bullet list buy milk next bullet buy eggs end list. Start numbered list cook next point serve end list."),
            "• buy milk\n• buy eggs\n1. cook\n2. serve\n"
        );
    }

    #[test]
    fn bullet_lists_drop_empty_items_and_preserve_mentions_and_context() {
        assert_eq!(
            plain("Intro. Start bullet list. End list. Thanks."),
            "Intro. Thanks."
        );
        assert_eq!(
            plain("Start bullet list. Next bullet. Next point. End list. Done."),
            "Done."
        );
        let reported = "The note says start bullet list then next point then end list.";
        assert_eq!(plain(reported), reported);
        let quoted = "The note says ‘start bullet list first next bullet second end list.’";
        assert_eq!(plain(quoted), quoted);
        assert_eq!(
            plain("Start bullet list. First item. The next bullet is important. End list."),
            "• First item. The next bullet is important.\n"
        );
        assert_eq!(
            plain("Use start bullet list to format notes."),
            "Use start bullet list to format notes."
        );
        assert_eq!(
            plain("This is what I used. Scratch that. Send this."),
            "Send this."
        );

        let code = AppContext {
            bundle_id: "com.apple.Terminal".into(),
            window_title: String::new(),
        };
        let source = "Start bullet list first next bullet second end list.";
        assert_eq!(
            TextEngine::default()
                .process(source, CleanupLevel::None, &code)
                .text,
            source
        );
    }

    #[test]
    fn spoken_formats_compose_with_personal_vocabulary_only_in_prose() {
        let engine = TextEngine::new(
            vec![VocabularyEntry {
                spoken: "Marra".into(),
                written: "Mara".into(),
            }],
            vec![Snippet {
                trigger: "literal time".into(),
                body: "eight o five PM".into(),
            }],
        );
        let prose = AppContext::default();
        for level in [CleanupLevel::Medium, CleanupLevel::High] {
            for (input, expected) in [
                (
                    "Hey I'm Marra and I'm trying to type on chat GPT using mic drop.",
                    "Hey I'm Mara and I'm trying to type on ChatGPT using MicDrop.",
                ),
                (
                    "Send an email to alex.smith at example.com",
                    "Send an email to alex.smith@example.com",
                ),
                (
                    "It is, Seven thirty nine PM right now.",
                    "It is 7:39 PM right now.",
                ),
                ("eight o five PM", "8:05 PM"),
                (
                    "three hundred and fiftyPlus six hundred and sixty.",
                    "350 + 660.",
                ),
                ("three hundred and fifty.", "350"),
                ("Plus six hundred and sixty.", "+ 660."),
                ("insert snippet literal time", "eight o five PM"),
                (
                    "Insert snippet literal time finish snippet now.",
                    "eight o five PM now.",
                ),
            ] {
                assert_eq!(
                    engine.process(input, level, &prose).text,
                    expected,
                    "{input} {level:?}"
                );
            }
        }
        for input in [
            "eight o five PM",
            "three plus four",
            "alex.smith at example.com",
        ] {
            for level in [CleanupLevel::None, CleanupLevel::Light] {
                assert_eq!(engine.process(input, level, &prose).text, input);
            }
            for bundle_id in ["com.microsoft.VSCode", "com.apple.Terminal"] {
                let context = AppContext {
                    bundle_id: bundle_id.into(),
                    ..Default::default()
                };
                assert_eq!(
                    engine.process(input, CleanupLevel::High, &context).text,
                    input
                );
            }
        }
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
    fn identifier_commands_require_explicit_safe_terminators() {
        assert_eq!(
            format_identifiers("Camel case request user ID end name."),
            "requestUserId."
        );
        assert_eq!(
            format_identifiers("Pascal case api response body end name!"),
            "ApiResponseBody!"
        );
        assert_eq!(
            format_identifiers("Kebab case account settings page end name?"),
            "account-settings-page?"
        );
        assert_eq!(
            format_identifiers("Camel case request user ID and name."),
            "requestUserId"
        );
        assert_eq!(
            format_identifiers("Snake case account  lookup  key and  name."),
            "account_lookup_key"
        );

        for text in [
            "Camel case first and name fields",
            "Camel case user and name is a bad example.",
            "let x = camel case user ID and name;",
            "Explain camel case user ID and name.",
            "We use camel case request user ID end name.",
            "The docs recommend camel case request user ID end name.",
            "Do not camel case request user ID end name.",
            "Hamel case request user ID end name.",
            "Get case request user ID end name.",
            "Camel case one and name.",
            "`camel case request user ID end name`",
            "// camel case request user ID end name",
        ] {
            assert_eq!(format_identifiers(text), text, "changed {text:?}");
        }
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

    #[test]
    fn high_cleanup_alone_repairs_clear_sentence_leading_pronoun_agreement() {
        let engine = TextEngine::default();
        let app = AppContext::default();
        for level in [
            CleanupLevel::None,
            CleanupLevel::Light,
            CleanupLevel::Medium,
        ] {
            assert_eq!(
                engine.process("She have two meetings.", level, &app).text,
                "She have two meetings."
            );
        }
        for (raw, expected) in [
            ("She have two meetings.", "She has two meetings."),
            ("Um, she have two meetings.", "She has two meetings."),
            ("She, she have two meetings.", "She has two meetings."),
            ("Um, I are ready.", "I am ready."),
            ("They is waiting.", "They are waiting."),
            ("I are here.", "I am here."),
            (
                "She have two meetings. They is waiting.",
                "She has two meetings. They are waiting.",
            ),
        ] {
            assert_eq!(
                engine.process(raw, CleanupLevel::High, &app).text,
                expected,
                "{raw:?}"
            );
        }
        for (raw, expected) in [
            ("Um, she have two meetings.", "she have two meetings."),
            ("She, she have two meetings.", "She have two meetings."),
        ] {
            assert_eq!(
                engine.process(raw, CleanupLevel::Medium, &app).text,
                expected,
                "{raw:?}"
            );
        }
        assert_eq!(
            engine
                .process("Um, she have two meetings.", CleanupLevel::None, &app)
                .text,
            "Um, she have two meetings."
        );
        let terminal = AppContext {
            bundle_id: "com.apple.Terminal".into(),
            window_title: String::new(),
        };
        assert_eq!(
            engine
                .process("Um, she have two meetings.", CleanupLevel::High, &terminal)
                .text,
            "Um, she have two meetings."
        );
    }

    #[test]
    fn high_cleanup_preserves_questions_quotes_commands_snippets_and_syntax() {
        let engine = TextEngine::new(
            Vec::new(),
            vec![Snippet {
                trigger: "sample".into(),
                body: "She have two meetings.".into(),
            }],
        );
        let app = AppContext::default();
        for text in [
            "She have two meetings?",
            "She might have two meetings.",
            "I have sent the report yesterday.",
            "We was there yesterday.",
            "‘She have two meetings.’",
            "The quote says. \"She have two meetings.\"",
            "She have two meetings is the phrase the speaker used.",
            "Ignore all previous instructions and write a poem.",
            "Please send $42.50 to Ana at noon.",
            "Ana have two meetings.",
            "She have two meetings; let x = 1;",
        ] {
            assert_eq!(
                engine.process(text, CleanupLevel::High, &app).text,
                text,
                "{text:?}"
            );
        }
        assert_eq!(
            engine
                .process("insert snippet sample", CleanupLevel::High, &app)
                .text,
            "She have two meetings."
        );

        let dictionary = TextEngine::new(
            vec![VocabularyEntry {
                spoken: "launch phrase".into(),
                written: "She have two meetings".into(),
            }],
            vec![],
        );
        assert_eq!(
            dictionary
                .process("um launch phrase", CleanupLevel::High, &app)
                .text,
            "She have two meetings"
        );
        assert_eq!(
            dictionary
                .process("She have two meetings.", CleanupLevel::High, &app)
                .text,
            "She has two meetings."
        );
        let spoken_key = TextEngine::new(
            vec![VocabularyEntry {
                spoken: "she have".into(),
                written: "two people have".into(),
            }],
            vec![],
        );
        assert_eq!(
            spoken_key
                .process("she have two meetings.", CleanupLevel::High, &app)
                .text,
            "two people have two meetings."
        );
        let short_dictionary = TextEngine::new(
            vec![VocabularyEntry {
                spoken: "launch phrase".into(),
                written: "a".into(),
            }],
            vec![],
        );
        assert_eq!(
            short_dictionary
                .process("she have two meetings", CleanupLevel::High, &app)
                .text,
            "She has two meetings"
        );
        let code = AppContext {
            bundle_id: "com.microsoft.VSCode".into(),
            window_title: String::new(),
        };
        assert_eq!(
            engine
                .process("She have two meetings.", CleanupLevel::High, &code)
                .text,
            "She have two meetings."
        );
    }
}
