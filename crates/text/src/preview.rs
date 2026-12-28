//! A partial hypothesis can end halfway through "scratch that itch". Keep the
//! displayed draft until the recognizer has finalized the relevant words.
use crate::transform::is_explicit_clock_context;
use regex::Regex;
use std::sync::OnceLock;

fn possible_edit() -> &'static Regex {
    static EDIT: OnceLock<Regex> = OnceLock::new();
    EDIT.get_or_init(|| {
        Regex::new(
            r"(?i)\bscratch\s+that\b|\breplace\s+[^.!?\n]+?\s+with\b|\bchange\s+(?:the\s+)?last\s+word\s+to\b",
        )
        .unwrap()
    })
}

/// Snippet invocations are resolved only after recognition stops. Their bodies
/// can contain secrets or deliberate whitespace, so never publish a live draft
/// while the transcript still looks like a standalone invocation.
fn possible_snippet_invocation() -> &'static Regex {
    static SNIPPET: OnceLock<Regex> = OnceLock::new();
    SNIPPET.get_or_init(|| {
        Regex::new(r"(?i)^insert snippet(?:\s+[\w-]+)*(?:\s+(?:end|finish)\s+snippet)?$").unwrap()
    })
}

fn possible_correction() -> &'static Regex {
    static CORRECTION: OnceLock<Regex> = OnceLock::new();
    CORRECTION.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\b(?:no|sorry)\b(?:[,;:][ \t]*|[ \t]+|[.!?][ \t]+)\bi[ \t]+\bmean\b|\bi[ \t]+\bmean\b|\b(?:actually(?:[,;:][ \t]*)?[ \t]+)?make[ \t]+that\b)",
        )
        .unwrap()
    })
}

fn standalone_actually() -> &'static Regex {
    static ACTUALLY: OnceLock<Regex> = OnceLock::new();
    ACTUALLY.get_or_init(|| Regex::new(r"(?i)\bactually\b").unwrap())
}

fn has_stable_continuation(suffix: &str) -> bool {
    suffix
        .chars()
        .any(|ch| !ch.is_whitespace() && !".,!?;:".contains(ch))
}

fn correction_target_is_incomplete(prefix: &str, suffix: &str) -> bool {
    let previous = prefix.trim_end_matches(|c: char| c.is_whitespace() || ",;:.!?".contains(c));
    let target = suffix
        .trim()
        .trim_start_matches(|c: char| ",;:.!?".contains(c))
        .trim_end_matches(|c: char| ",;:.!?".contains(c))
        .trim();
    if target.is_empty() {
        return true;
    }

    static PREVIOUS_CLOCK: OnceLock<Regex> = OnceLock::new();
    let previous_clock = PREVIOUS_CLOCK.get_or_init(|| {
        Regex::new(r"(?i)\b(?:\d{1,2}(?::\d{2})?|\d{3,4})[ \t]*[ap]\.?m\.?$").unwrap()
    });
    if previous_clock.is_match(previous) {
        static TARGET_CLOCK: OnceLock<Regex> = OnceLock::new();
        static MERIDIEM: OnceLock<Regex> = OnceLock::new();
        let target_clock = TARGET_CLOCK.get_or_init(|| {
            Regex::new(r"(?i)^(?:\d{1,2}(?::\d{0,2})?|\d{3,4}|\d{1,2}[ \t]+\d{1,2})(?:[ \t]*[ap](?:\.?m\.?)?)?$").unwrap()
        });
        let meridiem = MERIDIEM.get_or_init(|| Regex::new(r"(?i)[ \t]*[ap]\.?m\.?$").unwrap());
        if target_clock.is_match(target) && !meridiem.is_match(target) {
            return true;
        }
    }

    static PREVIOUS_DATE: OnceLock<Regex> = OnceLock::new();
    let previous_date = PREVIOUS_DATE.get_or_init(|| {
        Regex::new(&format!(
            r"(?i)(?:\b{MONTH_NAMES}\s+\d{{1,2}}(?:st|nd|rd|th)?|\b\d{{1,2}}(?:st|nd|rd|th)?\s+of\s+{MONTH_NAMES})$"
        ))
        .unwrap()
    });
    if previous_date.is_match(previous) {
        let parts: Vec<_> = target.split_whitespace().collect();
        static MONTH_NAME: OnceLock<Regex> = OnceLock::new();
        let month_name =
            MONTH_NAME.get_or_init(|| Regex::new(&format!(r"(?i)^{MONTH_NAMES}$")).unwrap());
        let month = parts.first().is_some_and(|word| month_name.is_match(word));
        if month
            && (parts.len() == 1
                || (parts.len() == 2
                    && parts[1].len() == 1
                    && parts[1].chars().all(|ch| ch.is_ascii_digit())))
        {
            return true;
        }
        static PARTIAL_ORDINAL_DATE: OnceLock<Regex> = OnceLock::new();
        let partial_ordinal = PARTIAL_ORDINAL_DATE.get_or_init(|| {
            Regex::new(r"(?i)^(?:the\s+)?(?:\d{1,2}(?:st|nd|rd|th)?(?:\s+of)?|the)$").unwrap()
        });
        if partial_ordinal.is_match(target) {
            return true;
        }
    }
    false
}

