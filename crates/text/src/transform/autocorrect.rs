use super::{is_protected_literal_or_comment, CleanupLevel};
use regex::Regex;
use std::sync::OnceLock;

/// Apply high confidence repairs to local spoken backtracks and repetitions.
/// The process caller skips this for snippets and source code.
pub(super) fn autocorrect(text: &str, level: CleanupLevel) -> String {
    if level == CleanupLevel::None || text.is_empty() {
        return text.to_owned();
    }

    let mut result = if matches!(level, CleanupLevel::Medium | CleanupLevel::High)
        && text.to_ascii_lowercase().contains("actually")
    {
        let changed = correct_day_change(text);
        correct_restarted_schedule(&changed)
    } else {
        text.to_owned()
    };
    if level == CleanupLevel::High {
        result = correct_weekday_time_backtrack(&result);
        result = correct_final_time_backtrack(&result);
    }
    for _ in 0..8 {
        let mut edits = Vec::new();
        for captures in backtrack_regex().captures_iter(&result) {
            let whole = captures.get(0).unwrap();
            let prefix = &captures[1];
            let old = &captures[2];
            let cue = &captures[3];
            let spacing = &captures[4];
            let target = &captures[5];
            let start = whole.start() + prefix.len();
            if level == CleanupLevel::Light && is_new_cue(cue) {
                continue;
            }
            if level == CleanupLevel::Light
                && (has_month_day_shape(old)
                    || has_month_day_shape(target)
                    || parse_time(old).is_some_and(|(_, _, meridiem)| meridiem.is_some())
                    || parse_time(target).is_some_and(|(_, _, meridiem)| meridiem.is_some()))
            {
                continue;
            }
            let mut replacement_core = if old.starts_with('$') && !target.starts_with('$') {
                format!("${target}")
            } else {
                target.to_owned()
            };
            let date_day_replacement = replace_date_day(old, target)
                .filter(|_| has_only_punctuation_suffix(&result, whole.end()));
            if let Some(date) = &date_day_replacement {
                replacement_core = date.clone();
            }
            let formatted_time = normalize_explicit_time(target);
            if let Some(formatted_time) = &formatted_time {
                replacement_core = formatted_time.clone();
            }
            if is_protected_literal_or_comment(&result, start)
                || is_mentioned_correction(&result[..start])
                || is_partial_numeric_token(&result[..start], old)
                || is_embedded_token_prefix(&result[..start])
                || ((is_time_like(old) || has_month_day_shape(old))
                    && result[..start]
                        .chars()
                        .next_back()
                        .is_some_and(|ch| matches!(ch, '$' | '-')))
                || (spacing.is_empty() && !target.starts_with('$'))
                || has_replacement_continuation(&result, whole.end(), &replacement_core)
                || (is_time_like(old)
                    && numeric_kind(target) == Some(NumberKind::Integer)
                    && has_unrelated_time_suffix(&result, whole.end()))
                || !(date_day_replacement.is_some()
                    || same_correction_kind(old, target, &result[..start]))
                || (is_make_that(cue)
                    && is_name_correction(old, target)
                    && !is_weekday(old.trim().strip_prefix('$').unwrap_or(old.trim()))
                    && !is_month(old.trim().strip_prefix('$').unwrap_or(old.trim()))
                    && !is_contact_context(&result[..start]))
                || (is_make_that(cue)
                    && is_month(old)
                    && last_context_word(&result[..start]) == "in")
            {
                continue;
            }
            let replacement =
                if old.starts_with('$') && result[..start].ends_with(char::is_alphanumeric) {
                    format!(" {replacement_core}")
                } else {
                    replacement_core
                };
            let mut edit_end = whole.end();
            let dotted_meridiem = target.to_ascii_lowercase().contains("a.m")
                || target.to_ascii_lowercase().contains("p.m");
            if dotted_meridiem && result[edit_end..].starts_with('.') {
                let after_dot = &result[edit_end + 1..];
                let continuation = after_dot.trim_start();
                if after_dot.starts_with(',')
                    || (after_dot.starts_with(char::is_whitespace)
                        && continuation.chars().next().is_some_and(char::is_lowercase))
                {
                    edit_end += 1;
                }
            }
            edits.push((start, edit_end, replacement));
        }
        if edits.is_empty() {
            break;
        }
        for (start, end, replacement) in edits.into_iter().rev() {
            result.replace_range(start..end, &replacement);
        }
    }

    if matches!(level, CleanupLevel::Medium | CleanupLevel::High) {
        result = remove_false_starts(&result);
    }
    result
}

/// Restrict restarts to two direct, like-for-like meeting clauses.
fn correct_restarted_schedule(text: &str) -> String {
    static RESTART: OnceLock<Regex> = OnceLock::new();
    let pattern=RESTART.get_or_init(||{
        let day=r"(?:Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday)";
        let clock=r"(?:\d{1,2}(?::\d{2})?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)[ \t]*[ap]\.?m";
        let meet=r"let['’]s[ \t]+meet[ \t]+";
        Regex::new(&format!(r"(?i)(?:^|[.!]\s+|\n)[ \t]*{meet}(on|at)[ \t]+(?P<old>{day}|{clock})[,.!][ \t]*actually[,;:]?[ \t]+(?:no[,;:]?[ \t]+)?{meet}(on|at)[ \t]+(?P<new>{day}|{clock})\b")).unwrap()
    });
    let mut result = String::new();
    let mut cursor = 0;
    for cap in pattern.captures_iter(text) {
        let old = cap.name("old").unwrap();
        let new = cap.name("new").unwrap();
        let tail = text[new.end()..].trim_start();
        if !cap[1].eq_ignore_ascii_case(&cap[3])
            || is_protected_literal_or_comment(text, old.start())
            || (!tail.is_empty() && !tail.starts_with(['.', '!']))
        {
            continue;
        }
        let replacement = if cap[1].eq_ignore_ascii_case("on")
            && is_weekday(old.as_str())
            && is_weekday(new.as_str())
        {
            new.as_str().to_owned()
        } else if cap[1].eq_ignore_ascii_case("at") && parse_explicit_clock(old.as_str()).is_some()
        {
            let Some(time) = parse_explicit_clock(new.as_str()) else {
                continue;
            };
            time
        } else {
            continue;
        };
        result.push_str(&text[cursor..old.start()]);
        result.push_str(&replacement);
        cursor = new.end();
    }
    result.push_str(&text[cursor..]);
    result
}

/// Only rewrite a bare "actually" when the sentence is a direct scheduling
/// statement. Reported speech, alternatives and questions retain both dates.
fn correct_day_change(text: &str) -> String {
    static CHANGE: OnceLock<Regex> = OnceLock::new();
    let change = CHANGE.get_or_init(|| {
        let day = r"(?:Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday)";
        Regex::new(&format!(r"(?i)(?:^|[.!]\s+|\n)[ \t]*(?:(?:hey|hi|hello)[ \t]+[\p{{L}}'’-]+,[ \t]*)?(?:let['’]s[ \t]+|we(?:['’]ll|[ \t]+will)[ \t]+|please[ \t]+)?(?:meet|leave|ship|launch|start|arrive|(?:schedule|book|move)[ \t]+(?:it|(?:the|our|a)[ \t]+(?:meeting|call|appointment))[ \t]+(?:for|to))[ \t]+(?:on[ \t]+)?(?:next[ \t]+|this[ \t]+)?(?P<old>{day})\b(?:[ \t]*[,.!][ \t]*|[ \t]+)actually[,:]?[ \t]+(?:on[ \t]+)?(?P<new>{day})\b")).unwrap()
    });
    let mut out = String::new();
    let mut start = 0;
    static TIME: OnceLock<Regex> = OnceLock::new();
    let time = TIME.get_or_init(|| {
        Regex::new(r"(?i)^at[ \t]+(?:[1-9]|1[0-2])(?::[0-5]\d)?[ \t]*[ap]\.?m\.?[.!]?$").unwrap()
    });
    for cap in change.captures_iter(text) {
        let old = cap.name("old").unwrap();
        let new = cap.name("new").unwrap();
        let tail = text[new.end()..].trim_start();
        if is_protected_literal_or_comment(text, old.start())
            || (!tail.is_empty() && !tail.starts_with(['.', '!']) && !time.is_match(tail))
        {
            continue;
        }
        out.push_str(&text[start..old.start()]);
        out.push_str(&new.as_str()[..1].to_ascii_uppercase());
        out.push_str(&new.as_str()[1..].to_ascii_lowercase());
        start = new.end();
    }
    out.push_str(&text[start..]);
    out
}

