use micdrop_text::{AppContext, CleanupLevel, TextEngine};

#[test]
fn month_day_corrections_respect_calendar_boundaries_at_medium_and_high() {
    let engine = TextEngine::default();
    let context = AppContext::default();
    let months = [
        ("January", 31),
        ("February", 29),
        ("March", 31),
        ("April", 30),
        ("May", 31),
        ("June", 30),
        ("July", 31),
        ("August", 31),
        ("September", 30),
        ("October", 31),
        ("November", 30),
        ("December", 31),
    ];

    for level in [CleanupLevel::Medium, CleanupLevel::High] {
        for (month, last_day) in months {
            let next_day = last_day + 1;
            let cases = [
                (
                    format!("{month} {last_day}"),
                    Some(format!("Move it to {month} {last_day}.")),
                ),
                (format!("{month} {next_day}"), None),
                ("23 dollars".to_owned(), None),
                ("April 6".to_owned(), Some("Move it to April 6.".to_owned())),
                ("April 31".to_owned(), None),
                (
                    last_day.to_string(),
                    Some(format!("Move it to {month} {last_day}.")),
                ),
                (next_day.to_string(), None),
            ];

            for (target, corrected) in cases {
                let raw = format!("Move it to {month} 12, no, I mean {target}.");
                let expected = corrected.unwrap_or_else(|| raw.clone());
                assert_eq!(
                    engine.process(&raw, level, &context).text,
                    expected,
                    "{level:?}: {raw}"
                );
            }
        }
    }
}