fn standalone_clock_correction_is_incomplete(suffix: &str) -> bool {
    let target = suffix
        .trim()
        .trim_start_matches(|c: char| ",;:.!?".contains(c))
        .trim_end_matches(|c: char| ",;:.!?".contains(c))
        .trim();
    if target.is_empty() {
        return true;
    }
    // Exact clock-shaped tails are provisional until a meridiem arrives.
    // Allow digit clocks, split hour/minute speech, and spoken number words.
    static CLOCK: OnceLock<Regex> = OnceLock::new();
    let clock = CLOCK.get_or_init(|| {
        Regex::new(r"(?i)^(?:\d{1,2}(?::\d{0,2}|\.\d{0,2})?|\d{3,4}|\d{1,2}[ \t]+\d{1,2}|(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)(?:[ \t]+(?:oh(?:[ \t]+(?:one|two|three|four|five|six|seven|eight|nine))?|(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty)(?:[- ](?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve))?))?)(?:[ \t]*[ap](?:\.?m\.?)?)?$").unwrap()
    });
    static PARTIAL_MINUTE: OnceLock<Regex> = OnceLock::new();
    let partial_minute = PARTIAL_MINUTE.get_or_init(|| {
        Regex::new(r"(?i)^(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)[ \t]+(?:twenty|thirty|forty|fifty)-[a-z]{1,5}$").unwrap()
    });
    static MERIDIEM: OnceLock<Regex> = OnceLock::new();
    let meridiem =
        MERIDIEM.get_or_init(|| Regex::new(r"(?i)[ \t]*[ap]\.m\.?$|[ \t]*[ap]m\.?$").unwrap());
    (clock.is_match(target) || partial_minute.is_match(target)) && !meridiem.is_match(target)
}

fn compound_day_clock_target_is_incomplete(suffix: &str) -> bool {
    static WEEKDAY_TARGET: OnceLock<Regex> = OnceLock::new();
    let weekday_target = WEEKDAY_TARGET.get_or_init(|| {
        Regex::new(
            r"(?i)^\s*(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday)(?:\s+at)?\s*[.,!?;:]?$",
        )
        .unwrap()
    });
    if weekday_target.is_match(suffix.trim()) {
        return true;
    }

    static DAY_CLOCK: OnceLock<Regex> = OnceLock::new();
    let day_clock = DAY_CLOCK.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday)\s+at\s+(.+)$",
        )
        .unwrap()
    });
    day_clock
        .captures(suffix)
        .and_then(|capture| capture.get(1))
        .is_some_and(|clock| standalone_clock_correction_is_incomplete(clock.as_str()))
}

const MONTH_NAMES: &str =
    r"(?:january|february|march|april|may|june|july|august|september|october|november|december)";