fn correct_weekday_time_backtrack(text: &str) -> String {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    let regex = REGEX.get_or_init(|| {
        let day = r"(?:Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday)";
        let modifier = r"(?:(?:next|this|coming)[ \t]+)?";
        let clock = r"(?:\d{1,2}(?:(?::|\.)\d{2})?[ \t]*(?:a\.?m\.?|p\.?m\.?)|[a-z]+(?:[ \t-]+[a-z]+){0,2}[ \t]*[ap]\.?[ \t]*m\.?)";
        let phrase = |name: &str| format!(r"{modifier}{day}(?:(?:[ \t]+(?:morning|afternoon|evening))|[ \t]+at[ \t]+(?P<{name}>{clock}))");
        let old = phrase("old_clock");
        let new = phrase("new_clock");
        Regex::new(&format!(r"(?i)(?P<old>\b{old})(?P<sep>(?:[.!?]+[ \t]+|[.!?]*,[ \t]*|[ \t]+))(?P<cue>actually[,;:]?[ \t]+(?:make[ \t]+that|I[ \t]+mean)|make[ \t]+that|no[,;:]?[ \t]+I[ \t]+mean|sorry[,;:]?[ \t]+I[ \t]+mean|I[ \t]+mean)(?:[,;:]?[ \t]+)(?P<new>{new})\b")).unwrap()
    });
    let mut result = text.to_owned();
    for _ in 0..8 {
        let candidate = regex.captures_iter(&result).find_map(|captures| {
            let whole = captures.get(0)?;
            let new = captures.name("new")?.as_str();
            let prefix = &result[..whole.start()];
            let sep = captures.name("sep")?.as_str();
            let old_clock = captures
                .name("old_clock")
                .map(|m| parse_explicit_clock(m.as_str()));
            let new_clock = captures
                .name("new_clock")
                .map(|m| parse_explicit_clock(m.as_str()));
            let invalid = sep.contains('?')
                || result[whole.end()..].trim_start().starts_with('?')
                || is_protected_literal_or_comment(&result, whole.start())
                || is_mentioned_correction(prefix)
                || is_reported_weekday_phrase(prefix)
                || is_negated_weekday_command(prefix)
                || is_embedded_token_prefix(prefix)
                || has_replacement_continuation(&result, whole.end(), new)
                || old_clock.as_ref().is_some_and(Option::is_none)
                || new_clock.as_ref().is_some_and(Option::is_none);
            if invalid {
                return None;
            }
            Some((captures, old_clock, new_clock))
        });
        let Some((captures, _old_clock, new_clock)) = candidate else {
            break;
        };
        let whole = captures.get(0).unwrap();
        let old = captures.name("old").unwrap().as_str();
        let new = captures.name("new").unwrap().as_str();
        let mut normalized_new = new.to_owned();
        if let (Some(clock_capture), Some(Some(clock))) = (captures.name("new_clock"), new_clock) {
            normalized_new.replace_range(
                clock_capture.start() - captures.name("new").unwrap().start()
                    ..clock_capture.end() - captures.name("new").unwrap().start(),
                &clock,
            );
        }
        let replacement = if weekday_modifier(old).is_some() && weekday_modifier(new).is_none() {
            format!("{} {}", weekday_modifier(old).unwrap(), normalized_new)
        } else {
            normalized_new
        };
        result.replace_range(whole.start()..whole.end(), &replacement);
    }
    result
}

fn is_reported_weekday_phrase(prefix: &str) -> bool {
    let tail = prefix.rsplit(['.', '!', '?']).next().unwrap_or(prefix);
    static REPORTED: OnceLock<Regex> = OnceLock::new();
    let regex = REPORTED.get_or_init(|| {
        Regex::new(r"(?i)\b(?:the\s+(?:phrase|sentence|text|transcript|quote|example)|phrase|sentence|transcript|quote|example)\b[^.!?]*$")
            .unwrap()
    });
    regex.is_match(tail)
}

fn weekday_modifier(phrase: &str) -> Option<&str> {
    let first = phrase.split_whitespace().next()?.to_ascii_lowercase();
    matches!(first.as_str(), "next" | "this" | "coming")
        .then(|| phrase.split_whitespace().next().unwrap())
}

fn is_negated_weekday_command(prefix: &str) -> bool {
    let tail = prefix.rsplit(['.', '!', '?']).next().unwrap_or(prefix);
    static NEGATED: OnceLock<Regex> = OnceLock::new();
    let regex = NEGATED.get_or_init(|| Regex::new(r"(?i)^\s*(?:(?:please\s+)?do not|don['’]t|never)\b.*\b(?:book|schedule|replace|change|move|set)\b.*(?:\bwith\s*)?$").unwrap());
    regex.is_match(tail)
}

fn correct_final_time_backtrack(text: &str) -> String {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    let regex = REGEX.get_or_init(|| {
        let hour = r"(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)";
        let minute = r"(?:oh[ \t-]+(?:one|two|three|four|five|six|seven|eight|nine)|(?:ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty)(?:[ -](?:one|two|three|four|five|six|seven|eight|nine))?)";
        let time = format!(r"(?:\d{{1,2}}(?:(?::|[.])\d{{2}}|[ \t]+\d{{2}})?|\d{{3,4}}|{hour}(?:[ \t-]+{minute})?)[ \t]*[ap]\.?[ \t]*m");
        Regex::new(&format!(
            r"(?i)^(.*?)(\b{time})(?:[.!?]+[ \t]+|[.!?]*,[ \t]*|[ \t]+)(?:actually[,;:]?(?:[.!])?[ \t]+(?:(?:make[ \t]+that)[ \t]+)?|make[ \t]+that[ \t]+|no[,;:]?[ \t]+i[ \t]+mean[ \t]+|sorry[,;:]?[ \t]+i[ \t]+mean[ \t]+)({time})([.!?]?)$"
        ))
        .unwrap()
    });
    let Some(captures) = regex.captures(text) else {
        return text.to_owned();
    };
    let prefix = captures.get(1).unwrap().as_str();
    let old = captures.get(2).unwrap().as_str();
    let target = captures.get(3).unwrap().as_str();
    let trailing_punctuation = captures.get(4).unwrap().as_str();
    let separator = &text[captures.get(2).unwrap().end()..captures.get(3).unwrap().start()];
    let sentence_prefix = prefix.rsplit(['.', '!', '?']).next().unwrap_or(prefix);
    let Some(normalized_target) = parse_explicit_clock(target) else {
        return text.to_owned();
    };
    if !prefix.ends_with(char::is_whitespace)
        || trailing_punctuation == "?"
        || separator.contains('?')
        || !is_explicit_clock_context(prefix)
        || has_mentioned_clock_context(sentence_prefix)
        || parse_explicit_clock(old).is_none()
        || is_protected_literal_or_comment(text, prefix.len())
    {
        return text.to_owned();
    }
    format!("{prefix}{}{trailing_punctuation}", normalized_target)
}

/// Whether this final scheduling clock correction merits an audio review pass.
/// The gate only catches the two known ASR forms and keeps ordinary prose out.
pub fn needs_clock_review(text: &str) -> bool {
    let Some((prefix, old, cue, target)) = clock_review_parts(text, false) else {
        return false;
    };
    let sentence_prefix = prefix.rsplit(['.', '!', '?']).next().unwrap_or(prefix);
    if !prefix.ends_with(char::is_whitespace)
        || !is_explicit_clock_context(prefix)
        || has_mentioned_clock_context(sentence_prefix)
        || is_protected_literal_or_comment(text, prefix.len())
        || parse_explicit_clock(old).is_none()
    {
        return false;
    }
    (cue.eq_ignore_ascii_case("Actu") && parse_explicit_clock(target).is_some())
        || invalid_minute_clock(target).is_some()
}

