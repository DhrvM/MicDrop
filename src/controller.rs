use crate::{
    config::{self, Config},
    recovery::{self, Journal},
};
use anyhow::{Context, Result};
use micdrop_audio::{
    Backend, CaptureEvent, CaptureOptions, Microphone, Recognizer, RecognizerOptions, Segmenter,
    VadConfig,
};
use micdrop_platform::{self as platform, TargetSnapshot, UiUpdate, UserAction};
use micdrop_text::{
    AppContext, CleanupLevel, EditOutcome, OpenAiConfig, OpenAiEditor, Store, TextEngine,
};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError},
    time::{Duration, Instant},
};

pub fn level(config: &Config) -> CleanupLevel {
    match config.cleanup.as_str() {
        "none" => CleanupLevel::None,
        "medium" => CleanupLevel::Medium,
        "high" => CleanupLevel::High,
        _ => CleanupLevel::Light,
    }
}

pub fn recognizer_options(config: &Config) -> RecognizerOptions {
    RecognizerOptions {
        model_dir: config.model_dir.clone(),
        threads: config.threads,
        backend: if config.backend == "whisper" {
            Backend::Whisper
        } else {
            Backend::Parakeet
        },
        language: config.language.clone(),
    }
}

pub fn api_key() -> Option<String> {
    std::env::var("OPENAI_API_KEY")
        .ok()
        .and_then(|value| crate::config::configured_api_key(&value))
        .or_else(|| {
            platform::keychain_get_api_key()
                .ok()
                .flatten()
                .and_then(|value| crate::config::configured_api_key(&value))
        })
}

pub fn editor(config: &Config) -> Option<OpenAiEditor> {
    api_key().and_then(|key| {
        OpenAiEditor::new(
            key,
            OpenAiConfig {
                model: config.openai_model.clone(),
                timeout_ms: config.cleanup_timeout_ms,
                ..Default::default()
            },
        )
        .ok()
    })
}

pub fn engine(store: &Store) -> Result<TextEngine> {
    Ok(TextEngine::new(store.vocabulary()?, store.snippets()?))
}

#[derive(Clone)]
struct EditJob {
    generation: u64,
    revision: u64,
    text: String,
    protected: bool,
    context: AppContext,
}
struct Edited {
    generation: u64,
    revision: u64,
    outcome: EditOutcome,
    millis: u64,
}
struct Work {
    generation: u64,
    samples: Vec<f32>,
    pause_ms: u64,
    hotwords: Vec<String>,
    preview_revision: Option<u64>,
}
enum SttEvent {
    Ready,
    Failed(String),
    Text {
        generation: u64,
        result: Result<micdrop_audio::Transcript>,
        pause_ms: u64,
        preview_revision: Option<u64>,
    },
}

