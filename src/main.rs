mod config;
mod controller;
mod delivery;
mod instance;
mod library;
mod notice;
mod preview;
mod recording;
mod recovery;
mod summary;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use config::Config;
use micdrop_audio::{Recognizer, Segmenter, VadConfig};
use micdrop_platform as platform;
use micdrop_text::{AppContext, Store};
use std::{path::PathBuf, time::Instant};

#[derive(Parser)]
#[command(
    version,
    about = "Native macOS dictation with local Parakeet and optional OpenAI cleanup"
)]
struct Cli {
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[arg(long, global = true)]
    model_dir: Option<PathBuf>,
    #[arg(long, global = true, value_parser = ["none","light","medium","high"])]
    cleanup: Option<String>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Launch the native menu bar app (default).
    Run,
    /// Inspect models, permissions and devices without recording.
    Doctor,
    /// Check this process's Accessibility authorization without audio or Keychain access.
    Permissions {
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Print, initialize, or locate the private TOML configuration.
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Manage your OpenAI key in macOS Keychain.
    Key {
        #[command(subcommand)]
        action: KeyAction,
    },
    /// Transcribe a WAV file locally.
    Transcribe {
        input: PathBuf,
        #[arg(long)]
        clean: bool,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        copy: bool,
        #[arg(long)]
        inject: bool,
    },
    /// Transform raw text; --remote adds configured OpenAI cleanup.
    Text {
        text: String,
        #[arg(long, default_value = "")]
        app: String,
        #[arg(long)]
        remote: bool,
    },
    /// Manage spoken-to-written vocabulary and confirmed corrections.
    Dictionary {
        #[command(subcommand)]
        action: DictionaryAction,
    },
    /// Manage macros invoked by saying "insert snippet <name>".
    Snippet {
        #[command(subcommand)]
        action: SnippetAction,
    },
    /// Inspect, retry or purge saved dictations.
    Recover {
        #[command(subcommand)]
        action: RecoveryAction,
    },
    /// Measure resident-model STT latency on a WAV file.
    Benchmark {
        input: PathBuf,
        #[arg(long, default_value_t = 5)]
        iterations: usize,
    },
    /// Record microphone or system meeting audio to WAV (Ctrl-C stops).
    Record {
        output: PathBuf,
        #[arg(long, default_value_t = 60)]
        seconds: u64,
        #[arg(long)]
        system: bool,
        #[arg(long)]
        with_mic: bool,
    },
    /// Speaker-labelled meeting transcription with optional local summary.
    Meeting {
        input: PathBuf,
        #[arg(long)]
        diarization_models: PathBuf,
        #[arg(long)]
        speakers: Option<usize>,
        #[arg(long)]
        summarize: bool,
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Summarize a transcript with a LOCAL Ollama model.
    Summarize {
        input: PathBuf,
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Open the notch panel with sample states. Does not load speech models.
    Preview {
        /// Start at a named UI phase.
        #[arg(long, value_parser = ["loading", "idle", "listening", "speaking", "transcribing", "cleaning", "success", "local", "error"])]
        state: Option<String>,
        /// Cycle through all phases continuously.
        #[arg(long)]
        r#loop: bool,
        /// Choose the preview display target.
        #[arg(long, default_value = "auto", value_parser = ["auto", "no-notch", "notch"])]
        display: String,
        /// Disable motion in the native preview.
        #[arg(long)]
        reduce_motion: bool,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    Init,
    Show,
    Path,
}
#[derive(Subcommand)]
enum KeyAction {
    Set,
    Clear,
    Status,
}
#[derive(Subcommand)]
enum DictionaryAction {
    Add { spoken: String, written: String },
    Remove { spoken: String },
    List,
    Learn { spoken: String, corrected: String },
}
#[derive(Subcommand)]
enum SnippetAction {
    Add { name: String, body: String },
    Import { name: String, file: PathBuf },
    Remove { name: String },
    List,
}
#[derive(Subcommand)]
enum RecoveryAction {
    List,
    /// Copy saved text without repeating speech recognition or insertion.
    Copy {
        id: String,
    },
    Retry {
        id: String,
        #[arg(long)]
        copy: bool,
        #[arg(long)]
        inject: bool,
    },
    Purge {
        id: String,
    },
}

fn main() {
    if let Err(error) = run(Cli::parse()) {
        eprintln!("MicDrop: {error:#}");
        std::process::exit(1);
    }
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

fn run(cli: Cli) -> Result<()> {
    if let Some(Command::Preview {
        state,
        r#loop,
        display,
        reduce_motion,
    }) = cli.command.as_ref()
    {
        let state = state.as_deref().unwrap_or("idle");
        let display = match display.as_str() {
            "auto" => 0,
            "no-notch" => 1,
            "notch" => 2,
            _ => unreachable!("validated by clap"),
        };
        return preview::run(state, *r#loop, display, *reduce_motion);
    }
    config::load_project_env();
    let config_path = cli.config.unwrap_or_else(config::default_path);
    let mut config = Config::load(&config_path)?;
    if let Some(path) = cli.model_dir {
        config.model_dir = path;
    }
    if let Some(level) = cli.cleanup {
        config.cleanup = level;
    }
    config.validate()?;
    match cli.command.unwrap_or(Command::Run) {
        Command::Run => {
            let _instance = instance::InstanceGuard::acquire(&config::data_dir())?;
            controller::launch(config, config_path)
        }
        Command::Doctor => doctor(&config),
        Command::Permissions { output } => output_json(
            &serde_json::json!({
                "accessibility_granted": platform::accessibility_granted(false),
                "executable": std::env::current_exe()?,
            }),
            output.as_deref(),
        ),
        Command::Config { action } => {
            match action {
                ConfigAction::Path => println!("{}", config_path.display()),
                ConfigAction::Show => println!("{}", toml::to_string_pretty(&config)?),
                ConfigAction::Init => {
                    if config_path.exists() {
                        bail!(
                            "Configuration already exists at {}; edit it directly",
                            config_path.display()
                        );
                    }
                    config.save(&config_path)?;
                    println!("Created {}", config_path.display());
                }
            }
            Ok(())
        }
        Command::Key { .. } if config::stress_model().is_some() => {
            bail!("The offline stress build does not manage API keys")
        }
        Command::Key { action } => {
            match action {
                KeyAction::Set => {
                    let key = rpassword::prompt_password("OpenAI API key (hidden): ")?;
                    if !key.starts_with("sk-") || key.trim() != key {
                        bail!("Expected an OpenAI secret key without surrounding whitespace");
                    }
                    platform::keychain_set_api_key(&key)?;
                    println!("Stored in macOS Keychain. Restart MicDrop to load the new key.");
                }
                KeyAction::Clear => {
                    platform::keychain_delete_api_key()?;
                    println!("Removed Keychain entry.");
                }
                KeyAction::Status => println!(
                    "OpenAI key: {}",
                    if controller::api_key().is_some() {
                        "configured"
                    } else {
                        "not configured"
                    }
                ),
            }
            Ok(())
        }
        Command::Text { text, app, remote } => {
            let context = AppContext {
                bundle_id: app,
                window_title: String::new(),
            };
            println!(
                "{}",
                cleanup(&config, &open_store()?, &text, &context, remote)?
            );
            Ok(())
        }
        Command::Transcribe {
            input,
            clean,
            json,
            copy,
            inject,
        } => {
            let target = if inject {
                Some(platform::snapshot_focus()?)
            } else {
                None
            };
            let context = target.as_ref().map(context).unwrap_or_default();
            let (raw, report) = transcribe_file(&config, &input)?;
            let text = if clean {
                cleanup(&config, &open_store()?, &raw, &context, true)?
            } else {
                raw
            };
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"text":text,"segments":report})
                    )?
                );
            } else {
                println!("{text}");
            }
            if copy {
                platform::copy_to_clipboard(&text)?;
            }
            if let Some(target) = target {
                platform::inject_text(&target, &text)?;
            }
            Ok(())
        }
        Command::Dictionary { action } => {
            let store = open_store()?;
            match action {
                DictionaryAction::Add { spoken, written } => {
                    store.set_vocabulary(&spoken, &written)?;
                    println!("Saved {spoken} → {written}");
                }
                DictionaryAction::Remove { spoken } => {
                    println!("Removed: {}", store.remove_vocabulary(&spoken)?);
                }
                DictionaryAction::List => {
                    println!("{}", serde_json::to_string_pretty(&store.vocabulary()?)?)
                }
                DictionaryAction::Learn { spoken, corrected } => println!(
                    "Promoted to dictionary: {}",
                    store.record_correction(&spoken, &corrected)?
                ),
            }
            Ok(())
        }
        Command::Snippet { action } => {
            let store = open_store()?;
            match action {
                SnippetAction::Add { name, body } => store.set_snippet(&name, &body)?,
                SnippetAction::Import { name, file } => {
                    store.set_snippet(&name, &std::fs::read_to_string(file)?)?
                }
                SnippetAction::Remove { name } => {
                    println!("Removed: {}", store.remove_snippet(&name)?);
                }
                SnippetAction::List => {
                    println!("{}", serde_json::to_string_pretty(&store.snippets()?)?)
                }
            }
            Ok(())
        }
        Command::Recover { action } => {
            let root = config::data_dir().join("recovery");
            match action {
                RecoveryAction::List => {
                    println!("{}", serde_json::to_string_pretty(&recovery::list(&root)?)?)
                }
                RecoveryAction::Copy { id } => {
                    uuid::Uuid::parse_str(&id).context("Recovery ID must be a UUID")?;
                    let record = recovery::list(&root)?
                        .into_iter()
                        .find(|record| record.id == id)
                        .context("No saved dictation exists with that ID")?;
                    let text = if record.final_text.is_empty() {
                        &record.raw_text
                    } else {
                        &record.final_text
                    };
                    if text.is_empty() {
                        bail!("This recording has no saved text; retry transcription first");
                    }
                    platform::copy_to_clipboard(text)?;
                    println!("Copied saved text.");
                }
                RecoveryAction::Purge { id } => {
                    uuid::Uuid::parse_str(&id).context("Recovery ID must be a UUID")?;
                    std::fs::remove_dir_all(root.join(id))?;
                }
                RecoveryAction::Retry { id, copy, inject } => {
                    // Recovery insertion shares the GUI's delivery ownership.
                    // Two processes must not both read an eligible source and
                    // deliver it before either persists its intent.
                    let _delivery_owner = if inject {
                        Some(instance::InstanceGuard::acquire(&config::data_dir())?)
                    } else {
                        None
                    };
                    uuid::Uuid::parse_str(&id).context("Recovery ID must be a UUID")?;
                    let record = recovery::list(&root)?
                        .into_iter()
                        .find(|record| record.id == id)
                        .context("No saved dictation exists with that ID")?;
                    if inject && !record.needs_retry() {
                        bail!(
                            "This dictation may already have a live draft in its original field. It can be copied, but automatic retry insertion is disabled"
                        );
                    }
                    let target = if inject {
                        Some(platform::snapshot_focus()?)
                    } else {
                        None
                    };
                    let (raw, _) = transcribe_file(&config, &recovery::audio_path(&root, &id)?)?;
                    let context = target.as_ref().map(context).unwrap_or_default();
                    let text = cleanup(&config, &open_store()?, &raw, &context, true)?;
                    println!("{text}");
                    if copy {
                        platform::copy_to_clipboard(&text)?;
                    }
                    if let Some(target) = target {
                        let receipt = delivery::deliver_saved(&root, &id, &text, || {
                            platform::deliver_text(&target, &text)
                        })?;
                        if !receipt.is_verified() {
                            bail!(
                                "{} Use Copy; delivery outcome: {:?}",
                                receipt
                                    .message
                                    .as_deref()
                                    .unwrap_or("Text delivery could not be verified."),
                                receipt.outcome
                            );
                        }
                        recovery::mark_recovered(&root, &id, &text, config.retain_audio)?;
                    }
                }
            }
            Ok(())
        }
        Command::Benchmark { input, iterations } => benchmark(&config, &input, iterations),
        Command::Record {
            output,
            seconds,
            system,
            with_mic,
        } => recording::record(&config, &output, seconds, system, with_mic),
        Command::Meeting {
            input,
            diarization_models,
            speakers,
            summarize,
            output,
        } => recording::meeting(
            &config,
            &input,
            &diarization_models,
            speakers,
            summarize,
            output.as_deref(),
        ),
        Command::Preview { .. } => unreachable!("preview is dispatched before config loading"),
        Command::Summarize { input, output } => {
            let result = runtime()?.block_on(summary::summarize(
                &config,
                &std::fs::read_to_string(input)?,
            ))?;
            output_json(&result, output.as_deref())
        }
    }
}

fn output_json(value: &impl serde::Serialize, output: Option<&std::path::Path>) -> Result<()> {
    let json = serde_json::to_string_pretty(value)?;
    if let Some(path) = output {
        config::private_write(path, json.as_bytes())?;
    } else {
        println!("{json}");
    }
    Ok(())
}

fn open_store() -> Result<Store> {
    config::private_dir(&config::data_dir())?;
    Ok(Store::open(config::data_dir().join("dictionary.sqlite"))?)
}

fn context(target: &platform::TargetSnapshot) -> AppContext {
    AppContext {
        bundle_id: target.bundle_id.clone(),
        window_title: target.window_title.clone(),
    }
}

fn cleanup(
    config: &Config,
    store: &Store,
    raw: &str,
    context: &AppContext,
    remote: bool,
) -> Result<String> {
    let local = controller::engine(store)?.process(raw, controller::level(config), context);
    if !remote || local.skip_remote_cleanup() || config.cleanup == "none" {
        return Ok(local.text);
    }
    if let Some(editor) = controller::editor(config) {
        let result =
            runtime()?.block_on(editor.cleanup(&local.text, controller::level(config), context));
        if let Some(reason) = result.fallback_reason {
            eprintln!("Cleanup fallback: {reason}");
        }
        Ok(result.text)
    } else {
        eprintln!("OpenAI key is not configured; used local cleanup. Run micdrop key set.");
        Ok(local.text)
    }
}

fn doctor(config: &Config) -> Result<()> {
    println!(
        "MicDrop {} · {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH
    );
    println!(
        "Models: {} ({})",
        config.model_dir.display(),
        if config.model_dir.is_dir() {
            "present"
        } else {
            "missing"
        }
    );
    println!("Backend: {} ({} threads)", config.backend, config.threads);
    println!("Accessibility: {}", platform::accessibility_granted(false));
    println!("OpenAI key: {}", controller::api_key().is_some());
    println!(
        "Cleanup: {} · deadline {} ms",
        config.cleanup, config.cleanup_timeout_ms
    );
    println!("Data: {}", config::data_dir().display());
    for device in micdrop_audio::input_devices()? {
        println!("Input: {device}");
    }
    Ok(())
}

fn transcribe_file(
    config: &Config,
    path: &std::path::Path,
) -> Result<(String, Vec<micdrop_audio::Transcript>)> {
    let samples = micdrop_audio::read_wav(path)?;
    let recognizer = Recognizer::load_with_hotwords(
        controller::recognizer_options(config),
        &controller::hotwords(&open_store()?, config)?,
    )?;
    let mut segmenter = Segmenter::new(VadConfig::default());
    let mut reports = Vec::new();
    for chunk in samples.chunks(1600) {
        for utterance in segmenter.push(chunk) {
            reports.push(recognizer.transcribe(&utterance.samples)?);
        }
    }
    if let Some(tail) = segmenter.flush() {
        reports.push(recognizer.transcribe(&tail.samples)?);
    }
    let text = reports
        .iter()
        .map(|r| r.text.as_str())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Ok((text, reports))
}

fn benchmark(config: &Config, input: &std::path::Path, iterations: usize) -> Result<()> {
    if !(1..=100).contains(&iterations) {
        bail!("iterations must be 1–100");
    }
    let audio = micdrop_audio::read_wav(input)?;
    if audio.is_empty() {
        bail!("Benchmark input must contain audio");
    }
    let load = Instant::now();
    let recognizer = Recognizer::load(controller::recognizer_options(config))?;
    let load_ms = load.elapsed().as_millis();
    let cold = recognizer.transcribe(&audio)?;
    let mut timings = Vec::new();
    let mut text = cold.text.clone();
    for _ in 0..iterations {
        let result = recognizer.transcribe(&audio)?;
        text = result.text;
        timings.push(result.inference_ms);
    }
    timings.sort_unstable();
    let median = timings[timings.len() / 2];
    let p95 = timings[((timings.len() as f64 * 0.95).ceil() as usize).saturating_sub(1)];
    output_json(
        &serde_json::json!({
            "audio_seconds":audio.len() as f64/16_000.0,"model_load_ms":load_ms,"cold_inference_ms":cold.inference_ms,
            "warm_median_ms":median,"warm_p95_ms":p95,"iterations":iterations,
            "real_time_factor":median as f64/(audio.len() as f64/16.0),"text":text,
            "scope":"STT only; excludes VAD endpoint, network cleanup, and text insertion"
        }),
        None,
    )
}