/// Accept a second-pass result only when it changes the cue to `actually` and
/// preserves the scheduling phrase and both clock meanings.
pub fn confirms_clock_review(original: &str, candidate: &str) -> bool {
    let Some((prefix, old, _cue, target)) = clock_review_parts(original, false) else {
        return false;
    };
    if !needs_clock_review(original) {
        return false;
    }
    let Some((candidate_prefix, candidate_old, candidate_cue, candidate_target)) =
        clock_review_parts(candidate, true)
    else {
        return false;
    };
    if prefix != candidate_prefix
        || !candidate_cue.eq_ignore_ascii_case("actually")
        || is_protected_literal_or_comment(candidate, candidate_prefix.len())
    {
        return false;
    }
    let Some(old_clock) = parse_explicit_clock(old) else {
        return false;
    };
    if parse_explicit_clock(candidate_old).as_deref() != Some(old_clock.as_str()) {
        return false;
    }
    let Some(candidate_clock) = parse_explicit_clock(candidate_target) else {
        return false;
    };
    if let Some(original_target) = parse_explicit_clock(target) {
        if original_target != candidate_clock {
            return false;
        }
    } else {
        let Some((minute, meridiem)) = invalid_minute_clock(target) else {
            return false;
        };
        let Some((_, target_minute, target_meridiem)) = parse_time(&candidate_clock) else {
            return false;
        };
        if minute != target_minute || Some(meridiem) != target_meridiem {
            return false;
        }
    }
    true
}

fn clock_review_parts(text: &str, corrected: bool) -> Option<(&str, &str, &str, &str)> {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    let regex = REGEX.get_or_init(|| {
        let time = r"(?:\d{1,2}(?:(?::|[.])\d{2}|[ \t]+\d{2})?|\d{3,4}|(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty)(?:[ -](?:one|two|three|four|five|six|seven|eight|nine))?)[ \t]*[ap]\.?[ \t]*m";
        Regex::new(&format!(r"(?i)^(.*?)(\b{time})(?:[.!?]+[ \t]+|[.!?]*,[ \t]*|[ \t]+)(Actu(?:al)?|actually)(?:[,;:]?[ \t]+)({time})([.!?]?)$")).unwrap()
    });
    let captures = regex.captures(text)?;
    let trailing = captures.get(5)?.as_str();
    let separator = &text[captures.get(2)?.end()..captures.get(3)?.start()];
    if trailing == "?" || separator.contains('?') {
        return None;
    }
    let cue = captures.get(3)?.as_str();
    if corrected != cue.eq_ignore_ascii_case("actually") {
        return None;
    }
    Some((
        captures.get(1)?.as_str(),
        captures.get(2)?.as_str(),
        cue,
        captures.get(4)?.as_str(),
    ))
}

fn invalid_minute_clock(value: &str) -> Option<(u8, char)> {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    let regex = REGEX.get_or_init(|| {
        Regex::new(r"(?i)^([0-9]{1,2}|(?:thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty)(?:[ -](?:one|two|three|four|five|six|seven|eight|nine))?)[ \t]*([ap])\.?[ \t]*m\.?$").unwrap()
    });
    let captures = regex.captures(value.trim())?;
    let phrase = captures
        .get(1)?
        .as_str()
        .to_ascii_lowercase()
        .replace('-', " ");
    let minute = phrase.parse::<u8>().ok().or_else(|| {
        let words: Vec<_> = phrase.split_whitespace().collect();
        if words.len() == 1 {
            spoken_number(words[0])
        } else {
            spoken_minute(&words)
        }
    })?;
    let meridiem = if captures.get(2)?.as_str().eq_ignore_ascii_case("a") {
        'a'
    } else {
        'p'
    };
    (13..=59).contains(&minute).then_some((minute, meridiem))
}

fn has_mentioned_clock_context(prefix: &str) -> bool {
    prefix.split_whitespace().any(is_mentioned_correction)
}

fn parse_explicit_clock(value: &str) -> Option<String> {
    if let Some(normalized) = normalize_explicit_time(value) {
        return Some(normalized);
    }
    static SPOKEN: OnceLock<Regex> = OnceLock::new();
    let regex = SPOKEN.get_or_init(|| {
        Regex::new(r"(?i)^([a-z]+(?:[ \t-]+[a-z]+){0,2})[ \t]*([ap])\.?[ \t]*m\.?$").unwrap()
    });
    let captures = regex.captures(value.trim())?;
    let phrase = captures
        .get(1)?
        .as_str()
        .to_ascii_lowercase()
        .replace('-', " ");
    let words: Vec<_> = phrase.split_whitespace().collect();
    let hour = spoken_number(words.first().copied()?)?;
    if !(1..=12).contains(&hour) {
        return None;
    }
    let minute = match words.get(1..) {
        None | Some([]) => 0,
        Some(["oh", digit]) => spoken_number(digit)?,
        Some(rest) => spoken_minute(rest)?,
    };
    if minute > 59 {
        return None;
    }
    let meridiem = if captures.get(2)?.as_str().eq_ignore_ascii_case("a") {
        "AM"
    } else {
        "PM"
    };
    Some(if minute == 0 {
        format!("{hour} {meridiem}")
    } else {
        format!("{hour}:{minute:02} {meridiem}")
    })
}

fn spoken_minute(words: &[&str]) -> Option<u8> {
    if words.len() == 1 {
        return spoken_number(words[0]).filter(|n| (10..=59).contains(n));
    }
    if words.len() == 2 {
        let tens = match words[0] {
            "twenty" => 20,
            "thirty" => 30,
            "forty" => 40,
            "fifty" => 50,
            _ => return None,
        };
        let ones = spoken_number(words[1])?;
        return (1..=9).contains(&ones).then_some(tens + ones);
    }
    None
}

fn spoken_number(word: &str) -> Option<u8> {
    Some(match word {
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
        _ => return None,
    })
}

fn has_replacement_continuation(text: &str, end: usize, replacement: &str) -> bool {
    let suffix = &text[end..];
    let Some(next) = suffix.chars().next() else {
        return false;
    };
    let after_next = &suffix[next.len_utf8()..];
    next.is_alphanumeric()
        || matches!(next, '@' | '_' | '/' | '-')
        || (next == '.' && after_next.chars().next().is_some_and(char::is_alphabetic))
        || (next == '.'
            && after_next
                .chars()
                .next()
                .is_some_and(|ch| matches!(ch, '/' | '_' | '@' | '-')))
        || (replacement
            .strip_prefix('$')
            .unwrap_or(replacement)
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, ':' | '.' | ','))
            && matches!(next, ':' | '.' | ',')
            && after_next
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_digit()))
}

fn has_unrelated_time_suffix(text: &str, end: usize) -> bool {
    let suffix = text[end..].trim_start();
    let first = suffix
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|ch: char| !ch.is_alphanumeric());
    if first.is_empty() || !first.chars().next().is_some_and(char::is_alphabetic) {
        return false;
    }
    !matches!(
        first.to_ascii_lowercase().as_str(),
        "tomorrow" | "today" | "tonight"
    )
}

fn is_partial_numeric_token(prefix: &str, old: &str) -> bool {
    old.chars()
        .all(|ch| ch.is_ascii_digit() || matches!(ch, ':' | '.' | ','))
        && prefix.chars().next_back().is_some_and(|ch| {
            ch.is_alphanumeric() || matches!(ch, ':' | '.' | ',' | '-' | '_' | '#')
        })
}

fn is_embedded_token_prefix(prefix: &str) -> bool {
    prefix
        .chars()
        .next_back()
        .is_some_and(|ch| matches!(ch, '/' | '_' | '@' | '#' | '.'))
}

