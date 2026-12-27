use micdrop_text::{extract_corrections, AppContext, CleanupLevel, TextEngine};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
struct Case {
    id: String,
    bundle_id: String,
    raw: String,
    expected: String,
}

#[test]
fn command_safety() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../../../evals/english/safety.json")).unwrap();
    let engine = TextEngine::default();
    let mut ids = HashSet::new();
    assert!(!cases.is_empty());
    for case in cases {
        assert!(ids.insert(case.id.clone()), "duplicate {}", case.id);
        let app = AppContext {
            bundle_id: case.bundle_id,
            window_title: String::new(),
        };
        let output = engine.process(&case.raw, CleanupLevel::Medium, &app);
        assert_eq!(output.text, case.expected, "{}", case.id);
        if case.expected == case.raw {
            assert!(extract_corrections(&case.raw).is_empty(), "{}", case.id);
        }
    }
}

#[test]
fn segment_punctuation_and_protected_targets() {
    let app = AppContext {
        bundle_id: "com.apple.TextEdit".into(),
        window_title: String::new(),
    };
    let engine = TextEngine::default();
    for raw in [
        "The error says. Scratch that when the token expires.",
        "Blue. Say “blue”. Replace blue with green.",
        "Keep the phrase “blue”. Scratch that.",
    ] {
        assert_eq!(engine.process(raw, CleanupLevel::Medium, &app).text, raw);
        assert!(extract_corrections(raw).is_empty());
    }
    for (raw, expected) in [
        (
            "Do that. Scratch that. Finish the report.",
            "Finish the report.",
        ),
        ("Keep this, delete that, scratch that.", "Keep this."),
        (
            "Start numbered list one next point two end list.",
            "1. one\n2. two\n",
        ),
    ] {
        assert_eq!(
            engine.process(raw, CleanupLevel::Medium, &app).text,
            expected
        );
    }
}
