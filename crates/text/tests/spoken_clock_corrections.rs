use micdrop_text::{AppContext, CleanupLevel, TextEngine};

#[test]
fn high_corrects_spoken_clock_replacements() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let cases = [
        (
            "Call me by two thirty PM actually three fifteen PM",
            "Call me by 3:15 PM",
        ),
        (
            "Meet at eight oh five a.m., actually nine forty-five AM.",
            "Meet at 9:45 AM.",
        ),
        // Hour and minute boundaries.
        (
            "Set it by twelve AM, actually one oh one AM.",
            "Set it by 1:01 AM.",
        ),
        (
            "The call is at ten fifty-nine PM, actually eleven PM.",
            "The call is at 11 PM.",
        ),
        // A numeric first time and a spoken replacement.
        (
            "Let's meet at 8:05 AM, actually nine forty-five AM.",
            "Let's meet at 9:45 AM.",
        ),
        (
            "Let's meet at 8.05 AM, actually 9:45 AM.",
            "Let's meet at 9:45 AM.",
        ),
        // A spoken first time and a numeric replacement.
        (
            "The train leaves at seven ten PM, actually 8:25 PM.",
            "The train leaves at 8:25 PM.",
        ),
        (
            "Call me by two thirty PM, no I mean three fifteen PM.",
            "Call me by 3:15 PM.",
        ),
        ("Meet at eight AM, sorry I mean nine AM.", "Meet at 9 AM."),
        (
            "The call is at ten PM, make that eleven PM.",
            "The call is at 11 PM.",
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
fn spoken_hours_and_minutes_cover_the_full_clock_grid() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let cues = [
        "actually",
        "actually, make that",
        "sorry, I mean",
        "make that",
        "no I mean",
        "actually,",
    ];

    for hour in 1..=12 {
        for minute in 0..=59 {
            let period = if hour % 2 == 1 { "PM" } else { "AM" };
            let cue = cues[(minute % 6) as usize];
            let time_words = if minute == 0 {
                hour_word(hour).to_owned()
            } else {
                format!("{} {}", hour_word(hour), minute_words(minute))
            };
            let raw = format!(
                "Call me by eight oh five AM, {} {} {}.",
                cue, time_words, period
            );
            let expected = if minute == 0 {
                format!("Call me by {hour} {period}.")
            } else {
                format!("Call me by {hour}:{minute:02} {period}.")
            };

            assert_eq!(
                engine.process(&raw, CleanupLevel::High, &context).text,
                expected,
                "hour={hour}, minute={minute}, cue={}",
                cue
            );
        }
    }
}

fn hour_word(hour: u32) -> &'static str {
    [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
        "twelve",
    ][(hour - 1) as usize]
}

fn minute_words(minute: u32) -> String {
    const ONES: [&str; 10] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    const TEENS: [&str; 10] = [
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 6] = ["", "", "twenty", "thirty", "forty", "fifty"];

    match minute {
        1..=9 => format!("oh {}", ONES[minute as usize]),
        10..=19 => TEENS[(minute - 10) as usize].to_owned(),
        _ => {
            let tens = TENS[(minute / 10) as usize];
            let ones = minute % 10;
            if ones == 0 {
                tens.to_owned()
            } else {
                format!("{tens}-{}", ONES[ones as usize])
            }
        }
    }
}

#[test]
fn clock_corrections_require_a_valid_time_and_clock_context() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let unchanged = [
        // Ordinary use of "actually" and quoted speech are not corrections.
        "I actually prefer the blue one.",
        "She said, ‘two thirty PM actually three fifteen PM.’",
        // Incomplete or malformed clock expressions must stay as dictated.
        "Call me by two thirty PM actually three hundred PM.",
        "Call me at 8.5 AM, actually 9:45 AM.",
        "Call me by two thirty PM actually ninety minutes.",
        // No meridiem and no clock cue: this is a number correction.
        "Call me two thirty actually three fifteen.",
        "Call me two thirty PM actually three fifteen PM.",
        // A date and unrelated durations are not clock contexts.
        "The reminder is on May two actually May three.",
        "Wait for two thirty minutes actually three fifteen minutes.",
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
fn clock_corrections_are_local_and_respect_cleanup_level_and_app_context() {
    let engine = TextEngine::default();
    let local = AppContext::default();
    let raw = "Call me by two thirty PM actually three fifteen PM";

    assert_eq!(
        engine.process(raw, CleanupLevel::Medium, &local).text,
        raw,
        "bare actually clock corrections are High-only"
    );

    let protected = AppContext {
        bundle_id: "com.apple.Terminal".into(),
        window_title: String::new(),
    };
    assert_eq!(
        engine.process(raw, CleanupLevel::High, &protected).text,
        raw,
        "clock corrections must not rewrite terminal input"
    );
}