fn remove_false_starts(text: &str) -> String {
    static WORD: OnceLock<Regex> = OnceLock::new();
    let words = WORD.get_or_init(|| Regex::new(r"[\p{L}\p{N}][\p{L}\p{N}\p{M}'’:\-]*").unwrap());
    let mut result = text.to_owned();
    loop {
        let tokens: Vec<_> = words.find_iter(&result).collect();
        let mut edit = None;
        'scan: for start in 0..tokens.len() {
            for count in (1..=3).rev() {
                let split = start + count;
                let end = split + count;
                if end > tokens.len() || !is_likely_false_start(tokens[start].as_str()) {
                    continue;
                }
                let phrase_gaps_are_horizontal =
                    has_horizontal_gaps(&result, &tokens, start, count)
                        && has_horizontal_gaps(&result, &tokens, split, count);
                let pause = &result[tokens[split - 1].end()..tokens[split].start()];
                let commas = pause.chars().filter(|&ch| ch == ',').count();
                if !phrase_gaps_are_horizontal
                    || pause.is_empty()
                    || commas > 1
                    || !pause.chars().all(|ch| ch == ' ' || ch == '\t' || ch == ',')
                {
                    continue;
                }
                let same_words = (0..count).all(|offset| {
                    tokens[start + offset]
                        .as_str()
                        .eq_ignore_ascii_case(tokens[split + offset].as_str())
                });
                if !same_words {
                    continue;
                }
                let first = tokens[start];
                let second = tokens[split];
                if is_protected_literal_or_comment(&result, first.start())
                    || is_protected_literal_or_comment(&result, second.start())
                {
                    continue;
                }
                // Preserve the first occurrence's capitalization.
                edit = Some((tokens[split - 1].end(), tokens[split + count - 1].end()));
                break 'scan;
            }
        }
        match edit {
            Some((start, end)) => result.replace_range(start..end, ""),
            None => return result,
        }
    }
}

fn has_horizontal_gaps(
    text: &str,
    tokens: &[regex::Match<'_>],
    start: usize,
    count: usize,
) -> bool {
    (0..count.saturating_sub(1)).all(|offset| {
        let left = tokens[start + offset].end();
        let right = tokens[start + offset + 1].start();
        !text[left..right].is_empty() && text[left..right].chars().all(|ch| ch == ' ' || ch == '\t')
    })
}

fn backtrack_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        let months = r"(?:january|february|march|april|may|june|july|august|september|october|november|december)";
        let ordinal = r"(?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|eleventh|twelfth|thirteenth|fourteenth|fifteenth|sixteenth|seventeenth|eighteenth|nineteenth|twentieth|twenty[ -](?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth)|thirtieth|thirty[ -]first)";
        let day = format!(r"(?:\d{{1,2}}(?:st|nd|rd|th)?|{ordinal})");
        let date = format!(
            r"(?:\b{months}[ \t]+{day}\b|\bthe[ \t]+{day}[ \t]+of[ \t]+{months}\b)"
        );
        let time = r"(?:\d{1,4}|\d{1,2}(?:(?::|[ \t]+)\d{2})?)[ \t]*[ap]\.?[ \t]*m\.?";
        let number = r"(?:\d+(?:[.,]\d+|:\d{2})?|\b(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen)\b)";
        let old_token = format!(r"(?:{date}|\b{time}\b|\$\d+(?:[.,]\d+|:\d{{2}})?|{number}|\b[A-Z][\p{{L}}\p{{M}}'’-]*)");
        let new_token = format!(r"(?:\$\d+(?:[.,]\d+|:\d{{2}})?|{date}|\b{time}\b|{number}|[\p{{L}}][\p{{L}}\p{{M}}'’-]*)");
        let separators = r"(?:[,;:.!?]+[ \t]*|[ \t]+)";
        Regex::new(&format!(
            r"(?i)(.*?)({old_token})({separators}(?:no|sorry){separators}i[ \t]+mean|{separators}(?:actually(?:[,;:][ \t]*)?[ \t]+)?make[ \t]+that)([ \t]*)({new_token})"
        ))
        .unwrap()
    })
}

fn is_mentioned_correction(prefix: &str) -> bool {
    let previous = prefix
        .trim_end_matches(char::is_whitespace)
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_ascii_lowercase();
    matches!(
        previous.as_str(),
        "phrase"
            | "say"
            | "says"
            | "said"
            | "saying"
            | "wrote"
            | "write"
            | "reads"
            | "read"
            | "typed"
            | "type"
            | "called"
            | "named"
            | "means"
            | "quote"
            | "quoted"
    )
}

fn same_correction_kind(old: &str, new: &str, prefix: &str) -> bool {
    let old_raw = old.trim();
    let new_raw = new.trim();
    let old_currency = old_raw.starts_with('$');
    let new_currency = new_raw.starts_with('$');
    let old = old_raw.strip_prefix('$').unwrap_or(old_raw);
    let new = new_raw.strip_prefix('$').unwrap_or(new_raw);
    let old_date = parse_month_day(old);
    let new_date = parse_month_day(new);
    if has_month_day_shape(old) || has_month_day_shape(new) {
        return old_date.is_some() && new_date.is_some();
    }
    if (is_weekday(old) && is_weekday(new)) || (is_month(old) && is_month(new)) {
        return true;
    }
    if is_weekday(old) || is_month(old) || is_weekday(new) || is_month(new) {
        return false;
    }
    let old_numeric = numeric_kind(old);
    let new_numeric = numeric_kind(new);
    let old_time = parse_time(old);
    let new_time = parse_time(new);
    if is_time_like(old) || is_time_like(new) {
        if old_currency || new_currency {
            return false;
        }
        if old_time.is_some() && new_time.is_some() {
            return true;
        }
        return is_time_context(prefix)
            && ((old_numeric == Some(NumberKind::Integer) && new_time.is_some())
                || (old_time.is_some_and(|(_, _, meridiem)| meridiem.is_none())
                    && new_numeric == Some(NumberKind::Integer)));
    }
    if let (Some(old_kind), Some(new_kind)) = (old_numeric, new_numeric) {
        if old_kind != NumberKind::Time && new_kind != NumberKind::Time {
            return true;
        }
        return !old_currency
            && !new_currency
            && (old_kind == new_kind
                || (is_time_context(prefix)
                    && matches!(
                        (old_kind, new_kind),
                        (NumberKind::Integer, NumberKind::Time)
                            | (NumberKind::Time, NumberKind::Integer)
                    )));
    }
    if !old_currency
        && !new_currency
        && ((old.chars().all(|ch| ch.is_ascii_digit()) && is_small_number_word(new))
            || (new.chars().all(|ch| ch.is_ascii_digit()) && is_small_number_word(old)))
    {
        return true;
    }
    if !old_currency
        && !new_currency
        && is_small_number_word(old)
        && is_small_number_word(new)
        && matches!(
            last_context_word(prefix).as_str(),
            "need"
                | "want"
                | "order"
                | "book"
                | "reserve"
                | "invite"
                | "buy"
                | "bring"
                | "use"
                | "send"
        )
    {
        return true;
    }
    // Proper names can be corrected to another capitalized name. Requiring
    // capitalization on both sides avoids turning ordinary prose into guesses.
    is_name_correction(old, new)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NumberKind {
    Integer,
    Decimal,
    Thousands,
    Time,
}

fn numeric_kind(value: &str) -> Option<NumberKind> {
    if value.is_empty()
        || !value
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, ':' | '.' | ','))
    {
        return None;
    }
    if value.contains(':') {
        Some(NumberKind::Time)
    } else if value.contains('.') {
        Some(NumberKind::Decimal)
    } else if value.contains(',') {
        if value.split_once(',').is_some_and(|(head, tail)| {
            (1..=3).contains(&head.len())
                && head.chars().all(|ch| ch.is_ascii_digit())
                && tail
                    .split(',')
                    .all(|group| group.len() == 3 && group.chars().all(|ch| ch.is_ascii_digit()))
        }) {
            Some(NumberKind::Thousands)
        } else {
            Some(NumberKind::Decimal)
        }
    } else {
        Some(NumberKind::Integer)
    }
}

fn has_month_day_shape(value: &str) -> bool {
    let words: Vec<_> = value.split_whitespace().collect();
    (is_month_first_shape(&words)) || is_day_first_shape(&words)
}

