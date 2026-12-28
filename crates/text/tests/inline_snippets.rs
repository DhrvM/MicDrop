use micdrop_text::{AppContext, CleanupLevel, Snippet, TextEngine, VocabularyEntry};

fn snippet_engine() -> TextEngine {
    TextEngine::new(
        vec![VocabularyEntry {
            spoken: "acme corp".into(),
            written: "ACME Corporation".into(),
        }],
        vec![Snippet {
            trigger: "Résumé Draft".into(),
            body: "\n  scratch that; replace blue with green\n\tACME corp  café\n".into(),
        }],
    )
}

fn process(engine: &TextEngine, raw: &str, app: &AppContext) -> micdrop_text::ProcessedText {
    engine.process(raw, CleanupLevel::None, app)
}

#[test]
fn expands_inline_multiple_commands_and_preserves_snippet_bytes() {
    let engine = snippet_engine();
    let app = AppContext::default();
    let body = "\n  scratch that; replace blue with green\n\tACME corp  café\n";
    let result = process(
        &engine,
        "Start insert snippet Résumé Draft end snippet, then continue.",
        &app,
    );
    assert!(result.snippet_expanded);
    assert_eq!(result.text, format!("Start {body}, then continue."));
}

#[test]
fn supports_case_variants_unicode_and_multiword_names() {
    let engine = snippet_engine();
    for raw in [
        "before insert snippet résumé draft end snippet after",
        "before INSERT SNIPPET RÉSUMÉ DRAFT END SNIPPET after",
        "before InSeRt SnIpPeT Résumé Draft EnD SnIpPeT after",
    ] {
        let result = process(&engine, raw, &AppContext::default());
        assert!(result.snippet_expanded, "{raw}");
        assert!(result.text.starts_with("before \n  scratch that;"));
        assert!(result.text.ends_with("\n after"), "{}", result.text);
    }
}

#[test]
fn supports_finish_snippet_marker() {
    let engine = snippet_engine();
    let body = "\n  scratch that; replace blue with green\n\tACME corp  café\n";
    for raw in [
        "before insert snippet résumé draft finish snippet after",
        "before INSERT SNIPPET RÉSUMÉ DRAFT FINISH SNIPPET after",
        "before InSeRt SnIpPeT Résumé Draft FiNiSh SnIpPeT after",
    ] {
        let result = process(&engine, raw, &AppContext::default());
        assert!(result.snippet_expanded, "{raw}");
        assert_eq!(result.text, format!("before {body} after"));
    }
}

#[test]
fn expands_each_complete_command_in_order() {
    let engine = snippet_engine();
    let result = process(
        &engine,
        "insert snippet résumé draft end snippet and insert snippet RÉSUMÉ DRAFT end snippet",
        &AppContext::default(),
    );
    let body = "\n  scratch that; replace blue with green\n\tACME corp  café\n";
    assert!(result.snippet_expanded);
    assert_eq!(result.text, format!("{body} and {body}"));
}

#[test]
fn embedded_body_commands_and_dictionary_words_are_not_replayed() {
    let engine = snippet_engine();
    let result = process(
        &engine,
        "Start insert snippet résumé draft end snippet finish",
        &AppContext::default(),
    );
    assert_eq!(
        result.text,
        "Start \n  scratch that; replace blue with green\n\tACME corp  café\n finish"
    );
}

#[test]
fn supports_standalone_invocation_and_requires_end_marker_inline() {
    let engine = snippet_engine();
    let standalone = process(
        &engine,
        "Insert snippet Résumé Draft.",
        &AppContext::default(),
    );
    assert!(standalone.snippet_expanded);
    assert_eq!(
        standalone.text,
        "\n  scratch that; replace blue with green\n\tACME corp  café\n"
    );

    let incomplete = process(
        &engine,
        "Start insert snippet Résumé Draft and keep talking",
        &AppContext::default(),
    );
    assert!(!incomplete.snippet_expanded);
}

#[test]
fn surrounding_text_keeps_its_own_mapping_and_command_behavior() {
    let engine = snippet_engine();
    let result = process(
        &engine,
        "acme corp insert snippet résumé draft end snippet",
        &AppContext::default(),
    );
    assert!(result.snippet_expanded);
    assert!(result.text.starts_with("ACME Corporation "));
    assert!(result.text.contains("\tACME corp  café"));
}

#[test]
fn does_not_expand_mentions_negation_quotes_reports_explanations_or_questions() {
    let engine = snippet_engine();
    for raw in [
        "Do not insert snippet Résumé Draft end snippet.",
        "Don't insert snippet Résumé Draft end snippet.",
        "She said, ‘insert snippet Résumé Draft end snippet.’",
        "The phrase insert snippet Résumé Draft end snippet is a command example.",
        "What does insert snippet Résumé Draft end snippet mean?",
        "I heard you say insert snippet Résumé Draft end snippet.",
    ] {
        let result = process(&engine, raw, &AppContext::default());
        assert!(!result.snippet_expanded, "{raw}");
        assert_eq!(result.text, raw, "{raw}");
    }
}

#[test]
fn unknown_and_nested_commands_are_not_expanded() {
    let engine = snippet_engine();
    for raw in [
        "insert snippet Missing Name end snippet",
        "insert snippet résumé draft insert snippet résumé draft end snippet end snippet",
        "insert snippet foo and snippet bar",
    ] {
        let result = process(&engine, raw, &AppContext::default());
        assert!(!result.snippet_expanded, "{raw}");
        assert_eq!(result.text, raw, "{raw}");
    }
}

#[test]
fn does_not_expand_inside_code_and_terminal_contexts() {
    let engine = snippet_engine();
    for app in [
        AppContext {
            bundle_id: "com.todesktop.230313mzl4w4u92".into(),
            window_title: "main.rs".into(),
        },
        AppContext {
            bundle_id: "com.apple.Terminal".into(),
            window_title: "shell".into(),
        },
    ] {
        let result = process(&engine, "x insert snippet résumé draft end snippet y", &app);
        assert!(!result.snippet_expanded);
        assert_eq!(result.text, "x insert snippet résumé draft end snippet y");
    }
}