fn has_clock_correction_context(prefix: &str) -> bool {
    static OLD_CLOCK: OnceLock<Regex> = OnceLock::new();
    let old_clock = OLD_CLOCK.get_or_init(|| {
        Regex::new(r"(?i)(?:\b\d{1,2}(?::\d{2}|\.\d{2})?|\b\d{3,4}|\b\d{1,2}[ \t]+\d{1,2}|\b(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)(?:[ \t]+(?:oh[ \t]+)?(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty)(?:[- ](?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve))?)?)[ \t]*[ap]\.?m\.?$").unwrap()
    });
    let prefix = prefix.trim_end_matches(|c: char| c.is_whitespace() || ",;:.!?".contains(c));
    old_clock
        .find(prefix)
        .is_some_and(|clock| is_explicit_clock_context(&prefix[..clock.start()]))
}

/// `stable_bytes` is the length of the last finalized draft. A provisional
/// command must not mutate another app. Also wait on a trailing scratch at a
/// segment boundary until more context arrives or recording stops.
pub fn hold_edit_preview(raw: &str, stable_bytes: usize) -> bool {
    if !raw.is_char_boundary(stable_bytes) {
        return true;
    }
    let trimmed = raw.trim();
    if !trimmed.to_lowercase().ends_with(" and snippet")
        && possible_snippet_invocation().is_match(trimmed)
    {
        return true;
    }
    for command in possible_edit().find_iter(raw) {
        if command.end() > stable_bytes {
            return true;
        }
        let suffix = &raw[command.end()..stable_bytes];
        if suffix
            .trim_matches(|c: char| c.is_whitespace() || ".,!?;:".contains(c))
            .is_empty()
        {
            return true;
        }
    }
    for correction in possible_correction().find_iter(raw) {
        if correction.end() > stable_bytes {
            return true;
        }
        let stable_suffix = &raw[correction.end()..stable_bytes];
        if !has_stable_continuation(stable_suffix) {
            return true;
        }
        let clock_context = has_clock_correction_context(&raw[..correction.start()]);
        if correction_target_is_incomplete(&raw[..correction.start()], stable_suffix)
            || (clock_context
                && (standalone_clock_correction_is_incomplete(stable_suffix)
                    || compound_day_clock_target_is_incomplete(stable_suffix)))
        {
            return true;
        }
    }
    for correction in standalone_actually().find_iter(raw) {
        let prefix = raw[..correction.start()]
            .trim_end_matches(|c: char| c.is_whitespace() || ",;:.!?".contains(c));
        if !has_clock_correction_context(prefix) {
            continue;
        }
        if correction.end() > stable_bytes {
            return true;
        }
        if standalone_clock_correction_is_incomplete(&raw[correction.end()..stable_bytes]) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_only_while_a_destructive_phrase_is_unstable() {
        let stable = "The technician said scratch";
        assert!(hold_edit_preview(
            "The technician said scratch that",
            stable.len()
        ));
        let tail = "Keep this. Delete that. Scratch that.";
        assert!(hold_edit_preview(tail, tail.len()));
        assert!(hold_edit_preview(&format!("{tail} New"), tail.len()));
        let resolved = format!("{tail} New text.");
        assert!(!hold_edit_preview(&resolved, resolved.len()));
        assert!(!hold_edit_preview("Hello world", 0));
        assert!(hold_edit_preview(
            "Été. Replace été with hiver",
            "Été.".len()
        ));
    }

    #[test]
    fn hold_provisional_no_i_mean_until_a_target_is_stable() {
        let provisional = "Meet on Tuesday. No, I mean";
        assert!(hold_edit_preview(provisional, provisional.len()));
        let later_target = format!("{provisional} Wednesday.");
        assert!(hold_edit_preview(&later_target, provisional.len()));
        assert!(!hold_edit_preview(&later_target, later_target.len()));

        let currency = "It costs 15. No. I mean$50.";
        let prefix = "It costs 15. No. I mean".len();
        assert!(hold_edit_preview(currency, prefix));
        assert!(!hold_edit_preview(currency, currency.len()));

        let continuation = "No, I mean. Maybe tomorrow.";
        assert!(!hold_edit_preview(continuation, continuation.len()));
        let quoted = "The words ‘No, I mean’ are literal.";
        assert!(!hold_edit_preview(quoted, quoted.len()));
        let punctuation_only = "No, I mean...";
        assert!(hold_edit_preview(punctuation_only, punctuation_only.len()));
    }

    #[test]
    fn holds_provisional_sorry_and_make_that_corrections() {
        for provisional in [
            "Meet on Tuesday. Sorry, I mean",
            "It costs $20, make that",
            "It costs$20. Actually make that",
        ] {
            assert!(
                hold_edit_preview(provisional, provisional.len()),
                "{provisional:?}"
            );
        }
        let finalized = "Meet on Tuesday. Sorry, I mean Wednesday.";
        assert!(!hold_edit_preview(finalized, finalized.len()));
        let finalized_currency = "It costs$20. Make that$30.";
        assert!(!hold_edit_preview(
            finalized_currency,
            finalized_currency.len()
        ));
        let prose = "Please make that sauce for dinner.";
        assert!(!hold_edit_preview(prose, prose.len()));
    }

    #[test]
    fn holds_partial_multi_token_time_and_date_targets() {
        for provisional in [
            "Meet at 3 PM, no, I mean 4",
            "Meet at 3:30 p.m., actually make that 4:15",
            "Meet at 10:30 AM, no, I mean 10:45",
            "Meet at 1030 a.m., no, I mean 1045",
            "Book it for 2 pm. Make that 2",
            "Book it for 2 pm. Make that 2 30",
            "Move it to March 12, no, I mean April",
            "Move it to March 12th, no, I mean April 1",
            "Move it to the 12th of March. No, I mean the 15th",
            "Move it to the 12th of March. No, I mean the 15th of",
        ] {
            assert!(
                hold_edit_preview(provisional, provisional.len()),
                "{provisional:?}"
            );
        }

        for finalized in [
            "Meet at 3 PM, no, I mean 4 PM.",
            "Meet at 3:30 p.m., actually make that 4:15 p.m.",
            "Meet at 10:30 AM, no, I mean 10:45 AM.",
            "Meet at 1030 a.m., no, I mean 1045 a.m.",
            "Book it for 2 pm. Make that 2 30 p.m.",
            "Move it to March 12, no, I mean April 15.",
            "Move it to March 12th, no, I mean April 15th.",
            "Move it to the 12th of March. No, I mean the 15th of April.",
        ] {
            assert!(
                !hold_edit_preview(finalized, finalized.len()),
                "{finalized:?}"
            );
        }

        let partial = "Meet at 3 PM, no, I mean 4 PM.";
        let stable_before_meridiem = partial.find(" PM.").unwrap();
        assert!(hold_edit_preview(partial, stable_before_meridiem));
        let date = "Move it to March 12, no, I mean April 15.";
        let stable_before_day = date.find(" 15.").unwrap();
        assert!(hold_edit_preview(date, stable_before_day));
    }

    #[test]
    fn holds_partial_clock_inside_weekday_correction_target() {
        for provisional in [
            "Meet on Monday at 3 PM, actually make that Wednesday at four",
            "Meet on Monday at 3 PM, actually make that Wednesday at 4:15",
            "Meet Monday at 3 PM, make that Wednesday",
            "Meet Monday at 3 PM, make that Wednesday at",
            "Meet Monday at 3 PM, I mean Wednesday",
            "Meet Monday at 3 PM, I mean Wednesday at",
        ] {
            assert!(
                hold_edit_preview(provisional, provisional.len()),
                "{provisional:?}"
            );
        }

        let finalized = "Meet on Monday at 3 PM, actually make that Wednesday at four PM.";
        assert!(!hold_edit_preview(finalized, finalized.len()));
        let unrelated = "Meet Monday, make that Wednesday.";
        assert!(!hold_edit_preview(unrelated, unrelated.len()));
        let complete_day = "Meet Monday at 3 PM, make that Wednesday at four PM.";
        assert!(!hold_edit_preview(complete_day, complete_day.len()));
    }

    #[test]
    fn holds_standalone_actually_only_for_clock_revisions() {
        for provisional in [
            "Meet at 3 30 p.m. Actually 415 pm.",
            "Call me by two thirty PM actually three fifteen PM",
        ] {
            let target_start = provisional.to_lowercase().rfind("actually").unwrap();
            let target = provisional[target_start..].find(' ').unwrap() + target_start + 1;
            assert!(hold_edit_preview(provisional, target), "{provisional:?}");
            assert!(
                !hold_edit_preview(provisional, provisional.len()),
                "{provisional:?}"
            );
        }
        let partial = "Call me by two thirty PM actually three fifteen PM";
        let before_meridiem = partial.rfind(" PM").unwrap();
        assert!(hold_edit_preview(partial, before_meridiem));
        let prose = "Meet at 3 PM actually, bring notes";
        assert!(!hold_edit_preview(prose, prose.len()));
        assert!(!hold_edit_preview("Actually bring notes", 20));
        assert!(!hold_edit_preview("Actually, bring notes", 0));
        let incomplete = "Meet until 10:30 a.m. Actually five";
        assert!(hold_edit_preview(incomplete, incomplete.len()));
        let numeric_incomplete = "Meet around 3 PM actually 4";
        assert!(hold_edit_preview(
            numeric_incomplete,
            numeric_incomplete.len()
        ));
        for partial in [
            "Call me by 8.05 a.m. actually 8.05 P",
            "Call me by eight oh five AM actually four forty-fi",
            "Call me by eight AM actually eight oh",
        ] {
            assert!(hold_edit_preview(partial, partial.len()), "{partial:?}");
        }
        assert!(hold_edit_preview(
            "Call by two thirty PM, no I mean three fifteen",
            "Call by two thirty PM, no I mean three fifteen".len()
        ));
        assert!(hold_edit_preview(
            "Meet at 3 PM actually, nine",
            "Meet at 3 PM actually, nine".len()
        ));
        assert!(hold_edit_preview(
            "Meet at 3 PM actually, make that nine",
            "Meet at 3 PM actually, make that nine".len()
        ));
        let unicode = "Été, call me by two PM actually three";
        assert!(hold_edit_preview(unicode, unicode.len()));
        assert!(hold_edit_preview(unicode, 1));
    }

    #[test]
    fn schedule_time_corrections_hold_partial_clocks_and_release_completed_text() {
        for provisional in [
            "Schedule a meeting for 3:30 PM actually 4:15 PM",
            "Book a call for 8 AM actually 9:30 AM",
            "Schedule a meeting with Alex Chen for 10 AM actually 11 AM",
            "Move our meeting to 2 PM actually 3 PM",
            "Set my alarm for 6 AM actually 7 AM",
        ] {
            let partial = provisional
                .rfind(" PM")
                .or_else(|| provisional.rfind(" AM"))
                .unwrap();
            assert!(hold_edit_preview(provisional, partial), "{provisional:?}");
            assert!(
                !hold_edit_preview(provisional, provisional.len()),
                "{provisional:?}"
            );
        }

        let trailing_prose = "Schedule a meeting for 3 PM actually 4 PM tomorrow.";
        assert!(!hold_edit_preview(trailing_prose, trailing_prose.len()));
        let trailing_clause = "Schedule a meeting for 3 PM actually 4 PM, and send the invite.";
        assert!(!hold_edit_preview(trailing_clause, trailing_clause.len()));

        // A matching word after a sentence boundary is not a scheduling cue.
        let boundary = "I waited for 3 PM. Actually 4";
        assert!(!hold_edit_preview(boundary, boundary.len()));
    }

    #[test]
    fn holds_provisional_change_last_word_command() {
        for provisional in ["Change last word to", "Change the last word to"] {
            assert!(hold_edit_preview(provisional, provisional.len()));
            let finalized = format!("{provisional} spelled Sara.");
            assert!(!hold_edit_preview(&finalized, finalized.len()));
        }
    }

    #[test]
    fn holds_only_standalone_snippet_invocations_until_stop() {
        for invocation in [
            "insert snippet",
            "Insert snippet signature",
            "insert snippet signature end",
            "insert snippet signature end snippet",
            "insert snippet email signature",
            "insert snippet email signature finish snippet",
        ] {
            assert!(
                hold_edit_preview(invocation, invocation.len()),
                "{invocation:?}"
            );
        }
        for prose in [
            "Please insert snippet signature in the document",
            "I heard insert snippet signature finish snippet yesterday",
            "insert snippet email signature and snippet",
        ] {
            assert!(!hold_edit_preview(prose, prose.len()), "{prose:?}");
        }
    }
}