struct Session {
    generation: u64,
    microphone: Option<Microphone>,
    segmenter: Segmenter,
    journal: Journal,
    target: TargetSnapshot,
    context: AppContext,
    raw: String,
    pending: usize,
    revision: u64,
    edited: Option<Edited>,
    started: Instant,
    stopped: bool,
    is_retry: bool,
    retry_source: Option<String>,
    hotwords: Vec<String>,
    preview_pending: bool,
    last_preview: Instant,
    stop_requested: Option<Instant>,
    live: LiveState,
    cleanup_queued: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LiveState {
    /// No AX draft has been written yet; probe on the first completed segment.
    Pending,
    /// The focused field contains a range owned and verified by MicDrop.
    Active,
    /// The field lacks the AX value/range contract, so retain final-only insertion.
    Unsupported,
    /// Focus, text, or caret changed while live insertion was possible. Never retry.
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinalWrite {
    ReplaceLive,
    InjectFinal,
    RestoreLive,
    Skip,
}

fn final_write(live: LiveState, text: &str) -> FinalWrite {
    match (live, text.is_empty()) {
        (LiveState::Active, true) => FinalWrite::RestoreLive,
        (LiveState::Active, false) => FinalWrite::ReplaceLive,
        (LiveState::Unsupported | LiveState::Pending, false) => FinalWrite::InjectFinal,
        _ => FinalWrite::Skip,
    }
}

fn live_status() -> String {
    "Dictating in the focused field…".into()
}

pub fn launch(config: Config, config_path: PathBuf) -> Result<()> {
    let (actions_tx, actions_rx) = mpsc::channel();
    let (ui_tx, ui_rx) = mpsc::channel();
    let shutdown = actions_tx.clone();
    let controller = std::thread::Builder::new()
        .name("micdrop-controller".into())
        .spawn(move || {
            if let Err(error) = control(config, config_path, actions_rx, ui_tx.clone()) {
                let _ = ui_tx.send(UiUpdate {
                    error: Some(format!("{error:#}")),
                    ..Default::default()
                });
            }
        })?;
    let result = platform::run_ui(actions_tx, ui_rx);
    let _ = shutdown.send(UserAction::Quit);
    controller.join().map_err(|_| {
        anyhow::anyhow!("Controller stopped unexpectedly; recovery audio was retained")
    })?;
    result
}

fn start_stt(
    config: &Config,
    initial_hotwords: Vec<String>,
) -> (SyncSender<Work>, Receiver<SttEvent>) {
    let options = recognizer_options(config);
    let (work_tx, work_rx) = mpsc::sync_channel::<Work>(2);
    let (result_tx, result_rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("micdrop-parakeet".into())
        .spawn(move || {
            let mut recognizer =
                match Recognizer::load_with_hotwords(options.clone(), &initial_hotwords) {
                    Ok(value) => value,
                    Err(error) => {
                        let _ = result_tx.send(SttEvent::Failed(format!("{error:#}")));
                        return;
                    }
                };
            let mut current_hotwords = initial_hotwords;
            let _ = result_tx.send(SttEvent::Ready);
            for work in work_rx {
                let result = (|| -> Result<_> {
                    if current_hotwords != work.hotwords {
                        recognizer =
                            Recognizer::load_with_hotwords(options.clone(), &work.hotwords)?;
                        current_hotwords = work.hotwords;
                    }
                    recognizer.transcribe(&work.samples)
                })();
                if result_tx
                    .send(SttEvent::Text {
                        generation: work.generation,
                        result,
                        pause_ms: work.pause_ms,
                        preview_revision: work.preview_revision,
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .expect("create STT worker");
    (work_tx, result_rx)
}

fn start_editor(
    config: &Config,
) -> (
    tokio::sync::watch::Sender<Option<EditJob>>,
    Receiver<Edited>,
) {
    let remote = editor(config);
    let cleanup_level = level(config);
    let (tx, mut rx) = tokio::sync::watch::channel::<Option<EditJob>>(None);
    let (result_tx, result_rx) = mpsc::channel();
    std::thread::Builder::new().name("micdrop-cleanup".into()).spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("cleanup runtime");
        runtime.block_on(async move {
            while rx.changed().await.is_ok() {
                loop {
                    let Some(job) = rx.borrow_and_update().clone() else { break; };
                    let started = Instant::now();
                    let future = async {
                        if job.protected || cleanup_level == CleanupLevel::None || job.text.trim().is_empty() {
                            EditOutcome { text: job.text.clone(), used_llm: false, fallback_reason: None, elapsed_ms: 0 }
                        } else if let Some(ref editor) = remote {
                            editor.cleanup(&job.text, cleanup_level, &job.context).await
                        } else {
                            EditOutcome { text: job.text.clone(), used_llm: false, fallback_reason: Some("OpenAI key is not configured; used local cleanup".into()), elapsed_ms: 0 }
                        }
                    };
                    tokio::select! {
                        outcome = future => {
                            let _ = result_tx.send(Edited { generation: job.generation, revision: job.revision, outcome, millis: started.elapsed().as_millis() as u64 });
                            break;
                        }
                        changed = rx.changed() => { if changed.is_err() { return; } }
                    }
                }
            }
        });
    }).expect("create cleanup worker");
    (tx, result_rx)
}

fn queue_segment(
    session: &mut Session,
    jobs: &mut VecDeque<Work>,
    samples: Vec<f32>,
    pause_ms: u64,
) {
    session.pending += 1;
    jobs.push_back(Work {
        generation: session.generation,
        samples,
        pause_ms,
        hotwords: session.hotwords.clone(),
        preview_revision: None,
    });
}

fn stop_session(session: &mut Session, jobs: &mut VecDeque<Work>) -> Result<()> {
    session.stop_requested.get_or_insert_with(Instant::now);
    let mut capture_error = None;
    if let Some(microphone) = session.microphone.take() {
        for event in microphone.stop() {
            match event {
                CaptureEvent::Frame(frame) => {
                    session.journal.append_audio(&frame.samples)?;
                    for utterance in session.segmenter.push(&frame.samples) {
                        queue_segment(session, jobs, utterance.samples, utterance.pause_ms as u64);
                    }
                }
                CaptureEvent::Error(error) => {
                    capture_error = Some(error);
                }
                CaptureEvent::Overflow(count) => {
                    capture_error = Some(format!(
                        "Microphone lost {count} samples; recording saved for retry"
                    ));
                }
            }
        }
    }
    if let Some(tail) = session.segmenter.flush() {
        queue_segment(session, jobs, tail.samples, tail.pause_ms as u64);
    }
    session.stopped = true;
    session.journal.stop()?;
    if let Some(error) = capture_error {
        anyhow::bail!(error);
    }
    Ok(())
}

pub fn hotwords(store: &Store, config: &Config) -> Result<Vec<String>> {
    if config.backend == "whisper" {
        return Ok(Vec::new());
    }
    let mut words: Vec<_> = store
        .vocabulary()?
        .into_iter()
        .map(|v| v.written)
        .filter(|word| word.len() <= 256 && !word.contains(['\0', '\n', '\r', '/', ':']))
        .collect();
    words.sort();
    words.dedup();
    words.truncate(512);
    Ok(words)
}

fn control(
    mut config: Config,
    config_path: PathBuf,
    actions: Receiver<UserAction>,
    ui: Sender<UiUpdate>,
) -> Result<()> {
    let data = config::data_dir();
    config::private_dir(&data)?;
    let recovery_dir = data.join("recovery");
    let store = Store::open(data.join("dictionary.sqlite"))?;
    let mut text_engine = engine(&store)?;
    let (work_tx, stt_rx) = start_stt(&config, hotwords(&store, &config)?);
    let (edit_tx, edit_rx) = start_editor(&config);
    let mut state = UiUpdate {
        busy: true,
        opacity: Some(config.overlay_opacity),
        transcript: Some("Loading local speech model…".into()),
        ..Default::default()
    };
    ui.send(state.clone())?;
    let mut ready = false;
    let mut session: Option<Session> = None;
    let mut jobs = VecDeque::new();
    let mut generation = 0;
    let mut last_text = recovery::list(&recovery_dir)?
        .into_iter()
        .find(|r| !r.final_text.is_empty())
        .map(|r| r.final_text)
        .unwrap_or_default();
    let mut last_ui = Instant::now();
    let mut prompted_for_accessibility = false;
    loop {
        let mut failure = None;
        while let Ok(action) = actions.try_recv() {
            match action {
                UserAction::Quit => {
                    if let Some(mut active) = session.take() {
                        let _ = stop_session(&mut active, &mut VecDeque::new());
                        let message = match platform::cancel_live_text(&active.target) {
                            Ok(()) => {
                                if active.live == LiveState::Active {
                                    active.journal.enable_auto_retry()?;
                                }
                                "Application closed before insertion".into()
                            }
                            Err(error) => {
                                active.journal.disable_auto_retry()?;
                                format!("Application closed; live draft may remain: {error}")
                            }
                        };
                        active.journal.fail(message)?;
                    }
                    return Ok(());
                }
                UserAction::Cancel => {
                    if let Some(mut active) = session.take() {
                        let _ = stop_session(&mut active, &mut VecDeque::new());
                        let restore_error = if active.live == LiveState::Active {
                            platform::cancel_live_text(&active.target).err()
                        } else {
                            None
                        };
                        if active.live == LiveState::Active {
                            if restore_error.is_some() {
                                active.journal.disable_auto_retry()?;
                            } else {
                                active.journal.enable_auto_retry()?;
                            }
                        }
                        active
                            .journal
                            .fail("Dictation cancelled; available for retry")?;
                        if let Some(error) = restore_error {
                            state.error = Some(format!(
                                "Cancelled. The live draft may remain because restoration was unsafe: {error}. Use Copy to recover the transcript."
                            ));
                        }
                    }
                    jobs.clear();
                    let _ = edit_tx.send(None);
                    state.recording = false;
                    state.busy = false;
                    state.rms = 0.0;
                    if state.error.is_none() {
                        state.error = Some("Cancelled. Audio is available for retry.".into());
                    }
                }
                UserAction::Copy => {
                    if !last_text.is_empty() {
                        if let Err(error) = platform::copy_to_clipboard(&last_text) {
                            state.error = Some(error.to_string());
                        }
                    }
                }
                UserAction::SetOpacity(opacity) => {
                    config.overlay_opacity = opacity.clamp(0.2, 1.0);
                    if let Err(error) = config.save(&config_path) {
                        state.error = Some(format!("Could not save opacity: {error}"));
                    }
                    state.opacity = Some(config.overlay_opacity);
                }
                UserAction::DeleteWord => {
                    if let Err(error) =
                        platform::snapshot_focus().and_then(|target| platform::delete_word(&target))
                    {
                        state.error = Some(error.to_string());
                    }
                }
                UserAction::Toggle | UserAction::Stop if session.is_some() => {
                    if let Some(active) = session.as_mut().filter(|s| !s.stopped) {
                        if let Err(error) = stop_session(active, &mut jobs) {
                            failure = Some(error.to_string());
                        }
                        state.recording = false;
                        state.busy = true;
                    }
                }
                UserAction::Toggle | UserAction::Start | UserAction::Retry
                    if ready && session.is_none() =>
                {
                    let retry = matches!(action, UserAction::Retry);
                    let start = (|| -> Result<Session> {
                        if platform::accessibility_granted(false) {
                            prompted_for_accessibility = false;
                        } else {
                            if !prompted_for_accessibility {
                                let _ = platform::accessibility_granted(true);
                                prompted_for_accessibility = true;
                            }
                            anyhow::bail!("Accessibility is denied for this build. If already enabled, remove and re-add MicDrop.app in Accessibility, then relaunch.");
                        }
                        let target = platform::snapshot_focus()?;
                        text_engine = engine(&store)?;
                        generation += 1;
                        let context = AppContext {
                            bundle_id: target.bundle_id.clone(),
                            window_title: target.window_title.clone(),
                        };
                        let retry_audio = if retry {
                            let previous = recovery::list(&recovery_dir)?
                                .into_iter()
                                .find(|r| r.needs_retry())
                                .context("No failed dictation is available to retry")?;
                            Some((
                                previous.id.clone(),
                                micdrop_audio::read_wav(recovery::audio_path(
                                    &recovery_dir,
                                    &previous.id,
                                )?)?,
                            ))
                        } else {
                            None
                        };
                        let microphone = if retry {
                            None
                        } else {
                            if !platform::request_microphone_permission()? {
                                anyhow::bail!(
                                    "Enable Microphone access for MicDrop in System Settings"
                                );
                            }
                            Some(Microphone::start(CaptureOptions {
                                device: config.microphone.clone(),
                                whisper_mode: config.whisper_mode,
                            })?)
                        };
                        let mut active = Session {
                            generation,
                            microphone,
                            segmenter: Segmenter::new(VadConfig::default()),
                            journal: Journal::create(&recovery_dir)?,
                            target,
                            context,
                            raw: String::new(),
                            pending: 0,
                            revision: 0,
                            edited: None,
                            started: Instant::now(),
                            stopped: false,
                            is_retry: retry,
                            retry_source: retry_audio.as_ref().map(|(id, _)| id.clone()),
                            hotwords: hotwords(&store, &config)?,
                            preview_pending: false,
                            last_preview: Instant::now(),
                            stop_requested: None,
                            live: LiveState::Pending,
                            cleanup_queued: false,
                        };
                        if let Some((_, audio)) = retry_audio {
                            active.journal.append_audio(&audio)?;
                            for chunk in audio.chunks(1600) {
                                for utterance in active.segmenter.push(chunk) {
                                    queue_segment(
                                        &mut active,
                                        &mut jobs,
                                        utterance.samples,
                                        utterance.pause_ms as u64,
                                    );
                                }
                            }
                            stop_session(&mut active, &mut jobs)?;
                        }
                        Ok(active)
                    })();
                    match start {
                        Ok(active) => {
                            state = UiUpdate {
                                recording: !active.stopped,
                                busy: active.stopped,
                                opacity: Some(config.overlay_opacity),
                                transcript: Some(String::new()),
                                ..Default::default()
                            };
                            session = Some(active);
                        }
                        Err(error) => {
                            state.error = Some(format!("{error:#}"));
                        }
                    }
                }
                _ => {}
            }
        }

        if let Some(active) = session.as_mut() {
            let events: Vec<_> = active
                .microphone
                .as_ref()
                .map(|mic| mic.receiver().try_iter().take(64).collect())
                .unwrap_or_default();
            for event in events {
                match event {
                    CaptureEvent::Frame(frame) => {
                        state.rms = frame.rms;
                        if let Err(error) = active.journal.append_audio(&frame.samples) {
                            failure = Some(format!("Audio recovery write failed: {error}"));
                            break;
                        }
                        for utterance in active.segmenter.push(&frame.samples) {
                            queue_segment(
                                active,
                                &mut jobs,
                                utterance.samples,
                                utterance.pause_ms as u64,
                            );
                        }
                    }
                    CaptureEvent::Error(error) => {
                        failure = Some(error);
                    }
                    CaptureEvent::Overflow(count) => {
                        failure = Some(format!(
                            "Microphone overflow ({count} frames); recording saved for retry"
                        ));
                    }
                }
            }
            state.elapsed_seconds = if active.stopped {
                active.journal.record.audio_seconds
            } else {
                active.started.elapsed().as_secs_f64()
            };
            if !active.stopped && active.started.elapsed().as_secs() >= config.max_recording_seconds
            {
                if let Err(error) = stop_session(active, &mut jobs) {
                    failure = Some(error.to_string());
                }
                state.recording = false;
                state.busy = true;
            }
            if !active.stopped
                && active.pending == 0
                && !active.preview_pending
                && active.last_preview.elapsed() >= Duration::from_millis(700)
            {
                if let Some(samples) = active.segmenter.preview() {
                    let work = Work {
                        generation: active.generation,
                        samples,
                        pause_ms: 0,
                        hotwords: active.hotwords.clone(),
                        preview_revision: Some(active.revision),
                    };
                    if work_tx.try_send(work).is_ok() {
                        active.preview_pending = true;
                        active.last_preview = Instant::now();
                    }
                }
            }
        }

        while let Some(work) = jobs.pop_front() {
            match work_tx.try_send(work) {
                Ok(()) => {}
                Err(TrySendError::Full(work)) => {
                    jobs.push_front(work);
                    break;
                }
                Err(TrySendError::Disconnected(_)) => {
                    failure =
                        Some("Speech worker stopped; audio saved for retry after restart".into());
                    break;
                }
            }
        }

        while let Ok(event) = stt_rx.try_recv() {
            match event {
                SttEvent::Ready => {
                    ready = true;
                    state.busy = false;
                    state.transcript = Some("Hold ⌃⌥Space to dictate; release to finish".into());
                    let saved = recovery::list(&recovery_dir)?;
                    if saved.iter().any(|r| r.needs_retry()) {
                        state.error = Some("An interrupted dictation was saved. Focus its destination and choose Retry.".into());
                    } else if saved.iter().any(|r| {
                        matches!(r.status.as_str(), "recording" | "processing" | "failed")
                            && !r.auto_retry_allowed
                    }) {
                        state.error = Some("A live draft may remain in its field. Its audio was saved for recovery, but retry insertion is disabled.".into());
                    }
                }
                SttEvent::Failed(error) => {
                    state.busy = false;
                    state.error = Some(error);
                }
                SttEvent::Text {
                    generation: id,
                    result,
                    pause_ms,
                    preview_revision,
                } => {
                    if let Some(active) = session.as_mut().filter(|s| s.generation == id) {
                        if let Some(revision) = preview_revision {
                            active.preview_pending = false;
                            if !active.stopped && active.revision == revision {
                                if let Ok(transcript) = result {
                                    let mut partial = active.raw.clone();
                                    append_transcript(&mut partial, &transcript.text, 0);
                                    let processed = text_engine.process(
                                        &partial,
                                        level(&config),
                                        &active.context,
                                    );
                                    if processed.text.is_empty() {
                                        continue;
                                    }
                                    last_text = processed.text.clone();
                                    // Keep the current draft copyable after a crash, including
                                    // sessions where live insertion is later blocked.
                                    active.journal.record.final_text = processed.text.clone();
                                    active.journal.persist()?;
                                    match active.live {
                                        LiveState::Pending | LiveState::Active => {
                                            if active.live == LiveState::Pending {
                                                // Persist before the first AX write so a crash can
                                                // never retry into a field that may hold a draft.
                                                active.journal.disable_auto_retry()?;
                                                if let Some(source) = active.retry_source.as_deref()
                                                {
                                                    recovery::disable_auto_retry(
                                                        &recovery_dir,
                                                        source,
                                                    )?;
                                                }
                                            }
                                            match platform::replace_live_text(
                                                &active.target,
                                                &processed.text,
                                            ) {
                                                Ok(platform::LiveUpdate::Applied) => {
                                                    active.live = LiveState::Active;
                                                    state.transcript = Some(live_status());
                                                }
                                                Ok(platform::LiveUpdate::Unsupported) => {
                                                    active.live = LiveState::Unsupported;
                                                    active.journal.enable_auto_retry()?;
                                                    state.transcript = Some(processed.text);
                                                }
                                                Err(error) => {
                                                    active.live = LiveState::Blocked;
                                                    let _ = active.journal.disable_auto_retry();
                                                    state.transcript = Some("Automatic insertion paused. Use Copy to preserve the transcript.".into());
                                                    state.error = Some(error.to_string());
                                                }
                                            }
                                        }
                                        LiveState::Unsupported => {
                                            state.transcript = Some(processed.text)
                                        }
                                        LiveState::Blocked => {}
                                    }
                                    if active.journal.record.first_preview_ms.is_none() {
                                        active.journal.record.first_preview_ms =
                                            Some(active.started.elapsed().as_millis() as u64);
                                    }
                                }
                            }
                            continue;
                        }
                        active.pending = active.pending.saturating_sub(1);
                        match result {
                            Ok(transcript) => {
                                active.journal.record.stt_ms += transcript.inference_ms;
                                if !transcript.text.trim().is_empty() {
                                    append_transcript(
                                        &mut active.raw,
                                        &transcript.text,
                                        if active.context.preserves_whitespace()
                                            || config.cleanup == "none"
                                        {
                                            0
                                        } else {
                                            pause_ms
                                        },
                                    );
                                    active.revision += 1;
                                    let processed = text_engine.process(
                                        &active.raw,
                                        level(&config),
                                        &active.context,
                                    );
                                    last_text = processed.text.clone();
                                    active.journal.record.raw_text = active.raw.clone();
                                    active.journal.record.final_text = processed.text.clone();
                                    active.journal.persist()?;
                                    match active.live {
                                        LiveState::Pending | LiveState::Active => {
                                            if active.live == LiveState::Pending {
                                                active.journal.disable_auto_retry()?;
                                                if let Some(source) = active.retry_source.as_deref()
                                                {
                                                    recovery::disable_auto_retry(
                                                        &recovery_dir,
                                                        source,
                                                    )?;
                                                }
                                            }
                                            match platform::replace_live_text(
                                                &active.target,
                                                &processed.text,
                                            ) {
                                                Ok(platform::LiveUpdate::Applied) => {
                                                    active.live = LiveState::Active;
                                                    state.transcript = Some(live_status());
                                                }
                                                Ok(platform::LiveUpdate::Unsupported) => {
                                                    active.live = LiveState::Unsupported;
                                                    active.journal.enable_auto_retry()?;
                                                    state.transcript = Some(processed.text.clone());
                                                }
                                                Err(error) => {
                                                    active.live = LiveState::Blocked;
                                                    let _ = active.journal.disable_auto_retry();
                                                    state.transcript = Some("Automatic insertion paused. Use Copy to preserve the transcript.".into());
                                                    state.error = Some(error.to_string());
                                                }
                                            }
                                        }
                                        LiveState::Unsupported => {
                                            state.transcript = Some(processed.text.clone())
                                        }
                                        LiveState::Blocked => {}
                                    }
                                }
                            }
                            Err(error) => {
                                failure = Some(format!("Transcription failed: {error:#}"));
                            }
                        }
                    }
                }
            }
        }
        while let Ok(edit) = edit_rx.try_recv() {
            if let Some(active) = session
                .as_mut()
                .filter(|s| s.generation == edit.generation && s.revision == edit.revision)
            {
                if active.live != LiveState::Active && active.live != LiveState::Blocked {
                    state.transcript = Some(edit.outcome.text.clone());
                }
                active.edited = Some(edit);
            }
        }
        if let Some(error) = failure {
            let mut reported_error = error.clone();
            if let Some(mut active) = session.take() {
                let _ = stop_session(&mut active, &mut VecDeque::new());
                let error = match platform::cancel_live_text(&active.target) {
                    Ok(()) => {
                        if active.live == LiveState::Active {
                            active.journal.enable_auto_retry()?;
                        }
                        error
                    }
                    Err(rollback) => {
                        active.journal.disable_auto_retry()?;
                        format!("{error}; live draft may remain because restoration was unsafe: {rollback}")
                    }
                };
                active.journal.fail(&error)?;
                reported_error = error;
            }
            jobs.clear();
            let _ = edit_tx.send(None);
            state.error = Some(reported_error);
            state.recording = false;
            state.busy = false;
            state.rms = 0.0;
        }

        // Remote cleanup runs only once, after the audio has stopped. Earlier
        // revisions are already visible through the local deterministic engine;
        // this prevents an old LLM reply from erasing a newer live partial.
        if let Some(active) = session
            .as_mut()
            .filter(|s| s.stopped && s.pending == 0 && s.revision > 0 && !s.cleanup_queued)
        {
            let processed = text_engine.process(&active.raw, level(&config), &active.context);
            active.cleanup_queued = true;
            let _ = edit_tx.send(Some(EditJob {
                generation: active.generation,
                revision: active.revision,
                text: processed.text,
                protected: processed.snippet_expanded,
                context: active.context.clone(),
            }));
        }

        let finished = session.as_ref().is_some_and(|active| {
            active.stopped
                && active.pending == 0
                && (active.revision == 0
                    || active
                        .edited
                        .as_ref()
                        .is_some_and(|e| e.revision == active.revision))
        });
        if finished {
            let mut active = session.take().unwrap();
            let (text, warning) = if let Some(edit) = active.edited {
                active.journal.record.cleanup_ms = edit.millis;
                (edit.outcome.text, edit.outcome.fallback_reason)
            } else {
                (String::new(), None)
            };
            if !text.is_empty() {
                last_text = text.clone();
            }
            active.journal.record.final_text = text.clone();
            let final_write = final_write(active.live, &text);
            let result = match final_write {
                FinalWrite::ReplaceLive => match platform::replace_live_text(&active.target, &text) {
                    Ok(platform::LiveUpdate::Applied) => Ok(()),
                    Ok(platform::LiveUpdate::Unsupported) => Err(anyhow::anyhow!(
                        "The focused field stopped supporting its live text range; automatic insertion was stopped to avoid a duplicate"
                    )),
                    Err(error) => Err(error),
                },
                FinalWrite::InjectFinal => platform::inject_text(&active.target, &text),
                FinalWrite::RestoreLive => platform::cancel_live_text(&active.target),
                // A blocked live session must never fall back to final insertion:
                // its field could already contain a partial draft or user edits.
                FinalWrite::Skip if active.live == LiveState::Blocked => Err(anyhow::anyhow!(
                    "Automatic insertion was stopped after the field changed; the transcript was saved for Copy only"
                )),
                FinalWrite::Skip => Ok(()),
            };
            match result {
                Ok(()) => {
                    active.journal.record.stop_to_insert_ms = active
                        .stop_requested
                        .map(|time| time.elapsed().as_millis() as u64);
                    if !active.is_retry {
                        for (spoken, corrected) in micdrop_text::extract_corrections(&active.raw) {
                            store.record_correction(&spoken, &corrected)?;
                        }
                    }
                    active.journal.complete(&text, config.retain_audio)?;
                    if let Some(id) = active.retry_source {
                        recovery::mark_recovered(&recovery_dir, &id, &text, config.retain_audio)?;
                    }
                    state.error = warning;
                }
                Err(error) => {
                    active.journal.fail(error.to_string())?;
                    let recovery =
                        if active.live == LiveState::Active || active.live == LiveState::Blocked {
                            "Use Copy; automatic retry insertion is disabled."
                        } else {
                            "Use Copy or focus the field and Retry."
                        };
                    state.error = Some(format!(
                        "Text saved but could not be inserted: {error}. {recovery}"
                    ));
                }
            }
            state.recording = false;
            state.busy = false;
            state.rms = 0.0;
            state.transcript = Some(if text.is_empty() {
                "No speech detected".into()
            } else if final_write == FinalWrite::ReplaceLive {
                "Dictation complete in the focused field.".into()
            } else {
                text
            });
        }
        if last_ui.elapsed() >= Duration::from_millis(50) {
            if ui.send(state.clone()).is_err() {
                break;
            }
            last_ui = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn append_transcript(buffer: &mut String, text: &str, pause_ms: u64) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    if !buffer.is_empty() {
        buffer.push(' ');
    }
    buffer.push_str(text);
    if !text.ends_with(['.', '!', '?', ',', ':', ';', '。', '！', '？']) {
        if pause_ms >= 900 {
            buffer.push('.');
        } else if pause_ms >= 350 {
            buffer.push(',');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pauses_only_fill_missing_punctuation() {
        let mut text = String::new();
        append_transcript(&mut text, "Hello", 400);
        append_transcript(&mut text, "world!", 1200);
        assert_eq!(text, "Hello, world!");
    }

    #[test]
    fn live_finalization_replaces_once_and_never_falls_back_after_interference() {
        assert_eq!(
            final_write(LiveState::Active, "final"),
            FinalWrite::ReplaceLive
        );
        assert_eq!(final_write(LiveState::Active, ""), FinalWrite::RestoreLive);
        assert_eq!(
            final_write(LiveState::Unsupported, "final"),
            FinalWrite::InjectFinal
        );
        assert_eq!(final_write(LiveState::Pending, ""), FinalWrite::Skip);
        assert_eq!(final_write(LiveState::Blocked, "final"), FinalWrite::Skip);
    }
}