fn parse_month_day(value: &str) -> Option<(u8, u8)> {
    let words: Vec<_> = value.split_whitespace().collect();
    let (month, day) = if is_month_first_shape(&words) {
        let day_text = words[1..].join(" ");
        (words[0], parse_day(&day_text)?)
    } else if is_day_first_shape(&words) {
        let of_index = words
            .iter()
            .position(|word| word.eq_ignore_ascii_case("of"))?;
        let day_text = words[1..of_index].join(" ");
        (words[of_index + 1], parse_day(&day_text)?)
    } else {
        return None;
    };
    let month = month.to_ascii_lowercase();
    let month = match month.as_str() {
        "january" => 1,
        "february" => 2,
        "march" => 3,
        "april" => 4,
        "may" => 5,
        "june" => 6,
        "july" => 7,
        "august" => 8,
        "september" => 9,
        "october" => 10,
        "november" => 11,
        "december" => 12,
        _ => return None,
    };
    let max_day = match month {
        2 => 29,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (day >= 1 && day <= max_day).then_some((month, day))
}

fn replace_date_day(old: &str, target: &str) -> Option<String> {
    let (month, _) = parse_month_day(old)?;
    let day = parse_day(target)?;
    let max_day = match month {
        2 => 29,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if day == 0 || day > max_day {
        return None;
    }
    let words: Vec<_> = old.split_whitespace().collect();
    if is_month_first_shape(&words) {
        Some(format!("{} {target}", words[0]))
    } else {
        let of_index = words
            .iter()
            .position(|word| word.eq_ignore_ascii_case("of"))?;
        Some(format!("the {target} of {}", words[of_index + 1]))
    }
}

fn has_only_punctuation_suffix(text: &str, end: usize) -> bool {
    text[end..]
        .chars()
        .all(|ch| ch.is_whitespace() || ".,!?;:".contains(ch))
}

fn is_month_first_shape(words: &[&str]) -> bool {
    if words.len() < 2 || !is_month(words[0]) || words.len() > 3 {
        return false;
    }
    parse_day(&words[1..].join(" ")).is_some()
}

fn is_day_first_shape(words: &[&str]) -> bool {
    if !words
        .first()
        .is_some_and(|word| word.eq_ignore_ascii_case("the"))
    {
        return false;
    }
    let Some(of_index) = words
        .iter()
        .position(|word| word.eq_ignore_ascii_case("of"))
    else {
        return false;
    };
    (2..=3).contains(&of_index)
        && of_index + 2 == words.len()
        && is_month(words[of_index + 1])
        && parse_day(&words[1..of_index].join(" ")).is_some()
}

fn parse_day(value: &str) -> Option<u8> {
    let digits = value.trim_end_matches(['s', 't', 'n', 'd', 'r', 'h']);
    if let Ok(day) = digits.parse::<u8>() {
        return Some(day);
    }
    Some(match value.to_ascii_lowercase().as_str() {
        "first" => 1,
        "second" => 2,
        "third" => 3,
        "fourth" => 4,
        "fifth" => 5,
        "sixth" => 6,
        "seventh" => 7,
        "eighth" => 8,
        "ninth" => 9,
        "tenth" => 10,
        "eleventh" => 11,
        "twelfth" => 12,
        "thirteenth" => 13,
        "fourteenth" => 14,
        "fifteenth" => 15,
        "sixteenth" => 16,
        "seventeenth" => 17,
        "eighteenth" => 18,
        "nineteenth" => 19,
        "twentieth" => 20,
        "twenty-first" | "twenty first" => 21,
        "twenty-second" | "twenty second" => 22,
        "twenty-third" | "twenty third" => 23,
        "twenty-fourth" | "twenty fourth" => 24,
        "twenty-fifth" | "twenty fifth" => 25,
        "twenty-sixth" | "twenty sixth" => 26,
        "twenty-seventh" | "twenty seventh" => 27,
        "twenty-eighth" | "twenty eighth" => 28,
        "twenty-ninth" | "twenty ninth" => 29,
        "thirtieth" => 30,
        "thirty-first" | "thirty first" => 31,
        _ => return None,
    })
}

fn is_time_like(value: &str) -> bool {
    let value = value.to_ascii_lowercase().replace(['.', ' '], "");
    value.contains(':')
        || ((value.ends_with("am") || value.ends_with("pm"))
            && value[..value.len() - 2]
                .chars()
                .all(|ch| ch.is_ascii_digit()))
}

fn parse_time(value: &str) -> Option<(u8, u8, Option<char>)> {
    let normalized = value.trim().to_ascii_lowercase().replace(['.', ' '], "");
    let (time, meridiem) = if let Some(time) = normalized.strip_suffix("am") {
        (time, Some('a'))
    } else if let Some(time) = normalized.strip_suffix("pm") {
        (time, Some('p'))
    } else {
        (normalized.as_str(), None)
    };
    let (hour, minute) = if let Some((hour, minute)) = time.split_once(':') {
        (hour.parse::<u8>().ok()?, minute.parse::<u8>().ok()?)
    } else if meridiem.is_some() && time.len() >= 3 && time.len() <= 4 {
        if !time.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let (hour, minute) = time.split_at(time.len() - 2);
        (hour.parse::<u8>().ok()?, minute.parse::<u8>().ok()?)
    } else {
        (time.parse::<u8>().ok()?, 0)
    };
    if meridiem.is_none() && !value.contains(':') {
        return None;
    }
    let hour_ok = match meridiem {
        Some(_) => (1..=12).contains(&hour),
        None => hour <= 23,
    };
    (hour_ok && minute <= 59).then_some((hour, minute, meridiem))
}

fn normalize_explicit_time(value: &str) -> Option<String> {
    let (hour, minute, meridiem) = parse_time(value)?;
    let meridiem = match meridiem? {
        'a' => "AM",
        'p' => "PM",
        _ => return None,
    };
    if minute == 0 {
        Some(format!("{hour} {meridiem}"))
    } else {
        Some(format!("{hour}:{minute:02} {meridiem}"))
    }
}

fn is_name_correction(old: &str, new: &str) -> bool {
    is_plain_capitalized_name(old)
        && is_plain_capitalized_name(new)
        && !is_single_pronoun(old)
        && !is_single_pronoun(new)
        && new.split_whitespace().count() <= 3
}

fn is_plain_capitalized_name(word: &str) -> bool {
    !word.is_empty()
        && word.chars().count() <= 40
        && word.split(['-', '\'', '’']).all(|part| {
            let mut chars = part.chars();
            chars.next().is_some_and(char::is_uppercase)
                && chars.all(char::is_lowercase)
                && part.chars().count() <= 20
        })
        && !word
            .chars()
            .any(|ch| ch.is_numeric() || matches!(ch, '_' | '/' | '@' | '.'))
}

fn is_time_context(prefix: &str) -> bool {
    matches!(
        last_context_word(prefix).as_str(),
        "at" | "around" | "by" | "until" | "before" | "after"
    )
}

/// Scheduling verbs make `for` and `to` clear clock introductions. Keep these
/// phrases narrowly scoped so ordinary prose ending in either preposition is
/// not enough to reinterpret a spoken number as a time.
pub(crate) fn is_explicit_clock_context(prefix: &str) -> bool {
    if is_time_context(prefix) {
        return true;
    }
    static REGEX: OnceLock<Regex> = OnceLock::new();
    let regex = REGEX.get_or_init(|| {
        Regex::new(
            r"(?i)(?:^|[.!?][ \t]*)(?:(?:please|can you|could you)[ \t]+|let['’]s[ \t]+)?(?:schedule|reschedule|book|set|move)[ \t]+(?:it|(?:(?:a|an|the|my|our|your|this|that)[ \t]+)?(?:meeting|call|appointment|alarm|reminder|event)(?:[ \t]+with[ \t]+[\p{L}’'-]+(?:[ \t]+[\p{L}’'-]+){0,2})?)[ \t]+(?:for|to)[ \t]*$",
        )
        .unwrap()
    });
    regex.is_match(prefix)
}

fn is_small_number_word(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "one"
            | "two"
            | "three"
            | "four"
            | "five"
            | "six"
            | "seven"
            | "eight"
            | "nine"
            | "ten"
            | "eleven"
            | "twelve"
            | "thirteen"
            | "fourteen"
            | "fifteen"
            | "sixteen"
            | "seventeen"
            | "eighteen"
            | "nineteen"
    )
}

fn is_make_that(cue: &str) -> bool {
    cue.to_ascii_lowercase().contains("make")
}

fn is_new_cue(cue: &str) -> bool {
    let cue = cue.to_ascii_lowercase();
    cue.contains("sorry") || cue.contains("make")
}

fn last_context_word(prefix: &str) -> String {
    prefix
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim_matches(|ch: char| !ch.is_alphanumeric())
        .to_ascii_lowercase()
}

fn is_contact_context(prefix: &str) -> bool {
    let words: Vec<_> = prefix
        .split_whitespace()
        .rev()
        .take(3)
        .map(|word| {
            word.trim_matches(|ch: char| !ch.is_alphanumeric())
                .to_ascii_lowercase()
        })
        .collect();
    words.iter().any(|word| {
        matches!(
            word.as_str(),
            "call" | "email" | "contact" | "text" | "message"
        )
    })
}

fn is_single_pronoun(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "i" | "me"
            | "we"
            | "us"
            | "you"
            | "he"
            | "him"
            | "she"
            | "her"
            | "it"
            | "they"
            | "them"
            | "this"
            | "that"
            | "these"
            | "those"
    )
}

