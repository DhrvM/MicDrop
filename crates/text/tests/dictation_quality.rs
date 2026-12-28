use micdrop_text::{AppContext, CleanupLevel, TextEngine};

#[test]
fn everyday_prose_formats_in_default_and_high_cleanup() {
    let engine = TextEngine::default();
    for level in [CleanupLevel::Medium, CleanupLevel::High] {
        for (raw,expected) in [
            ("The price is ₹150000.", "The price is ₹1,50,000."),
            ("The growth is twenty-five percent.", "The growth is 25%."),
            ("My number is 4155550123.", "My number is 415-555-0123."),
            ("Let's meet Monday, actually Wednesday at 3 PM.","Let's meet Wednesday at 3 PM."),
            ("Email A L E X one two at E X A M P L E dot com.", "Email alex12@example.com."),
            ("Let's meet Monday, actually Wednesday","Let's meet Wednesday"),
            ("Let’s meet on Monday. Actually, Wednesday.","Let’s meet on Wednesday."),
            ("Schedule the meeting for Friday, actually Monday.","Schedule the meeting for Monday."),
            ("Send an email to Alex.Smith@EXAMPLE.COM.","Send an email to alex.smith@example.com."),
            ("Email A L E X at E X A M P L E dot C O M.","Email alex@example.com."),
            ("Visit HTTPS colon slash slash Example dot COM slash MyPath","Visit https://example.com/MyPath"),
            ("Visit W W W dot Example dot COM.","Visit www.example.com."),
            ("The budget is one lakh fifty thousand rupees.","The budget is ₹1,50,000."),
            ("We raised two point five million dollars, up twenty five percent.","We raised $2.5 million, up 25%."),
            ("We raised 2.5 million dollars.","We raised $2.5 million."),
            ("The fee is twelve point five percent.","The fee is 12.5%."),
            ("Call me at four one five five five five zero one two three.","Call me at 415-555-0123."),
            ("My phone number is plus nine one nine eight seven six five four three two one zero.","My phone number is +91 98765 43210."),
        ]{
            let actual=engine.process(raw,level,&AppContext::default()).text;
            assert_eq!(actual,expected,"{raw} {level:?}");
            assert_eq!(engine.process(&actual,level,&AppContext::default()).text,actual);
        }
    }
}

#[test]
fn rejects_ambiguous_changes_and_protects_literals() {
    let engine = TextEngine::default();
    for raw in [
        "Did we meet Monday, actually Wednesday?",
        "He said let's meet Monday, actually Wednesday.",
        "Let's meet Monday, actually Wednesday or Friday.",
        "Say \"Email Alex@Example.com\" aloud.",
        "Say \"twenty percent\" aloud.",
        "The account number is 1234567890.",
    ] {
        assert_eq!(
            engine
                .process(raw, CleanupLevel::Medium, &AppContext::default())
                .text,
            raw
        );
    }
    for raw in [
        "Let's meet Monday, actually Wednesday",
        "My phone number is 4155550123.",
        "Email Alex@Example.com.",
        "Pay one lakh rupees.",
    ] {
        for bundle in ["com.apple.Terminal", "com.microsoft.VSCode"] {
            let context = AppContext {
                bundle_id: bundle.into(),
                ..Default::default()
            };
            assert_eq!(engine.process(raw, CleanupLevel::High, &context).text, raw);
        }
        for level in [CleanupLevel::None, CleanupLevel::Light] {
            assert_eq!(engine.process(raw, level, &AppContext::default()).text, raw);
        }
    }
}

#[test]
fn narrative_keeps_words_removes_hesitations_and_starts_a_new_paragraph() {
    let raw="We have, um, finished reviewing the first version of the proposal and the team is ready to start working on the changes we discussed together last week . However, we should, uh, wait until the updated budget is ready before we make a final decision";
    let expected="We have finished reviewing the first version of the proposal and the team is ready to start working on the changes we discussed together last week.\n\nHowever, we should wait until the updated budget is ready before we make a final decision.";
    assert_eq!(
        TextEngine::default()
            .process(raw, CleanupLevel::Medium, &AppContext::default())
            .text,
        expected
    );
}
