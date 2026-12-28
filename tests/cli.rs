//! End-to-end CLI tests. Every child process gets an isolated data directory and
//! no API credential. None of these commands reads Keychain or uses the network,
//! microphone, clipboard, Accessibility, or a real acoustic model.
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("micdrop-cli-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_micdrop"))
            .args(args)
            .env("MICDROP_DATA_DIR", self.root.join("data"))
            .env("MICDROP_SKIP_DOTENV", "1")
            // A legacy key must not activate any outbound cleanup path.
            .env("OPENAI_API_KEY", "sk-test-legacy-credential")
            .output()
            .expect("run the built MicDrop CLI")
    }

    fn success(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "CLI {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).expect("UTF-8 CLI output")
    }

    fn json(&self, args: &[&str]) -> serde_json::Value {
        serde_json::from_str(&self.success(args)).expect("valid JSON on stdout")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn config_commands_initialize_an_isolated_private_configuration() {
    let sandbox = Sandbox::new();
    let expected_path = sandbox.root.join("data/config.toml");
    assert_eq!(
        sandbox.success(&["config", "path"]).trim(),
        expected_path.to_str().unwrap()
    );
    sandbox.success(&["config", "init"]);
    let saved = fs::read_to_string(&expected_path).unwrap();
    let shown = sandbox.success(&["config", "show"]);
    assert_eq!(saved.trim(), shown.trim());
    let parsed: toml::Value = toml::from_str(&saved).unwrap();
    assert_eq!(parsed["cleanup"].as_str(), Some("medium"));
    assert!(parsed["model_dir"]
        .as_str()
        .unwrap()
        .starts_with(sandbox.root.to_str().unwrap()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(expected_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let duplicate = sandbox.run(&["config", "init"]);
    assert!(!duplicate.status.success());
    assert!(String::from_utf8_lossy(&duplicate.stderr).contains("already exists"));
}

#[test]
fn global_cleanup_flags_work_on_either_side_of_the_text_subcommand() {
    let sandbox = Sandbox::new();
    assert_eq!(
        sandbox.success(&["--cleanup", "none", "text", "um I like plum and hummus"]),
        "um I like plum and hummus\n"
    );
    assert_eq!(
        sandbox.success(&["text", "um I like plum and hummus", "--cleanup", "light"]),
        "I like plum and hummus\n"
    );
    for cleanup in ["medium", "high"] {
        assert_eq!(
            sandbox.success(&["text", "uh I like it", "--cleanup", cleanup]),
            "I like it\n"
        );
    }
    assert_eq!(
        sandbox
            .run(&["text", "hello", "--cleanup", "extreme"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn legacy_remote_flag_and_api_key_environment_still_run_local_text_cleanup() {
    let sandbox = Sandbox::new();
    assert_eq!(
        sandbox.success(&["text", "um I like plum and hummus", "--remote"]),
        "I like plum and hummus\n"
    );
}

#[test]
fn vocabulary_survives_process_boundaries_and_respects_word_boundaries() {
    let sandbox = Sandbox::new();
    sandbox.success(&["dictionary", "add", "n cube", "NCube"]);
    assert_eq!(
        sandbox.json(&["dictionary", "list"]),
        serde_json::json!([{"spoken":"n cube","written":"NCube"}])
    );
    assert_eq!(
        sandbox.success(&["text", "n cube and n cubes", "--cleanup", "none"]),
        "NCube and n cubes\n"
    );
    assert!(sandbox
        .success(&["dictionary", "remove", "N CUBE"])
        .contains("true"));
    assert_eq!(sandbox.json(&["dictionary", "list"]), serde_json::json!([]));
    assert_eq!(
        sandbox.success(&["text", "n cube", "--cleanup", "none"]),
        "n cube\n"
    );
}

#[test]
fn explicit_learning_accumulates_across_cli_invocations() {
    let sandbox = Sandbox::new();
    for _ in 0..2 {
        assert!(sandbox
            .success(&["dictionary", "learn", "n cube", "NCube"])
            .contains("false"));
    }
    assert_eq!(sandbox.json(&["dictionary", "list"]), serde_json::json!([]));
    assert!(sandbox
        .success(&["dictionary", "learn", "n cube", "NCube"])
        .contains("true"));
    assert_eq!(
        sandbox.success(&["text", "n cube", "--cleanup", "none"]),
        "NCube\n"
    );
}

#[test]
fn imported_snippets_keep_literal_code_and_expand_only_by_exact_invocation() {
    let sandbox = Sandbox::new();
    let body = "\nfn main() {\n\t// scratch that, um\n}\n";
    let source = sandbox.root.join("code.txt");
    fs::write(&source, body).unwrap();
    sandbox.success(&["snippet", "import", "example", source.to_str().unwrap()]);
    assert_eq!(sandbox.json(&["snippet", "list"])[0]["body"], body);
    assert_eq!(
        sandbox.success(&["text", "insert snippet example,", "--cleanup", "high"]),
        format!("{body}\n")
    );
    assert_eq!(
        sandbox.success(&["text", "please insert snippet example", "--cleanup", "none"]),
        "please insert snippet example\n"
    );
    sandbox.success(&["snippet", "remove", "example"]);
    assert_eq!(sandbox.json(&["snippet", "list"]), serde_json::json!([]));
    sandbox.success(&["snippet", "add", "signature", "Regards,\nA"]);
    assert_eq!(
        sandbox.success(&["text", "insert snippet signature"]),
        "Regards,\nA\n"
    );
}

#[test]
fn local_command_examples_backtrack_format_lists_and_handle_editor_identifiers() {
    let sandbox = Sandbox::new();
    assert_eq!(
        sandbox.success(&[
            "text",
            "Keep this. Meet Tuesday. scratch that Meet Wednesday."
        ]),
        "Keep this. Meet Wednesday.\n"
    );
    assert_eq!(
        sandbox.success(&["text", "Meet Tuesday. replace Tuesday with Wednesday."]),
        "Meet Wednesday.\n"
    );
    assert_eq!(
        sandbox.success(&[
            "text",
            "start numbered list ship it next point test it end list Thanks."
        ]),
        "1. ship it\n2. test it\nThanks.\n"
    );
    assert_eq!(
        sandbox.success(&[
            "text",
            "camel case request user end name mention file src/main.rs end file",
            "--app",
            "com.todesktop.cursor"
        ]),
        "requestUser @src/main.rs\n"
    );
    assert_eq!(
        sandbox.success(&["text", "\n\tlet um = 2;\n", "--app", "com.microsoft.VSCode"]),
        "\n\tlet um = 2;\n\n"
    );
}

#[test]
fn recovery_is_initially_empty_and_rejects_path_traversal() {
    let sandbox = Sandbox::new();
    assert_eq!(sandbox.json(&["recover", "list"]), serde_json::json!([]));
    for action in ["retry", "purge"] {
        let output = sandbox.run(&["recover", action, "../outside"]);
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("UUID"));
    }
}

#[test]
fn transcribe_with_missing_models_fails_gracefully_without_partial_json() {
    let sandbox = Sandbox::new();
    let input = sandbox.root.join("short.wav");
    let mut writer = hound::WavWriter::create(
        &input,
        hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for _ in 0..1600 {
        writer.write_sample(0_i16).unwrap();
    }
    writer.finalize().unwrap();
    let missing_models = sandbox.root.join("missing-models");
    let output = sandbox.run(&[
        "--model-dir",
        missing_models.to_str().unwrap(),
        "transcribe",
        input.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains("Model directory") && error.contains("does not exist"),
        "{error}"
    );
    assert!(error.contains("download-models.sh"));
}

#[test]
fn preview_exposes_state_display_and_motion_controls() {
    let sandbox = Sandbox::new();
    let output = sandbox.run(&["preview", "--help"]);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    for option in ["--state", "--loop", "--display", "--reduce-motion"] {
        assert!(
            help.contains(option),
            "missing {option} in preview help: {help}"
        );
    }
    for state in [
        "loading",
        "idle",
        "listening",
        "speaking",
        "transcribing",
        "cleaning",
        "success",
        "error",
    ] {
        assert!(
            help.contains(state),
            "missing state {state} in preview help"
        );
    }
    for display in ["auto", "no-notch", "notch"] {
        assert!(
            help.contains(display),
            "missing display {display} in preview help"
        );
    }
}

#[test]
fn preview_rejects_unknown_state_and_display_values() {
    let sandbox = Sandbox::new();
    for args in [
        vec!["preview", "--state", "unknown"],
        vec!["preview", "--display", "external"],
    ] {
        let output = sandbox.run(&args);
        assert_eq!(output.status.code(), Some(2));
    }
}
