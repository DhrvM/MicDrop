use micdrop_text::{AppContext, CleanupLevel, TextEngine};

#[test]
fn high_corrects_compound_weekday_and_time_replacements() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let cases = [
        (
            "Let's meet on Monday at three PM, actually make that Wednesday at four PM.",
            "Let's meet on Wednesday at 4 PM.",
        ),
        (
            "Let's meet on Monday at 3:30 PM, make that Wednesday at 4:15 PM.",
            "Let's meet on Wednesday at 4:15 PM.",
        ),
        (
            "Book it for Saturday at 2.30 pm. Make that Sunday at 5.15 pm tomorrow.",
            "Book it for Sunday at 5:15 PM tomorrow.",
        ),
        (
            "They said, ‘Book it for Saturday at 2.30 pm. Make that Sunday at 5.15 pm tomorrow.’ Now book it for Saturday at 2.30 pm, make that Sunday at 5.15 pm tomorrow.",
            "They said, ‘Book it for Saturday at 2.30 pm. Make that Sunday at 5.15 pm tomorrow.’ Now book it for Sunday at 5:15 PM tomorrow.",
        ),
        (
            "Schedule the meeting for Friday at 11 a.m. Sorry, I mean Tuesday at 9 a.m.",
            "Schedule the meeting for Tuesday at 9 AM.",
        ),
        (
            "Meet Tuesday at two thirty PM, I mean Thursday at three forty-five PM.",
            "Meet Thursday at 3:45 PM.",
        ),
        (
            "Text me Monday at 3 PM, make that Tuesday at 4 PM.",
            "Text me Tuesday at 4 PM.",
        ),
        (
            "Meet Monday at 8 AM. Actually, make that Wednesday at 9 AM.",
            "Meet Wednesday at 9 AM.",
        ),
        (
            "Meet Monday at 8 AM, actually make that Wednesday at 9 AM, please.",
            "Meet Wednesday at 9 AM, please.",
        ),
        (
            "Let's meet Monday morning, actually make that Wednesday afternoon.",
            "Let's meet Wednesday afternoon.",
        ),
        (
            "Meet Monday at three PM, make that Wednesday at four PM, then send the invite.",
            "Meet Wednesday at 4 PM, then send the invite.",
        ),
        (
            "Let's meet Monday at three PM, actually make that Wednesday at four PM tomorrow.",
            "Let's meet Wednesday at 4 PM tomorrow.",
        ),
        (
            "Let's meet Monday at three PM, actually make that Wednesday at four PM, and Friday at five PM.",
            "Let's meet Wednesday at 4 PM, and Friday at five PM.",
        ),
        (
            "Let's meet Monday at three PM, actually make that Wednesday at four PM, please reschedule Tuesday at six PM.",
            "Let's meet Wednesday at 4 PM, please reschedule Tuesday at six PM.",
        ),
        (
            "Let's meet Monday at three PM, actually make that Wednesday at four PM, no, I mean Friday at five PM.",
            "Let's meet Friday at 5 PM.",
        ),
        (
            "Let's meet next Monday at 3 PM, make that Wednesday at 4 PM.",
            "Let's meet next Wednesday at 4 PM.",
        ),
        (
            "Let's meet next Monday at 3 PM, make that this Friday at 5 PM.",
            "Let's meet this Friday at 5 PM.",
        ),
        (
            "Let's meet this Monday at 3 PM, make that next Friday at 5 PM.",
            "Let's meet next Friday at 5 PM.",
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
fn compound_schedule_corrections_are_high_only_and_respect_boundaries() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let raw = "Let's meet on Monday at three PM, actually make that Wednesday at four PM.";
    assert_eq!(
        engine.process(raw, CleanupLevel::Medium, &context).text,
        raw,
        "compound schedule corrections are High-only"
    );

    let terminal = AppContext {
        bundle_id: "com.apple.Terminal".into(),
        window_title: String::new(),
    };
    assert_eq!(
        engine.process(raw, CleanupLevel::High, &terminal).text,
        raw,
        "compound corrections must not rewrite terminal input"
    );
}

#[test]
fn compound_schedule_corrections_preserve_code_and_literal_text() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let unchanged = [
        "Run `Meet Monday at 3 PM, actually make that Wednesday at 4 PM` as the example.",
        "The command is `meet --day Monday --time 3PM, make that Wednesday 4PM`.",
        "The phrase Meet Monday at three PM, actually make that Wednesday at four PM appears in the transcript.",
        "She said, ‘Let's meet on Monday at three PM, actually make that Wednesday at four PM.’",
        "Use 'Monday at 3 PM, make that Wednesday at 4 PM' in the config string.",
        "Meet Monday at 3 PM, actually make that Wednesday at 4 PM?",
        "Do not book Monday at 3 PM, make that Tuesday at 4 PM.",
        "Never replace Monday at 3 PM, make that Tuesday at 4 PM.",
        "The URL is https://example.com/Monday-at-3-PM-actually-make-that-Wednesday-at-4-PM.",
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
fn compound_schedule_corrections_reject_invalid_or_ambiguous_controls() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let unchanged = [
        "Let's meet on Monday at three PM, actually make that Wednesday at thirteen PM.",
        "Let's meet on Monday at 3:75 PM, actually make that Wednesday at 4 PM.",
        "Let's meet on Monday at three PM, actually make that Wednesday at four.",
        "Let's meet on Monday at three PM, actually make that Wednesday.",
        "Let's meet on Monday morning, make that Wednesday.",
    ];

    for raw in unchanged {
        assert_eq!(
            engine.process(raw, CleanupLevel::High, &context).text,
            raw,
            "{raw}"
        );
    }
}
