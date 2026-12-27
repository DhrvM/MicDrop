//! Exact-match fixture runner for MicDrop's local command transforms.
use micdrop_text::{AppContext, CleanupLevel, Snippet, TextEngine, VocabularyEntry};
use serde::Deserialize;
use std::error::Error;
use std::{collections::HashMap, fs, path::Path};

#[derive(Debug, Deserialize)]
struct Case {
    id: String,
    raw: String,
    expected: String,
    bundle_id: String,
    spoken: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 2 && args[0] == "--ordinary" {
        // The reader corpus contains no intentional commands. Any change
        // introduces an edit beyond the raw recognizer's own errors.
        let engine = TextEngine::default();
        let context = AppContext {
            bundle_id: "com.apple.TextEdit".into(),
            window_title: String::new(),
        };
        for (id, raw) in load_predictions(Path::new(&args[1]))? {
            let actual = engine.process(&raw, CleanupLevel::Medium, &context).text;
            println!(
                "{}",
                serde_json::json!({"id": id, "actual": actual, "passed": actual == raw})
            );
        }
        return Ok(());
    }
    if args.len() > 1 {
        return Err(
            "Usage: eval_commands [--safety | --report-only | PREDICTIONS.json | --ordinary PREDICTIONS.json]"
                .into(),
        );
    }
    let safety = args.first().is_some_and(|arg| arg == "--safety");
    let cases: Vec<Case> = serde_json::from_str(if safety {
        include_str!("../../../evals/english/safety.json")
    } else {
        include_str!("../../../evals/english/commands.json")
    })?;
    let report_only = safety || args.first().is_some_and(|arg| arg == "--report-only");
    let predictions: Option<HashMap<String, String>> = args
        .first()
        .filter(|_| !report_only)
        .map(|path| load_predictions(Path::new(path)))
        .transpose()?;

    let vocabulary = vec![VocabularyEntry {
        spoken: "kube config".into(),
        written: "kubeconfig".into(),
    }];
    let snippets = vec![Snippet {
        trigger: "incident update".into(),
        body: "Status: investigating\nOwner: on-call\nNext update: 15 minutes".into(),
    }];
    let engine = TextEngine::new(vocabulary, snippets);
    let mut failures = 0;

    for case in cases {
        let raw = if let Some(predictions) = &predictions {
            if case.spoken {
                predictions
                    .get(&case.id)
                    .ok_or_else(|| format!("Predictions file is missing spoken case {}", case.id))?
            } else {
                &case.raw
            }
        } else {
            &case.raw
        };
        let context = AppContext {
            bundle_id: case.bundle_id.clone(),
            window_title: String::new(),
        };
        let actual = engine.process(raw, CleanupLevel::Medium, &context).text;
        let passed = actual == case.expected;
        failures += usize::from(!passed);
        println!(
            "{}",
            serde_json::json!({
                "id": case.id,
                "actual": actual,
                "passed": passed,
            })
        );
    }

    if !report_only && predictions.is_none() && failures > 0 {
        return Err(format!("{failures} command fixture(s) failed").into());
    }
    Ok(())
}

fn load_predictions(path: &Path) -> Result<HashMap<String, String>, Box<dyn Error>> {
    let contents = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&contents)?)
}