fn is_weekday(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"
    )
}

fn is_month(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "january"
            | "february"
            | "march"
            | "april"
            | "may"
            | "june"
            | "july"
            | "august"
            | "september"
            | "october"
            | "november"
            | "december"
    )
}

fn is_likely_false_start(phrase: &str) -> bool {
    let first = phrase
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        first.as_str(),
        "i" | "we" | "you" | "they" | "he" | "she" | "it"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekday_time_backtracks_replace_complete_schedule() {
        for (input, expected) in [
            ("Let's meet on Monday at 3 PM. Actually, make that Wednesday at 4 PM.", "Let's meet on Wednesday at 4 PM."),
            ("Schedule the meeting for Friday at eleven AM. Sorry, I mean Tuesday at nine AM.", "Schedule the meeting for Tuesday at 9 AM."),
            ("Book it for Saturday at two thirty PM, make that Sunday at five fifteen PM tomorrow.", "Book it for Sunday at 5:15 PM tomorrow."),
            ("Meet next Monday morning, actually make that next Monday afternoon.", "Meet next Monday afternoon."),
        ] {
            assert_eq!(autocorrect(input, CleanupLevel::High), expected, "{input:?}");
        }
    }

    #[test]
    fn restarts_direct_scheduling_clauses_after_actually() {
        for (input, expected) in [
            (
                "Let's meet on Friday, actually no, let's meet on Tuesday.",
                "Let's meet on Tuesday.",
            ),
            (
                "Let's meet at three PM. Actually, let's meet at four PM.",
                "Let's meet at 4 PM.",
            ),
            (
                "Hey Alex, let's meet on Monday, actually Wednesday. The revised budget is ₹1,50,000.",
                "Hey Alex, let's meet on Wednesday. The revised budget is ₹1,50,000.",
            ),
        ] {
            assert_eq!(autocorrect(input, CleanupLevel::High), expected, "{input:?}");
        }
    }

    #[test]
    fn clock_review_gate_requires_anchored_guarded_scheduling_correction() {
        for raw in [
            "Book it for 620 a.m. Actu 745 p.m.",
            "Schedule a meeting for 3:30 PM. Actual 15 pm.",
            "Reschedule our call for 2:30 PM. Actual fifteen pm.",
        ] {
            assert!(needs_clock_review(raw), "{raw:?}");
        }
        for raw in [
            "Schedule a meeting for 3:30 PM. Actual 4:15 PM.",
            "The phrase schedule a meeting for 3:30 PM. Actual 15 pm.",
            "Schedule a meeting for 3:30 PM? Actual 15 pm.",
            "Schedule a meeting for 3:30 PM. Actual 15 pm tomorrow.",
            "Schedule a meeting for 3:30 PM. Actually 15 pm.",
            "Schedule a meeting for 3:30 PM. Actual fifteen.",
            "Schedule a meeting for 3:30 PM. Actual 99 pm.",
            "Schedule a meeting for 3:30 PM. Actual 26:72 PM.",
            "Schedule a meeting for 3:30 PM. Actual 013 pm.",
            "Schedule a meeting for 3:30 PM. Actual 0.15 PM.",
            "Schedule a meeting for 3:30 PM. Actu 26:72 PM.",
        ] {
            assert!(!needs_clock_review(raw), "{raw:?}");
        }
    }

    #[test]
    fn clock_review_confirmation_preserves_prefix_and_clock_values() {
        for (original, candidate) in [
            (
                "Book it for 620 a.m. Actu 745 p.m.",
                "Book it for 620 a.m. actually 7:45 PM.",
            ),
            (
                "Schedule a meeting for 3:30 PM. Actual 15 pm.",
                "Schedule a meeting for 3:30 PM. actually 5:15 PM.",
            ),
            (
                "Reschedule our call for 2:30 PM. Actual fifteen pm.",
                "Reschedule our call for 2:30 PM. actually 5:15 PM.",
            ),
        ] {
            assert!(
                confirms_clock_review(original, candidate),
                "{original:?} => {candidate:?}"
            );
        }
        for (original, candidate) in [
            (
                "Schedule a meeting for 3:30 PM. Actual 15 pm.",
                "Schedule a meeting for 3:30 PM. actually 5:16 PM.",
            ),
            (
                "Schedule a meeting for 3:30 PM. Actual 15 pm.",
                "Schedule a meeting for 3:30 AM. actually 5:15 PM.",
            ),
            (
                "Schedule a meeting for 3:30 PM. Actual 15 pm.",
                "Book it for 3:30 PM. actually 5:15 PM.",
            ),
            (
                "Schedule a meeting for 3:30 PM? Actual 15 pm.",
                "Schedule a meeting for 3:30 PM? actually 5:15 PM.",
            ),
            (
                "Schedule a meeting for 3:30 PM. Actual 15 pm.",
                "Schedule a meeting for 3:30 PM. actually 4:16 PM.",
            ),
            (
                "Schedule a meeting for 3:30 PM. Actual 15 pm.",
                "Schedule a meeting for 3:30 PM. actually 5:15 AM.",
            ),
            (
                "Schedule a meeting for 3:30 PM. Actually 15 pm.",
                "Schedule a meeting for 3:30 PM. actually 5:15 PM.",
            ),
        ] {
            assert!(
                !confirms_clock_review(original, candidate),
                "{original:?} => {candidate:?}"
            );
        }
    }

    #[test]
    fn revises_only_the_preceding_word_and_preserves_the_clause() {
        for level in [
            CleanupLevel::Light,
            CleanupLevel::Medium,
            CleanupLevel::High,
        ] {
            assert_eq!(
                autocorrect("Tuesday, no, I mean Wednesday.", level),
                "Wednesday."
            );
            assert_eq!(
                autocorrect("Meet on Tuesday, no, I mean Wednesday.", level),
                "Meet on Wednesday."
            );
            assert_eq!(
                autocorrect("Meet on Tuesday no I mean Wednesday.", level),
                "Meet on Wednesday."
            );
            assert_eq!(
                autocorrect(
                    "We can meet Friday. Tuesday, no, I mean Wednesday at noon.",
                    level
                ),
                "We can meet Friday. Wednesday at noon."
            );
            assert_eq!(
                autocorrect("We should meet at 10:30, no, I mean 10:45 tomorrow.", level),
                "We should meet at 10:45 tomorrow."
            );
            assert_eq!(
                autocorrect("It costs 15, no, I mean 50 dollars.", level),
                "It costs 50 dollars."
            );
        }
    }

    #[test]
    fn requires_same_kind_and_leaves_prose_quotes_and_mentions_alone() {
        for text in [
            "Meet on Tuesday, no, I mean Wednesday.",
            "The phrase Tuesday, no, I mean Wednesday is in the transcript.",
            "‘Tuesday, no, I mean Wednesday.’",
            "// Tuesday, no, I mean Wednesday",
            "Tuesday, no, I mean a wonderful day.",
            "@Tuesday, no, I mean Wednesday.",
            "Monday, no, I mean the next day.",
        ] {
            if text.starts_with("Meet") {
                assert_eq!(autocorrect(text, CleanupLevel::High), "Meet on Wednesday.");
            } else {
                assert_eq!(autocorrect(text, CleanupLevel::High), text, "{text:?}");
            }
        }
        assert_eq!(
            autocorrect("Call Alex, no, I mean Jordan.", CleanupLevel::Light),
            "Call Jordan."
        );
        assert_eq!(
            autocorrect("Meet at 10:30, no, I mean 10:45.", CleanupLevel::Light),
            "Meet at 10:45."
        );
        assert_eq!(
            autocorrect("Meet at 10:300, no, I mean 10:450.", CleanupLevel::Light),
            "Meet at 10:300, no, I mean 10:450."
        );
        assert_eq!(
            autocorrect("Meet at 10:30, no, I mean 10:450.", CleanupLevel::Light),
            "Meet at 10:30, no, I mean 10:450."
        );
        assert_eq!(
            autocorrect("It costs 15, no, I mean 50abc.", CleanupLevel::Light),
            "It costs 15, no, I mean 50abc."
        );
        assert_eq!(
            autocorrect(
                "It costs 15.25, no, I mean 50.75 dollars.",
                CleanupLevel::Light
            ),
            "It costs 50.75 dollars."
        );
    }

    #[test]
    fn handles_parakeet_sentence_and_currency_backtracks() {
        let cases = [
            (
                "Meet on Tuesday? No, I mean Wednesday.",
                "Meet on Wednesday.",
            ),
            (
                "We need to meet on Monday. No, I mean Tuesday.",
                "We need to meet on Tuesday.",
            ),
            ("It is $15.25, no, I mean $20.75.", "It is $20.75."),
            ("Pay $15, no, I mean $20.75.", "Pay $20.75."),
            ("Pay $15.75, no, I mean $20.", "Pay $20."),
            ("Pay $1,000, no I mean $2,000.", "Pay $2,000."),
            ("Meet at 10, no I mean 10:30.", "Meet at 10:30."),
            ("Call Anne-Marie, no I mean Mary-Jane.", "Call Mary-Jane."),
            ("Call Bob, no, I mean Öram.", "Call Öram."),
            (
                "Call Emma. No, I mean Alice tomorrow.",
                "Call Alice tomorrow.",
            ),
            ("It costs 15. No. I mean$50.", "It costs $50."),
            ("It is $15. No, I mean $50.", "It is $50."),
            ("It is $15, no, I mean 50.", "It is $50."),
        ];
        for (raw, expected) in cases {
            assert_eq!(autocorrect(raw, CleanupLevel::Medium), expected, "{raw:?}");
        }
    }

    #[test]
    fn handles_chained_sorry_and_make_that_corrections() {
        let cases = [
            (
                "The flight is Friday, no, I mean Saturday, no, I mean Sunday.",
                "The flight is Sunday.",
            ),
            (
                "Meet on Tuesday, sorry, I mean Wednesday.",
                "Meet on Wednesday.",
            ),
            ("It costs $20, make that $30.", "It costs $30."),
            ("It costs$20, make that$30.", "It costs $30."),
            (
                "Meet Tuesday. Actually, make that Wednesday.",
                "Meet Wednesday.",
            ),
            ("Call Alex, actually make that Jordan.", "Call Jordan."),
            ("Meet Monday, make that Tuesday.", "Meet Tuesday."),
            (
                "We need 10, make that twelve chairs.",
                "We need twelve chairs.",
            ),
            ("Call Alex, make that Jordan.", "Call Jordan."),
        ];
        for (raw, expected) in cases {
            assert_eq!(autocorrect(raw, CleanupLevel::Medium), expected, "{raw:?}");
        }
        assert_eq!(
            autocorrect(
                &["Meet Tuesday, no I mean Wednesday."; 10].join(" "),
                CleanupLevel::Medium
            ),
            ["Meet Wednesday."; 10].join(" ")
        );
    }

    #[test]
    fn corrects_multi_token_times_and_calendar_dates_at_medium_and_high() {
        let cases = [
            ("Meet at 3 PM, no, I mean 4 PM.", "Meet at 4 PM."),
            (
                "Meet at 3:30 p.m., actually make that 4:15 p.m.",
                "Meet at 4:15 PM.",
            ),
            (
                "We leave at 1030am, actually make that 1130am.",
                "We leave at 11:30 AM.",
            ),
            (
                "We leave at 1030 a.m. Actually make that 1130 a.m.",
                "We leave at 11:30 AM.",
            ),
            (
                "Book it for 2 pm. Make that 2 30 p.m.",
                "Book it for 2:30 PM.",
            ),
            (
                "Meet at 3:30 p.m., actually make that 4:15 p.m. tomorrow.",
                "Meet at 4:15 PM tomorrow.",
            ),
            (
                "Meet at 3:30 p.m., actually make that 4:15 p.m., please.",
                "Meet at 4:15 PM, please.",
            ),
            (
                "Move it to March 12, no, I mean April 15.",
                "Move it to April 15.",
            ),
            (
                "Move it to the 12th of March. No, I mean the 15th of April.",
                "Move it to the 15th of April.",
            ),
            (
                "Move it to March twelfth? No, I mean April 15th.",
                "Move it to April 15th.",
            ),
            (
                "The deadline is the 3rd of June. Sorry. I mean the 13th of June.",
                "The deadline is the 13th of June.",
            ),
            (
                "The deadline is June 3rd, sorry, I mean June 13.",
                "The deadline is June 13.",
            ),
            (
                "Meet at 3 PM, no, I mean 4 PM, then move it to March 12, no, I mean April 15.",
                "Meet at 4 PM, then move it to April 15.",
            ),
        ];
        for level in [CleanupLevel::Medium, CleanupLevel::High] {
            for (raw, expected) in cases {
                assert_eq!(autocorrect(raw, level), expected, "{raw:?}");
            }
        }
    }

    #[test]
    fn high_corrects_only_final_actually_time_backtracks() {
        for (raw, expected) in [
            (
                "Schedule a meeting for three thirty PM, actually four fifteen PM.",
                "Schedule a meeting for 4:15 PM.",
            ),
            (
                "Schedule a call with Sam for three thirty PM, actually four fifteen PM.",
                "Schedule a call with Sam for 4:15 PM.",
            ),
            (
                "Move our meeting to three thirty PM, actually four fifteen PM.",
                "Move our meeting to 4:15 PM.",
            ),
            (
                "Book a call for three thirty PM, actually four fifteen PM.",
                "Book a call for 4:15 PM.",
            ),
            (
                "Please schedule the meeting for three thirty PM, actually four fifteen PM.",
                "Please schedule the meeting for 4:15 PM.",
            ),
            (
                "Could you set my alarm for three thirty PM, actually four fifteen PM.",
                "Could you set my alarm for 4:15 PM.",
            ),
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::High), expected, "{raw:?}");
        }
        assert_eq!(
            autocorrect("Meet at 3 30 p.m. Actually 415 pm.", CleanupLevel::High),
            "Meet at 4:15 PM."
        );
        for raw in [
            "Meet at 3 30 p.m. Actually 415 pm tomorrow.",
            "Meet at 3 30 p.m. Actually 415 pm, please.",
            "Meet at 3 30 p.m. Actually make the 415 pm.",
            "The phrase says 3 30 p.m. Actually 415 pm.",
            "Meet at 3 30 p.m. Actually 1345 pm.",
            "Meet at 3 30 p.m. Actually 415.",
            "Meet at 3 PM. Actually 4 PM?",
            "Meet at 3 PM. Actually? 4 PM.",
            "Meet at -3 PM. Actually 4 PM.",
            "Meet at 12:99 PM. Actually 4 PM.",
            "We close at 5 pm actually 6pm is when the doors lock.",
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::High), raw, "{raw:?}");
        }
        for (raw, expected) in [
            ("Meet at eight AM. Actually, nine AM.", "Meet at 9 AM."),
            (
                "Meet at eight AM. Actually, make that nine AM.",
                "Meet at 9 AM.",
            ),
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::High), expected, "{raw:?}");
        }
        for raw in [
            "Meet at 8 AM? Actually 9 AM.",
            "The phrase meet at eight AM actually nine AM.",
            "He said, quote, meet at eight AM. Actually nine AM.",
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::High), raw, "{raw:?}");
        }
        assert_eq!(
            autocorrect("Meet at 3 30 p.m. Actually 415 pm.", CleanupLevel::Medium),
            "Meet at 3 30 p.m. Actually 415 pm."
        );
        assert_eq!(
            autocorrect("Meet at 3 PM, actually 4 PM.", CleanupLevel::High),
            "Meet at 4 PM."
        );
        assert_eq!(
            autocorrect("Meet at 3 p.m., actually 4 p.m.", CleanupLevel::High),
            "Meet at 4 PM."
        );
        for raw in [
            "Call me by 2 30 pm actually 3 15 pm",
            "Leave at 8 a.m. actually 9 a.m.",
        ] {
            let expected = if raw.starts_with("Call") {
                "Call me by 3:15 PM"
            } else {
                "Leave at 9 AM."
            };
            assert_eq!(autocorrect(raw, CleanupLevel::High), expected);
        }
        for (raw, expected) in [
            (
                "Call me by two thirty PM actually three fifteen PM",
                "Call me by 3:15 PM",
            ),
            (
                "Meet at eight oh five a.m. Actually nine forty-five AM.",
                "Meet at 9:45 AM.",
            ),
            (
                "Meet at two PM, make that nine forty-five AM.",
                "Meet at 9:45 AM.",
            ),
            (
                "Meet at eight thirty AM, sorry I mean 9:05 PM.",
                "Meet at 9:05 PM.",
            ),
            ("Meet at 8:30 AM, no I mean nine PM.", "Meet at 9 PM."),
            ("Meet at 8.05 a.m. Actually 945 AM", "Meet at 9:45 AM"),
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::High), expected, "{raw:?}");
        }
        for raw in [
            "The phrase two PM actually three PM is in the notes.",
            "Meet at two PM actually three PM tomorrow.",
            "Meet at two PM actually three PM?",
            "Meet at two PM actually three PM please.",
            "Meet at two PM actually three.",
            "Meet at two PM actually three sixty PM.",
            "Meet at two PM Actu three PM.",
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::High), raw, "{raw:?}");
        }
    }

    #[test]
    fn multi_token_time_and_date_guards_prevent_partial_or_contextless_edits() {
        for raw in [
            "Meet at 3 PM, no, I mean 4 people.",
            "Meet at 3 PM, no, I mean 4 PM_ID.",
            "Send to test-3 PM, no, I mean 4 PM.",
            "Meet at 3 PM, no, I mean 99.",
            "Price $3 PM, no, I mean 4 PM.",
            "Check 3:30 p.m., no, I mean 4:15 p.m.@example.com.",
            "Check 3:30 p.m.-alpha, no, I mean 4:15 p.m.-beta.",
            "Data p.m.-alpha, no, I mean p.m.-beta.",
            "Move it to March 12, no, I mean 31 dollars.",
            "Move it to February 12, no, I mean 31.",
            "Move it to April 31, no, I mean May 15.",
            "Move it to March 12, no, I mean 4 PM.",
            "The docs say March 12, no, I mean April 15.",
            "The phrase 3 PM, no, I mean 4 PM is in the docs.",
            "‘Move it to March 12, no, I mean April 15.’",
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::High), raw, "{raw:?}");
        }
        assert_eq!(
            autocorrect("Meet at 3:30, no, I mean 4.", CleanupLevel::Medium),
            "Meet at 4."
        );
        assert_eq!(
            autocorrect("Meet at 3:30, no, I mean 4 tomorrow.", CleanupLevel::Medium),
            "Meet at 4 tomorrow."
        );
        assert_eq!(
            autocorrect("Meet at 3 PM, no, I mean 4 PM.", CleanupLevel::Light),
            "Meet at 3 PM, no, I mean 4 PM."
        );
        assert_eq!(
            autocorrect(
                "Move it to March 12, no, I mean April 15.",
                CleanupLevel::Light
            ),
            "Move it to March 12, no, I mean April 15."
        );
    }

    #[test]
    fn make_that_rejects_mixed_mentions_urls_codes_and_ordinary_prose() {
        for text in [
            "Call Alex, make that Jordan@example.org.",
            "Go to https://foo.dev/Friday, make that Saturday.",
            "Use build-15, make that 17.",
            "I love Paris, make that Parisian dish.",
            "The docs say Monday, make that Tuesday.",
            "In June, make that July report public.",
            "Visit foo.Friday, make that Sunday.",
            "Ship on Friday, make that July.",
            "View PR123, make that 456.",
            "Use #123, make that 456.",
            "Use 0x10, make that 20.",
            "Meet 12:30, make that $15.",
            "Use $10, make that 12:30.",
            "‘It costs 20, make that 30.’",
            "The phrase 20, make that 30 is in the example.",
            "I am sorry, I mean I should call Alex.",
        ] {
            assert_eq!(autocorrect(text, CleanupLevel::High), text, "{text:?}");
        }
        assert_eq!(
            autocorrect(
                "Use 10. Actually make that twelve items.",
                CleanupLevel::Medium
            ),
            "Use twelve items."
        );
        for raw in [
            "Meet Tuesday, sorry, I mean Wednesday.",
            "It costs $20, make that $30.",
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::Light), raw);
        }
    }

    #[test]
    fn does_not_treat_pronouns_or_partial_targets_as_names() {
        for raw in [
            "Monday is fine. No, I mean it.",
            "I. No, I mean Alice.",
            "Tuesday no I meanWednesday.",
        ] {
            assert_eq!(autocorrect(raw, CleanupLevel::Medium), raw, "{raw:?}");
        }
        let quoted = "‘Meet on Tuesday? No, I mean Wednesday.’";
        assert_eq!(autocorrect(quoted, CleanupLevel::Medium), quoted);
    }

    #[test]
    fn removes_likely_false_starts_at_medium_and_high_only() {
        assert_eq!(
            autocorrect("I I need to go.", CleanupLevel::Light),
            "I I need to go."
        );
        assert_eq!(
            autocorrect("I I need to go.", CleanupLevel::Medium),
            "I need to go."
        );
        assert_eq!(
            autocorrect("we should we should go.", CleanupLevel::High),
            "we should go."
        );
        assert_eq!(
            autocorrect("We should we should go.", CleanupLevel::High),
            "We should go."
        );
        assert_eq!(
            autocorrect("I think, I think we should go.", CleanupLevel::Medium),
            "I think we should go."
        );
    }

    #[test]
    fn does_not_remove_emphasis_or_lexical_repetition() {
        for text in [
            "very very good.",
            "had had enough.",
            "that that is the point.",
        ] {
            assert_eq!(autocorrect(text, CleanupLevel::High), text);
        }
    }

    #[test]
    fn repeated_phrase_scan_requires_exact_horizontal_token_windows() {
        for text in [
            "I paid 50 dollars I paid 60 dollars.",
            "I\nI need to go.",
            "I think; I think we should go.",
            "I think, I, think we should go.",
            "Piano I mean Paul.",
            "Tuesday\nno I mean Wednesday.",
        ] {
            assert_eq!(autocorrect(text, CleanupLevel::High), text, "{text:?}");
        }
        assert_eq!(
            autocorrect("I paid 50 dollars I paid 50 dollars.", CleanupLevel::High),
            "I paid 50 dollars I paid 50 dollars."
        );
    }

    #[test]
    fn does_not_change_quotes_or_code_comments() {
        let quoted = "He wrote \"I think, I think it works\".";
        assert_eq!(autocorrect(quoted, CleanupLevel::High), quoted);
        let comment = "// I think, I think this is fine";
        assert_eq!(autocorrect(comment, CleanupLevel::High), comment);
    }

    #[test]
    fn engine_skips_autocorrect_for_none_and_code_tones() {
        use super::super::{AppContext, TextEngine};

        let raw = "Tuesday, no, I mean Wednesday.";
        let engine = TextEngine::default();
        assert_eq!(
            engine
                .process(raw, CleanupLevel::None, &AppContext::default())
                .text,
            raw
        );
        for bundle_id in ["com.apple.Terminal", "com.todesktop.cursor"] {
            let context = AppContext {
                bundle_id: bundle_id.into(),
                window_title: String::new(),
            };
            assert_eq!(engine.process(raw, CleanupLevel::High, &context).text, raw);
        }
        assert_eq!(
            engine
                .process(raw, CleanupLevel::Medium, &AppContext::default())
                .text,
            "Wednesday."
        );
    }
}
