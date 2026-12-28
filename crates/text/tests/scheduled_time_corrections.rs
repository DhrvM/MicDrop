use micdrop_text::{AppContext, CleanupLevel, TextEngine};

#[test]
fn high_corrects_explicit_scheduled_time_replacements() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let cases = [
        (
            "Schedule a meeting for three thirty PM, actually four fifteen PM.",
            "Schedule a meeting for 4:15 PM.",
        ),
        (
            "Book it for eight oh five AM, actually nine forty-five AM.",
            "Book it for 9:45 AM.",
        ),
        (
            "Reschedule our call for ten fifty-nine PM, actually eleven PM.",
            "Reschedule our call for 11 PM.",
        ),
        (
            "Set an alarm for twelve AM, actually one oh one AM.",
            "Set an alarm for 1:01 AM.",
        ),
        (
            "Move the appointment to seven ten PM, actually 8:25 PM.",
            "Move the appointment to 8:25 PM.",
        ),
        (
            "Let's schedule a meeting for 8:05 AM, actually nine forty-five AM.",
            "Let's schedule a meeting for 9:45 AM.",
        ),
        (
            "Schedule a call with Sam for two thirty PM, actually three fifteen PM.",
            "Schedule a call with Sam for 3:15 PM.",
        ),
        (
            "Schedule a meeting with Alex Chen for three thirty PM, actually four fifteen PM.",
            "Schedule a meeting with Alex Chen for 4:15 PM.",
        ),
        (
            "Set my alarm for three thirty PM, actually four fifteen PM.",
            "Set my alarm for 4:15 PM.",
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
            "Remind me at ten PM, actually eleven PM.",
            "Remind me at 11 PM.",
        ),
        // Case and punctuation variants retain the casing of ordinary text while
        // standardizing the clock.
        (
            "schedule a meeting for 8.05 a.m., ACTUALLY 9:45 AM.",
            "schedule a meeting for 9:45 AM.",
        ),
        (
            "Book it for three thirty pm actually four fifteen pm",
            "Book it for 4:15 PM",
        ),
    ];

    for (raw, expected) in cases {
        assert_eq!(
            engine.process(raw, CleanupLevel::High, &context).text,
            expected,
            "{raw}"
        );
    }
}

#[test]
fn scheduled_time_replacements_are_high_only_and_stay_local() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let raw = "Schedule a meeting for three thirty PM, actually four fifteen PM.";

    assert_eq!(
        engine.process(raw, CleanupLevel::Medium, &context).text,
        raw,
        "bare actually schedule-time corrections are High-only"
    );
}

#[test]
fn non_scheduling_for_and_to_phrases_are_not_clock_corrections() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let unchanged = [
        "I waited for three thirty PM, actually four fifteen PM.",
        "The train is bound to three thirty PM, actually four fifteen PM.",
        "We have been talking for three thirty PM, actually four fifteen PM.",
        "Move the appointment to 7 PM, actually 8 AM tomorrow.",
        "Schedule a meeting for three thirty PM, actually four fifteen PM, and send the invite.",
    ];

    for raw in unchanged {
        assert_eq!(
            engine.process(raw, CleanupLevel::High, &context).text,
            raw,
            "{raw}"
        );
    }
}

#[test]
fn quoted_reported_questions_and_trailing_prose_are_not_overcorrected() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let unchanged = [
        "She said, ‘Schedule a meeting for three thirty PM, actually four fifteen PM.’",
        "He asked me to schedule a meeting for three thirty PM, actually four fifteen PM.",
        "Did you schedule a meeting for three thirty PM, actually four fifteen PM?",
        "Schedule a meeting for three thirty PM, actually four fifteen PM?",
    ];

    for raw in unchanged {
        assert_eq!(
            engine.process(raw, CleanupLevel::High, &context).text,
            raw,
            "{raw}"
        );
    }
}
