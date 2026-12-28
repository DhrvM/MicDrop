use crate::{
    config::{self, Config},
    notice,
    recovery::{self, Journal},
};
use anyhow::{Context, Result};
use micdrop_audio::streaming::{LiveStream, StreamState};
use micdrop_audio::{
    Backend, CaptureEvent, CaptureOptions, Microphone, Recognizer, RecognizerOptions, SegmentEvent,
    Segmenter, VadConfig,
};
use micdrop_platform::{self as platform, TargetSnapshot, UiPhase, UiUpdate, UserAction};
use micdrop_text::{AppContext, CleanupLevel, Store, TextEngine};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

const ACCESSIBILITY_GUIDANCE: &str = "macOS has not authorized this copy of MicDrop. In Privacy & Security → Accessibility, remove the old MicDrop entry and add the app you just launched. Then try again.";

pub fn level(config: &Config) -> CleanupLevel {
    match config.cleanup.as_str() {
        "none" => CleanupLevel::None,
        "medium" => CleanupLevel::Medium,
        "high" => CleanupLevel::High,
        _ => CleanupLevel::Light,
    }
}

fn cleanup_ui_value(config: &Config) -> i32 {
    match config.cleanup.as_str() {
        "none" => 1,
        "light" => 2,
        "medium" => 3,
        "high" => 4,
        _ => 3,
    }
}

fn cleanup_name_from_ui(value: i32) -> Option<&'static str> {
    match value {
        1 => Some("none"),
        2 => Some("light"),
        3 => Some("medium"),
        4 => Some("high"),
        _ => None,
    }
}

fn persist_cleanup_level(config: &mut Config, path: &Path, value: i32) -> Result<()> {
    let name = cleanup_name_from_ui(value).context("Cleanup menu sent an invalid level")?;
    let mut persisted = Config::load(path).context("Could not load saved configuration")?;
    persisted.cleanup = name.to_owned();
    persisted
        .save(path)
        .context("Could not save the cleanup setting")?;
    config.cleanup = name.to_owned();
    Ok(())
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

pub fn engine(store: &Store) -> Result<TextEngine> {
    Ok(TextEngine::new(store.vocabulary()?, store.snippets()?))
}

struct Work {
    stream: Option<StreamState>,
    at_pause: bool,
    generation: u64,
    segment_id: u64,
    samples: Vec<f32>,
    pause_ms: u64,
    hotwords: Vec<String>,
    preview_revision: Option<u64>,
    clock_review: bool,
}
enum SttEvent {
    Ready {
        metal: bool,
    },
    Failed(String),
    Text {
        generation: u64,
        segment_id: u64,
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
    edited: Option<String>,
    snippet_expanded: bool,
    unchanged_replacement: bool,
    cleanup_ms: u64,
    started: Instant,
    stopped: bool,
    is_retry: bool,
    started_by_hold: bool,
    retry_source: Option<String>,
    hotwords: Vec<String>,
    clock_review: bool,
    preview_pending: bool,
    stream: Option<LiveStream>,
    last_preview: Instant,
    stop_requested: Option<Instant>,
    live: LiveState,
    cleanup_queued: bool,
    pause_by_segment: HashMap<u64, u32>,
    last_segment_id: Option<u64>,
    auto_pause_segment: Option<u64>,
}

fn should_stop_for_action(action: UserAction, session_started_by_hold: Option<bool>) -> bool {
    match action {
        UserAction::Toggle => session_started_by_hold.is_some(),
        UserAction::Stop => session_started_by_hold == Some(true),
        _ => false,
    }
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

fn should_observe_spoken_corrections(
    is_retry: bool,
    snippet_expanded: bool,
    context: &AppContext,
    write: FinalWrite,
    text: &str,
    delivery_state: Option<recovery::DeliveryState>,
) -> bool {
    !is_retry
        && !snippet_expanded
        && !text.is_empty()
        && !context.preserves_whitespace()
        && matches!(write, FinalWrite::ReplaceLive | FinalWrite::InjectFinal)
        && delivery_state == Some(recovery::DeliveryState::Verified)
}

fn spoken_correction_observations(raw: &str) -> Vec<(String, String)> {
    let corrections = micdrop_text::extract_corrections(raw);
    let mut by_key: HashMap<String, (String, String)> = HashMap::new();
    let mut conflicts = HashSet::new();
    let mut source_keys = HashSet::new();
    let mut normalized_pairs = Vec::new();

    for (spoken, corrected) in corrections {
        let key = spoken.trim().to_lowercase();
        let target_key = corrected.trim().to_lowercase();
        if key.is_empty() || target_key.is_empty() || spoken.trim() == corrected.trim() {
            continue;
        }
        source_keys.insert(key.clone());
        normalized_pairs.push((key.clone(), target_key));
        if let Some((_, existing)) = by_key.get(&key) {
            if existing.trim() != corrected.trim() {
                conflicts.insert(key);
            }
        } else {
            by_key.insert(key, (spoken, corrected));
        }
    }

    // Skip chains because their intermediate values are parser edits, not a
    // stable dictionary choice. Case-only corrections remain valid self-maps.
    let mut chained = HashSet::new();
    for (key, target) in normalized_pairs {
        if key != target && source_keys.contains(&target) {
            chained.insert(key);
            chained.insert(target);
        }
    }

    by_key
        .into_iter()
        .filter(|(key, _)| !conflicts.contains(key) && !chained.contains(key))
        .map(|(_, pair)| pair)
        .collect()
}

fn live_status() -> String {
    "Dictating in the focused field…".into()
}

fn publishable_preview(processed: &micdrop_text::ProcessedText) -> Option<&str> {
    (!processed.snippet_expanded && !processed.text.is_empty()).then_some(processed.text.as_str())
}

/// Context is sampled from the session's frozen AX target. Always apply it to
/// a fresh TextEngine result, never to the previous preview or journal value.
/// Snippets and code/terminal text carry deliberate bytes and bypass rewriting.
fn apply_contextual_dictation(
    target: &TargetSnapshot,
    processed: &mut micdrop_text::ProcessedText,
    context: &AppContext,
) {
    if !should_contextualize(&processed.text, processed.snippet_expanded, context) {
        return;
    }
    if let Some(contextual) = platform::contextual_dictation(target, &processed.text) {
        processed.text = contextual;
    }
}

fn should_contextualize(text: &str, snippet_expanded: bool, context: &AppContext) -> bool {
    !snippet_expanded && !text.is_empty() && !context.preserves_whitespace()
}

const SPEAKING_RMS_THRESHOLD: f32 = 0.012;
const SUCCESS_PHASE_DURATION: Duration = Duration::from_millis(750);
const SUCCESS_HINT_DURATION: Duration = Duration::from_secs(4);
const ACTION_HINT_DURATION: Duration = Duration::from_secs(3);

#[derive(Clone)]
struct ActionHint {
    until: Instant,
}

fn ignored_press_notice(phase: UiPhase) -> platform::Notice {
    let body = match phase {
        UiPhase::Loading => {
            "The speech model is loading. No recording started. Try again when ready."
        }
        UiPhase::Transcribing | UiPhase::Cleaning => {
            "Still finishing the last take. No new recording started."
        }
        _ => "Ready now. Press the shortcut again to dictate.",
    };
    platform::Notice {
        title: "Shortcut received".into(),
        body: body.into(),
        actions: 0,
    }
}

fn presentation_update(state: &UiUpdate, hint: Option<&ActionHint>, now: Instant) -> UiUpdate {
    let mut outgoing = state.clone();
    if state.error.is_none()
        && !state.recording
        && !matches!(
            state.phase,
            UiPhase::Success | UiPhase::LocalSuccess | UiPhase::Copied
        )
        && hint.is_some_and(|hint| now < hint.until)
    {
        outgoing.error = Some(ignored_press_notice(state.phase));
        outgoing.phase = UiPhase::Error;
    }
    outgoing
}

fn should_hint_ignored_press(
    action: &UserAction,
    ready: bool,
    session_stopped: Option<bool>,
) -> bool {
    if !matches!(action, UserAction::Start | UserAction::Toggle) {
        return false;
    }
    if !ready {
        return true;
    }
    session_stopped.unwrap_or_default()
}

fn is_stale_shortcut_press(
    action: &UserAction,
    pressed_at: Option<Instant>,
    cutoff: Option<Instant>,
) -> bool {
    matches!(action, UserAction::Start | UserAction::Toggle)
        && pressed_at
            .zip(cutoff)
            .is_some_and(|(pressed, cutoff)| pressed <= cutoff)
}

fn is_new_take_action(action: &UserAction, ready: bool, session_exists: bool) -> bool {
    matches!(
        action,
        UserAction::Toggle | UserAction::Start | UserAction::Retry
    ) && ready
        && !session_exists
}

fn ui_phase(state: &UiUpdate, ready: bool, cleaning: bool, success: Option<UiPhase>) -> UiPhase {
    if state
        .error
        .as_ref()
        .is_some_and(notice::is_unchanged_replacement_hint)
    {
        success.unwrap_or(UiPhase::Success)
    } else if state.error.is_some() {
        UiPhase::Error
    } else if state.recording {
        if state.rms >= SPEAKING_RMS_THRESHOLD {
            UiPhase::Speaking
        } else {
            UiPhase::Listening
        }
    } else if !ready {
        UiPhase::Loading
    } else if state.busy {
        if cleaning {
            UiPhase::Cleaning
        } else {
            UiPhase::Transcribing
        }
    } else {
        success.unwrap_or(UiPhase::Idle)
    }
}

fn should_show_unchanged_replacement_hint(
    unchanged_replacement: bool,
    verified_original_delivery: bool,
    had_error: bool,
) -> bool {
    unchanged_replacement && verified_original_delivery && !had_error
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
                    phase: UiPhase::Error,
                    error: Some(notice::describe(&format!("{error:#}"))),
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
) -> (
    Arc<micdrop_audio::SharedWorkQueue<Work>>,
    Receiver<SttEvent>,
) {
    let options = recognizer_options(config);
    let work_queue: Arc<micdrop_audio::SharedWorkQueue<Work>> =
        Arc::new(micdrop_audio::SharedWorkQueue::new(16_000_000));
    let worker_queue = work_queue.clone();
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
            let _ = result_tx.send(SttEvent::Ready {
                metal: recognizer.device().starts_with("MTL"),
            });
            while let Some(item) = worker_queue.pop_blocking() {
                let work = item.payload;
                let result = (|| -> Result<_> {
                    if current_hotwords != work.hotwords {
                        recognizer.update_hotwords(&options, &work.hotwords)?;
                        current_hotwords = work.hotwords;
                    }
                    let decode = |pcm: &[f32]| recognizer.transcribe(pcm);
                    let original = match &work.stream {
                        Some(stream) if work.preview_revision.is_some() => {
                            stream.preview(&work.samples, work.at_pause, decode)?
                        }
                        Some(stream) => stream.finalize(&work.samples, decode)?,
                        None => decode(&work.samples)?,
                    };
                    Ok(crate::clock_review::review(
                        original,
                        &work.samples,
                        work.clock_review && work.preview_revision.is_none(),
                        |samples| recognizer.transcribe(samples),
                    ))
                })();
                if result_tx
                    .send(SttEvent::Text {
                        generation: work.generation,
                        segment_id: work.segment_id,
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
    (work_queue, result_rx)
}

fn queue_segment(
    session: &mut Session,
    jobs: &Arc<micdrop_audio::SharedWorkQueue<Work>>,
    segment_id: u64,
    samples: Vec<f32>,
    pause_ms: u64,
) -> bool {
    // Any outstanding preview belongs to this endpoint, never the next one.
    jobs.drop_preview();
    session.preview_pending = false;
    session.pending += 1;
    let weight = samples.len();
    let accepted = jobs.push_final(
        session.generation,
        Work {
            stream: session.stream.as_mut().map(|s| std::mem::take(s).finish()),
            at_pause: false,
            generation: session.generation,
            segment_id,
            samples,
            pause_ms,
            hotwords: session.hotwords.clone(),
            preview_revision: None,
            clock_review: session.clock_review,
        },
        weight,
    );
    if !accepted {
        session.pending = session.pending.saturating_sub(1);
    }
    accepted
}

/// Extend punctuation for a segment whose ASR result already arrived at the
/// 360 ms endpoint. A later silence event changes only the existing terminal
/// comma; it never appends another transcript chunk.
fn update_segment_pause(session: &mut Session, segment_id: u64, duration_ms: u32) -> Result<()> {
    session.pause_by_segment.insert(segment_id, duration_ms);
    if duration_ms < 900
        || session.last_segment_id != Some(segment_id)
        || session.auto_pause_segment != Some(segment_id)
    {
        return Ok(());
    }
    if session.raw.ends_with(',') {
        session.raw.pop();
        session.raw.push('.');
        session.journal.record.raw_text = session.raw.clone();
        session.journal.persist()?;
    }
    Ok(())
}

fn stop_session(
    session: &mut Session,
    jobs: &Arc<micdrop_audio::SharedWorkQueue<Work>>,
) -> Result<()> {
    session.stop_requested.get_or_insert_with(Instant::now);
    jobs.drop_preview();
    let mut capture_error = None;
    let mut queue_failed = false;
    if let Some(microphone) = session.microphone.take() {
        let events = microphone.stop();
        for event in &events {
            if let CaptureEvent::Frame(frame) = event {
                session
                    .journal
                    .append_audio(&frame.samples)
                    .context("Audio recovery write failed while appending captured audio")?;
            }
        }
        for event in events {
            match event {
                CaptureEvent::Frame(frame) => {
                    if queue_failed {
                        continue;
                    }
                    for event in session.segmenter.push_events(&frame.samples) {
                        match event {
                            SegmentEvent::Utterance(utterance) => {
                                session
                                    .pause_by_segment
                                    .insert(utterance.segment_id, utterance.pause_ms);
                                if !queue_segment(
                                    session,
                                    jobs,
                                    utterance.segment_id,
                                    utterance.samples,
                                    utterance.pause_ms as u64,
                                ) {
                                    queue_failed = true;
                                    capture_error.get_or_insert_with(|| {
                                        "Speech work queue is full; recording saved for retry"
                                            .into()
                                    });
                                    break;
                                }
                            }
                            SegmentEvent::Silence {
                                segment_id,
                                duration_ms,
                            } => {
                                update_segment_pause(session, segment_id, duration_ms).context(
                                    "Audio recovery write failed while updating recovery metadata",
                                )?;
                            }
                        }
                    }
                }
                CaptureEvent::Error(error) => {
                    capture_error.get_or_insert(error);
                    queue_failed = true;
                }
                CaptureEvent::Overflow(count) => {
                    capture_error.get_or_insert_with(|| {
                        format!("Microphone lost {count} samples; recording saved for retry")
                    });
                    queue_failed = true;
                }
            }
        }
    }
    if !queue_failed {
        if let Some(tail) = session.segmenter.flush() {
            if !queue_segment(
                session,
                jobs,
                tail.segment_id,
                tail.samples,
                tail.pause_ms as u64,
            ) {
                capture_error.get_or_insert_with(|| {
                    "Speech work queue is full; recording saved for retry".into()
                });
            }
        }
    }
    session.stopped = true;
    session
        .journal
        .stop()
        .context("Audio recovery write failed while closing the journal")?;
    if let Some(error) = capture_error {
        anyhow::bail!(error);
    }
    Ok(())
}

/// Stop capture after a fault and append every frame already buffered by the
/// microphone. This path deliberately does not segment or enqueue speech work.
fn drain_capture_to_recovery(session: &mut Session) -> Result<()> {
    if let Some(microphone) = session.microphone.take() {
        append_frames_to_recovery(&mut session.journal, microphone.stop())?;
    }
    session.stopped = true;
    Ok(())
}

fn append_frames_to_recovery(
    journal: &mut Journal,
    events: impl IntoIterator<Item = CaptureEvent>,
) -> Result<()> {
    for event in events {
        if let CaptureEvent::Frame(frame) = event {
            journal.append_audio(&frame.samples)?;
        }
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
    let (work_queue, stt_rx) = start_stt(&config, hotwords(&store, &config)?);
    let mut state = UiUpdate {
        phase: UiPhase::Loading,
        busy: true,
        opacity: Some(config.overlay_opacity),
        cleanup_level: Some(cleanup_ui_value(&config)),
        transcript: Some("Loading local speech model…".into()),
        ..Default::default()
    };
    ui.send(state.clone())?;
    let mut ready = false;
    let mut metal = false;
    let mut session: Option<Session> = None;
    let mut generation = 0;
    let mut last_text = recovery::list(&recovery_dir)?
        .into_iter()
        .find(|r| !r.final_text.is_empty())
        .map(|r| r.final_text)
        .unwrap_or_default();
    let mut last_ui = Instant::now();
    let mut success_until = None;
    let mut action_hint: Option<ActionHint> = None;
    let mut completed_take_cutoff: Option<Instant> = None;
    let mut prompted_for_accessibility = false;
    let mut last_permission_check = Instant::now();
    loop {
        let mut failure = None;
        // A granted permission should clear the stale denial without restarting
        // the speech model. Never re-prompt from this passive readiness check.
        if prompted_for_accessibility
            && session.is_none()
            && last_permission_check.elapsed() >= Duration::from_secs(1)
        {
            last_permission_check = Instant::now();
            if platform::accessibility_granted(false) {
                prompted_for_accessibility = false;
                if state.error.as_ref() == Some(&notice::describe(ACCESSIBILITY_GUIDANCE)) {
                    state.error = None;
                    state.transcript =
                        Some("Accessibility ready. Focus a text field to dictate.".into());
                }
            }
        }
        while let Ok(queued_action) = actions.try_recv() {
            let (action, pressed_at) = queued_action.into_timed_action();
            let finishing_press =
                is_stale_shortcut_press(&action, pressed_at, completed_take_cutoff);
            if finishing_press {
                action_hint = Some(ActionHint {
                    until: Instant::now() + ACTION_HINT_DURATION,
                });
                continue;
            }
            if should_hint_ignored_press(
                &action,
                ready,
                session.as_ref().map(|active| active.stopped),
            ) {
                action_hint = Some(ActionHint {
                    until: Instant::now() + ACTION_HINT_DURATION,
                });
            } else if matches!(action, UserAction::Cancel)
                || is_new_take_action(&action, ready, session.is_some())
                || matches!(action, UserAction::Toggle | UserAction::Stop)
                    && should_stop_for_action(
                        action.clone(),
                        session.as_ref().map(|active| active.started_by_hold),
                    )
                    && session.as_ref().is_some_and(|active| !active.stopped)
            {
                action_hint = None;
            }
            match action {
                UserAction::Quit => {
                    if let Some(mut active) = session.take() {
                        let _ = stop_session(&mut active, &work_queue);
                        work_queue.stop(active.generation);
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
                    work_queue.close();
                    return Ok(());
                }
                UserAction::Cancel => {
                    let Some(mut active) = session.take() else {
                        continue;
                    };
                    let _ = stop_session(&mut active, &work_queue);
                    work_queue.stop(active.generation);
                    let mut unsafe_to_retry = active.live == LiveState::Blocked;
                    if active.live == LiveState::Active {
                        if platform::cancel_live_text(&active.target).is_err() {
                            unsafe_to_retry = true;
                            active.journal.disable_auto_retry()?;
                        } else {
                            active.journal.enable_auto_retry()?;
                        }
                    }
                    active.journal.fail(if unsafe_to_retry {
                        "Cancelled. A live draft may remain in the original field."
                    } else {
                        "Dictation cancelled"
                    })?;
                    let record = &active.journal.record;
                    state.error = Some(if unsafe_to_retry {
                        notice::delivery("live_accessibility", false, "A live draft may remain")
                    } else if record.needs_retry() {
                        platform::Notice {
                            title: "Dictation cancelled".into(),
                            body: "Audio saved. Focus a text field and choose Retry to transcribe it again.".into(),
                            actions: notice::RETRY,
                        }
                    } else {
                        platform::Notice {
                            title: "Dictation cancelled".into(),
                            body: "Use the selected shortcut to start another dictation.".into(),
                            actions: 0,
                        }
                    });
                    state.recording = false;
                    state.busy = false;
                    state.rms = 0.0;
                }
                UserAction::Copy => {
                    if last_text.is_empty() {
                        state.error = Some(platform::Notice {
                            title: "Nothing to copy".into(),
                            body: "Open History to look for a saved transcript.".into(),
                            actions: notice::HISTORY,
                        });
                    } else if let Err(error) = platform::copy_to_clipboard(&last_text) {
                        state.error = Some(notice::describe(&error.to_string()));
                    } else if session.is_none() {
                        state.error = None;
                        state.transcript = Some("Paste the copied text where you need it.".into());
                        success_until = Some((
                            Instant::now() + Duration::from_millis(1200),
                            UiPhase::Copied,
                        ));
                    }
                }
                UserAction::SetOpacity(opacity) => {
                    config.overlay_opacity = opacity.clamp(0.2, 1.0);
                    if let Err(error) = config.save(&config_path) {
                        state.error = Some(notice::describe(&format!(
                            "Could not save opacity: {error}"
                        )));
                    }
                    state.opacity = Some(config.overlay_opacity);
                }
                UserAction::SetCleanupLevel(value) => {
                    if !ready || session.is_some() || state.busy || state.recording {
                        continue;
                    }
                    if persist_cleanup_level(&mut config, &config_path, value).is_err() {
                        state.error = Some(platform::Notice {
                            title: "Cleanup setting not saved".into(),
                            body: "Check that config.toml is valid and writable. The previous setting remains active.".into(),
                            actions: 0,
                        });
                    } else {
                        if state
                            .error
                            .as_ref()
                            .is_some_and(|notice| notice.title == "Cleanup setting not saved")
                        {
                            state.error = None;
                        }
                        state.cleanup_level = Some(value);
                    }
                }
                UserAction::DeleteWord => {
                    if let Err(error) =
                        platform::snapshot_focus().and_then(|target| platform::delete_word(&target))
                    {
                        state.error = Some(notice::describe(&error.to_string()));
                    }
                }
                action @ (UserAction::Toggle | UserAction::Stop)
                    if should_stop_for_action(
                        action.clone(),
                        session.as_ref().map(|active| active.started_by_hold),
                    ) =>
                {
                    if let Some(active) = session.as_mut().filter(|s| !s.stopped) {
                        if let Err(error) = stop_session(active, &work_queue) {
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
                            anyhow::bail!(ACCESSIBILITY_GUIDANCE);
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
                        let clock_review = crate::clock_review::enabled(
                            &config.backend,
                            &config.cleanup,
                            &context,
                            true,
                        );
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
                            snippet_expanded: false,
                            unchanged_replacement: false,
                            cleanup_ms: 0,
                            started: Instant::now(),
                            stopped: false,
                            is_retry: retry,
                            started_by_hold: matches!(action, UserAction::Start),
                            retry_source: retry_audio.as_ref().map(|(id, _)| id.clone()),
                            hotwords: hotwords(&store, &config)?,
                            clock_review,
                            preview_pending: false,
                            stream: (metal && !retry).then(LiveStream::default),
                            last_preview: Instant::now(),
                            stop_requested: None,
                            live: LiveState::Pending,
                            cleanup_queued: false,
                            pause_by_segment: HashMap::new(),
                            last_segment_id: None,
                            auto_pause_segment: None,
                        };
                        if let Some((_, audio)) = retry_audio {
                            active.journal.append_audio(&audio)?;
                            for chunk in audio.chunks(1600) {
                                for event in active.segmenter.push_events(chunk) {
                                    match event {
                                        SegmentEvent::Utterance(utterance) => {
                                            update_segment_pause(
                                                &mut active,
                                                utterance.segment_id,
                                                utterance.pause_ms,
                                            )?;
                                            if !queue_segment(
                                                &mut active,
                                                &work_queue,
                                                utterance.segment_id,
                                                utterance.samples,
                                                utterance.pause_ms as u64,
                                            ) {
                                                anyhow::bail!("Speech work queue is full; recording saved for retry");
                                            }
                                        }
                                        SegmentEvent::Silence {
                                            segment_id,
                                            duration_ms,
                                        } => {
                                            update_segment_pause(
                                                &mut active,
                                                segment_id,
                                                duration_ms,
                                            )?;
                                        }
                                    }
                                }
                            }
                            stop_session(&mut active, &work_queue)?;
                        }
                        Ok(active)
                    })();
                    match start {
                        Ok(active) => {
                            state = UiUpdate {
                                recording: !active.stopped,
                                busy: active.stopped,
                                opacity: Some(config.overlay_opacity),
                                cleanup_level: Some(cleanup_ui_value(&config)),
                                transcript: Some(String::new()),
                                ..Default::default()
                            };
                            success_until = None;
                            session = Some(active);
                        }
                        Err(error) => {
                            state.error = Some(notice::describe(&format!("{error:#}")));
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
            let mut events = events.into_iter();
            while let Some(event) = events.next() {
                match event {
                    CaptureEvent::Frame(frame) => {
                        state.rms = frame.rms;
                        if let Err(error) = active.journal.append_audio(&frame.samples) {
                            failure = Some(format!("Audio recovery write failed: {error}"));
                            break;
                        }
                        for event in active.segmenter.push_events(&frame.samples) {
                            match event {
                                SegmentEvent::Utterance(utterance) => {
                                    if let Err(error) = update_segment_pause(
                                        active,
                                        utterance.segment_id,
                                        utterance.pause_ms,
                                    ) {
                                        failure = Some(error.to_string());
                                        break;
                                    }
                                    if !queue_segment(
                                        active,
                                        &work_queue,
                                        utterance.segment_id,
                                        utterance.samples,
                                        utterance.pause_ms as u64,
                                    ) {
                                        failure = Some(
                                            "Speech work queue is full; recording saved for retry"
                                                .into(),
                                        );
                                        break;
                                    }
                                }
                                SegmentEvent::Silence {
                                    segment_id,
                                    duration_ms,
                                } => {
                                    if let Err(error) =
                                        update_segment_pause(active, segment_id, duration_ms)
                                    {
                                        failure = Some(format!(
                                            "Audio recovery write failed while updating recovery metadata: {error:#}"
                                        ));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    CaptureEvent::Error(error) => {
                        failure = Some(error);
                    }
                    CaptureEvent::Overflow(count) => {
                        failure = Some(format!(
                            "Microphone lost {count} samples; recording saved for retry"
                        ));
                    }
                }
                if failure.is_some() {
                    if let Err(error) = append_frames_to_recovery(&mut active.journal, events) {
                        failure = Some(format!(
                            "{}; Audio recovery write failed: {error:#}",
                            failure.as_deref().unwrap_or("Capture failed")
                        ));
                    }
                    break;
                }
            }
            state.elapsed_seconds = if active.stopped {
                active.journal.record.audio_seconds
            } else {
                active.started.elapsed().as_secs_f64()
            };
            if failure.is_none()
                && !active.stopped
                && active.started.elapsed().as_secs() >= config.max_recording_seconds
            {
                if let Err(error) = stop_session(active, &work_queue) {
                    failure = Some(error.to_string());
                }
                state.recording = false;
                state.busy = true;
            }
            if failure.is_none()
                && !active.stopped
                && active.pending == 0
                && !active.preview_pending
            {
                let elapsed = active.last_preview.elapsed();
                let send = |stream, samples: Vec<f32>, at_pause| {
                    let weight = samples.len();
                    let work = Work {
                        stream,
                        at_pause,
                        generation: active.generation,
                        segment_id: active.segmenter.current_id(),
                        samples,
                        pause_ms: 0,
                        hotwords: active.hotwords.clone(),
                        preview_revision: Some(active.revision),
                        clock_review: false,
                    };
                    work_queue.replace_preview(active.generation, work, weight)
                };
                let sent = if let Some(stream) = active.stream.as_mut() {
                    active
                        .segmenter
                        .preview_frames()
                        .is_some_and(|(pcm, pause)| {
                            stream.due(elapsed, pause)
                                && stream
                                    .enqueue(pcm, |state, delta| send(Some(state), delta, pause))
                        })
                } else {
                    elapsed >= Duration::from_millis(700)
                        && active
                            .segmenter
                            .preview()
                            .is_some_and(|pcm| send(None, pcm, false))
                };
                if sent {
                    active.preview_pending = true;
                    active.last_preview = Instant::now();
                }
            }
        }

        while failure.is_none() {
            let Ok(event) = stt_rx.try_recv() else {
                break;
            };
            match event {
                SttEvent::Ready { metal: accelerated } => {
                    metal = accelerated;
                    ready = true;
                    state.busy = false;
                    state.transcript = Some("Ready to dictate".into());
                    let saved = recovery::list(&recovery_dir)?;
                    // An old failed paste in History is not a new incident.
                    // Only announce the latest interrupted session at startup.
                    if let Some(row) = saved
                        .first()
                        .filter(|r| matches!(r.status.as_str(), "recording" | "processing"))
                    {
                        state.error = Some(if row.needs_retry() {
                            platform::Notice {
                                title: "Dictation interrupted".into(),
                                body: "Audio saved. Focus a text field and choose Retry to finish transcribing.".into(),
                                actions: notice::RETRY | notice::HISTORY,
                            }
                        } else {
                            platform::Notice {
                                title: "Dictation interrupted".into(),
                                body: "Check the original field before copying any saved text from History.".into(),
                                actions: notice::HISTORY,
                            }
                        });
                    }
                }
                SttEvent::Failed(error) => {
                    state.busy = false;
                    state.error = Some(notice::describe(&error));
                }
                SttEvent::Text {
                    generation: id,
                    segment_id,
                    result,
                    pause_ms: reported_pause_ms,
                    preview_revision,
                } => {
                    if let Some(active) = session.as_mut().filter(|s| s.generation == id) {
                        if let Some(revision) = preview_revision {
                            if segment_id != active.segmenter.current_id() {
                                continue;
                            }
                            active.preview_pending = false;
                            if !active.stopped && active.revision == revision {
                                if let Ok(transcript) = result {
                                    let mut partial = active.raw.clone();
                                    append_transcript(&mut partial, &transcript.text, 0);
                                    if micdrop_text::hold_edit_preview(&partial, active.raw.len()) {
                                        continue;
                                    }
                                    let mut processed = text_engine.process(
                                        &partial,
                                        level(&config),
                                        &active.context,
                                    );
                                    apply_contextual_dictation(
                                        &active.target,
                                        &mut processed,
                                        &active.context,
                                    );
                                    active.journal.record.raw_text = active.raw.clone();
                                    let Some(preview_text) = publishable_preview(&processed) else {
                                        active.journal.persist()?;
                                        continue;
                                    };
                                    if active.journal.record.final_text == preview_text {
                                        continue;
                                    }
                                    last_text = preview_text.to_owned();
                                    // Keep the current draft copyable after a crash, including
                                    // sessions where live insertion is later blocked.
                                    active.journal.record.final_text = preview_text.to_owned();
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
                                                preview_text,
                                            ) {
                                                Ok(platform::LiveUpdate::Applied) => {
                                                    active.live = LiveState::Active;
                                                    state.transcript = Some(live_status());
                                                }
                                                Ok(platform::LiveUpdate::Unsupported) => {
                                                    active.live = LiveState::Unsupported;
                                                    active.journal.enable_auto_retry()?;
                                                    state.transcript =
                                                        Some(preview_text.to_owned());
                                                }
                                                Err(error) => {
                                                    active.live = LiveState::Blocked;
                                                    let _ = active.journal.disable_auto_retry();
                                                    state.transcript = Some("Automatic insertion paused. Use Copy to preserve the transcript.".into());
                                                    state.error =
                                                        Some(notice::describe(&error.to_string()));
                                                }
                                            }
                                        }
                                        LiveState::Unsupported => {
                                            state.transcript = Some(preview_text.to_owned())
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
                                let pause_ms = active
                                    .pause_by_segment
                                    .get(&segment_id)
                                    .copied()
                                    .unwrap_or(reported_pause_ms as u32)
                                    as u64;
                                active.journal.record.stt_ms += transcript.inference_ms;
                                if !transcript.text.trim().is_empty() {
                                    let source_text = transcript.text.trim();
                                    active.auto_pause_segment = if should_auto_pause(
                                        pause_ms,
                                        active.context.preserves_whitespace(),
                                        config.cleanup == "none",
                                        source_text,
                                    ) {
                                        Some(segment_id)
                                    } else {
                                        None
                                    };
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
                                    active.last_segment_id = Some(segment_id);
                                    // Final delivery immediately below will check the live
                                    // range and write once. Avoid a second provisional edit.
                                    if active.stopped && active.live != LiveState::Pending {
                                        active.journal.record.raw_text = active.raw.clone();
                                        continue;
                                    }
                                    if micdrop_text::hold_edit_preview(
                                        &active.raw,
                                        active.raw.len(),
                                    ) {
                                        active.journal.record.raw_text = active.raw.clone();
                                        active.journal.persist()?;
                                        continue;
                                    }
                                    let mut processed = text_engine.process(
                                        &active.raw,
                                        level(&config),
                                        &active.context,
                                    );
                                    apply_contextual_dictation(
                                        &active.target,
                                        &mut processed,
                                        &active.context,
                                    );
                                    active.journal.record.raw_text = active.raw.clone();
                                    let Some(preview_text) = publishable_preview(&processed) else {
                                        active.journal.persist()?;
                                        continue;
                                    };
                                    last_text = preview_text.to_owned();
                                    active.journal.record.final_text = preview_text.to_owned();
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
                                                preview_text,
                                            ) {
                                                Ok(platform::LiveUpdate::Applied) => {
                                                    active.live = LiveState::Active;
                                                    state.transcript = Some(live_status());
                                                }
                                                Ok(platform::LiveUpdate::Unsupported) => {
                                                    active.live = LiveState::Unsupported;
                                                    active.journal.enable_auto_retry()?;
                                                    state.transcript =
                                                        Some(preview_text.to_owned());
                                                }
                                                Err(error) => {
                                                    active.live = LiveState::Blocked;
                                                    let _ = active.journal.disable_auto_retry();
                                                    state.transcript = Some("Automatic insertion paused. Use Copy to preserve the transcript.".into());
                                                    state.error =
                                                        Some(notice::describe(&error.to_string()));
                                                }
                                            }
                                        }
                                        LiveState::Unsupported => {
                                            state.transcript = Some(preview_text.to_owned())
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
            if failure.is_some() {
                break;
            }
        }
        if let Some(error) = failure {
            let mut reported_error = notice::describe(&error);
            if let Some(mut active) = session.take() {
                let drain_result = drain_capture_to_recovery(&mut active);
                work_queue.stop(active.generation);
                let mut recovery_errors = Vec::new();
                if let Err(drain) = drain_result {
                    recovery_errors.push(format!(
                        "Audio recovery write failed while draining capture: {drain:#}"
                    ));
                }
                let mut rollback_error = None;
                match platform::cancel_live_text(&active.target) {
                    Ok(()) => {
                        if active.live == LiveState::Active {
                            if let Err(persist) = active.journal.enable_auto_retry() {
                                recovery_errors.push(format!(
                                    "Audio recovery write failed while saving rollback status: {persist:#}"
                                ));
                            }
                        }
                    }
                    Err(rollback) => {
                        if let Err(persist) = active.journal.disable_auto_retry() {
                            recovery_errors.push(format!(
                                "Audio recovery write failed while saving unsafe rollback status: {persist:#}"
                            ));
                        }
                        rollback_error = Some(rollback.to_string());
                    }
                }
                let mut failure_message = error.clone();
                if let Some(rollback) = rollback_error.as_deref() {
                    failure_message.push_str(&format!(
                        "; live draft may remain because restoration was unsafe: {rollback}"
                    ));
                } else if active.live == LiveState::Blocked {
                    failure_message.push_str("; live draft may remain because the field changed");
                }
                if !recovery_errors.is_empty() {
                    failure_message.push_str("; ");
                    failure_message.push_str(&recovery_errors.join("; "));
                }
                if let Err(close_error) = active.journal.fail(&failure_message) {
                    let close_error = format!(
                        "Audio recovery write failed while closing the journal: {close_error:#}"
                    );
                    recovery_errors.push(close_error.clone());
                    failure_message.push_str("; ");
                    failure_message.push_str(&close_error);
                }
                let saved = recovery_errors.is_empty()
                    && rollback_error.is_none()
                    && !error.contains("Audio recovery write failed");
                reported_error = notice::session_failure(
                    &failure_message,
                    saved && active.journal.record.needs_retry(),
                    !active.journal.record.final_text.is_empty(),
                );
            }
            work_queue.stop(generation);
            state.error = Some(reported_error);
            state.recording = false;
            state.busy = false;
            state.rms = 0.0;
        }

        // Finalize the stopped transcript locally after all recognition work has completed.
        if let Some(active) = session
            .as_mut()
            .filter(|s| s.stopped && s.pending == 0 && s.revision > 0 && !s.cleanup_queued)
        {
            let cleanup_started = Instant::now();
            let mut processed = text_engine.process(&active.raw, level(&config), &active.context);
            apply_contextual_dictation(&active.target, &mut processed, &active.context);
            active.cleanup_ms = cleanup_started.elapsed().as_millis() as u64;
            active.cleanup_queued = true;
            if active.live != LiveState::Active && active.live != LiveState::Blocked {
                state.transcript = Some(processed.text.clone());
            }
            active.snippet_expanded = processed.snippet_expanded;
            active.unchanged_replacement = processed.unchanged_replacement;
            active.edited = Some(processed.text);
        }

        let finished = session.as_ref().is_some_and(|active| {
            active.stopped
                && active.pending == 0
                && (active.revision == 0 || active.edited.is_some())
        });
        if finished {
            let mut active = session.take().unwrap();
            let text = if let Some(text) = active.edited {
                active.journal.record.cleanup_ms = active.cleanup_ms;
                active.journal.record.used_llm = false;
                active.journal.record.cleanup_fallback = None;
                text
            } else {
                String::new()
            };
            if !text.is_empty() {
                last_text = text.clone();
            }
            active.journal.record.final_text = text.clone();
            let final_write = final_write(active.live, &text);
            let result = if matches!(
                final_write,
                FinalWrite::ReplaceLive | FinalWrite::InjectFinal
            ) {
                let receipt = crate::delivery::deliver_journal(
                    &mut active.journal,
                    &recovery_dir,
                    active.retry_source.as_deref(),
                    &text,
                    || match final_write {
                        FinalWrite::InjectFinal => platform::deliver_text(&active.target, &text),
                        _ => match platform::replace_live_text(&active.target, &text) {
                            Ok(platform::LiveUpdate::Applied) => platform::DeliveryReceipt {
                                outcome: platform::DeliveryOutcome::Verified,
                                method: platform::DeliveryMethod::Accessibility,
                                message: None,
                            },
                            result => platform::DeliveryReceipt {
                                // A live range may already exist. No fallback or retry is safe.
                                outcome: platform::DeliveryOutcome::PartialOrAmbiguous,
                                method: platform::DeliveryMethod::Accessibility,
                                message: Some(match result {
                                    Err(error) => error.to_string(),
                                    _ => "The focused field stopped supporting its live text range"
                                        .into(),
                                }),
                            },
                        },
                    },
                );
                match receipt {
                    Ok(receipt) if receipt.is_verified() => Ok(()),
                    Ok(receipt) => Err(anyhow::anyhow!(receipt.message.unwrap_or_else(
                        || format!("Delivery could not be verified ({:?})", receipt.outcome)
                    ))),
                    Err(error) => {
                        active.journal.record.auto_retry_allowed = false;
                        Err(error.context("Delivery status could not be saved; use Copy and check the destination before pasting"))
                    }
                }
            } else {
                match final_write {
                    FinalWrite::RestoreLive => platform::cancel_live_text(&active.target),
                    FinalWrite::Skip if active.live == LiveState::Blocked => Err(anyhow::anyhow!(
                        "Automatic insertion was stopped after the field changed; the transcript was saved for Copy only"
                    )),
                    _ => Ok(()),
                }
            };
            let delivered = result.is_ok();
            match result {
                Ok(()) => {
                    active.journal.record.stop_to_insert_ms = active
                        .stop_requested
                        .map(|time| time.elapsed().as_millis() as u64);
                    active.journal.complete(&text, config.retain_audio)?;
                    let verified_original_delivery = should_observe_spoken_corrections(
                        active.is_retry,
                        active.snippet_expanded,
                        &active.context,
                        final_write,
                        &text,
                        active
                            .journal
                            .record
                            .delivery
                            .as_ref()
                            .map(|attempt| attempt.state.clone()),
                    );
                    if verified_original_delivery {
                        for (spoken, corrected) in spoken_correction_observations(&active.raw) {
                            // Learning is noncritical. A store error must never
                            // alter a completed delivery or expose transcript text.
                            let _ = store.learn_verified_replacement(&spoken, &corrected);
                        }
                    }
                    // A silent retry must leave the original audio available.
                    if let Some(id) = active.retry_source.filter(|_| !text.is_empty()) {
                        recovery::mark_recovered(&recovery_dir, &id, &text, config.retain_audio)?;
                    }
                    let show_replacement_hint = should_show_unchanged_replacement_hint(
                        active.unchanged_replacement,
                        verified_original_delivery,
                        state.error.is_some(),
                    );
                    state.error = if text.is_empty() {
                        Some(notice::describe("No speech detected"))
                    } else if show_replacement_hint {
                        Some(notice::unchanged_replacement_hint())
                    } else {
                        None
                    };
                }
                Err(error) => {
                    let saved = active.journal.fail(error.to_string()).is_ok();
                    let record = &active.journal.record;
                    let method = record
                        .delivery
                        .as_ref()
                        .map_or("none", |attempt| attempt.method.as_str());
                    let mut problem =
                        notice::delivery(method, saved && record.needs_retry(), &error.to_string());
                    if !saved {
                        problem.title = "Couldn’t save dictation".into();
                        problem.body = "Check the field first. Copy the transcript now if anything is missing.".into();
                        problem.actions = notice::COPY;
                    }
                    if text.is_empty() {
                        problem = platform::Notice {
                            title: "Check the original field".into(),
                            body: "A partial draft may remain. Check it before starting a new dictation.".into(),
                            actions: notice::HISTORY,
                        };
                    }
                    state.error = Some(problem);
                }
            }
            state.recording = false;
            state.busy = false;
            state.rms = 0.0;
            let verified = delivered
                && !text.is_empty()
                && (state.error.is_none()
                    || state
                        .error
                        .as_ref()
                        .is_some_and(notice::is_unchanged_replacement_hint))
                && matches!(
                    final_write,
                    FinalWrite::ReplaceLive | FinalWrite::InjectFinal
                );
            let hint_active = state
                .error
                .as_ref()
                .is_some_and(notice::is_unchanged_replacement_hint);
            success_until = verified.then(|| {
                (
                    Instant::now()
                        + if hint_active {
                            SUCCESS_HINT_DURATION
                        } else {
                            SUCCESS_PHASE_DURATION
                        },
                    UiPhase::Success,
                )
            });
            state.transcript = Some(if text.is_empty() {
                "No speech detected".into()
            } else if delivered && final_write == FinalWrite::ReplaceLive {
                "Dictation complete in the focused field.".into()
            } else {
                text
            });
            completed_take_cutoff = Some(Instant::now());
        }
        if state
            .error
            .as_ref()
            .is_some_and(notice::is_unchanged_replacement_hint)
            && success_until.is_some_and(|(until, _)| Instant::now() >= until)
        {
            state.error = None;
            success_until = None;
        }
        if last_ui.elapsed() >= Duration::from_millis(50) {
            state.phase = ui_phase(
                &state,
                ready,
                session.as_ref().is_some_and(|s| s.cleanup_queued),
                success_until
                    .filter(|(until, _)| Instant::now() < *until)
                    .map(|(_, phase)| phase),
            );
            let outgoing = presentation_update(&state, action_hint.as_ref(), Instant::now());
            if ui.send(outgoing).is_err() {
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

fn should_auto_pause(
    pause_ms: u64,
    preserves_whitespace: bool,
    cleanup_none: bool,
    text: &str,
) -> bool {
    !preserves_whitespace
        && !cleanup_none
        && (350..900).contains(&pause_ms)
        && !text.ends_with(['.', '!', '?', ',', ':', ';', '。', '！', '？'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contextual_dictation_skips_exact_and_whitespace_sensitive_text() {
        let prose = AppContext::default();
        assert!(should_contextualize("hello", false, &prose));
        assert!(!should_contextualize("", false, &prose));
        assert!(!should_contextualize("literal", true, &prose));

        for bundle_id in [
            "com.apple.Terminal",
            "com.microsoft.VSCode",
            "com.apple.dt.Xcode",
        ] {
            let code = AppContext {
                bundle_id: bundle_id.into(),
                window_title: String::new(),
            };
            assert!(!should_contextualize("let x = 1", false, &code));
        }
    }

    fn capture_frame(samples: Vec<f32>) -> CaptureEvent {
        CaptureEvent::Frame(micdrop_audio::AudioFrame {
            rms: 0.0,
            samples,
            captured_at: Instant::now(),
        })
    }

    #[test]
    fn capture_fault_drain_keeps_frames_after_the_fault_once() -> Result<()> {
        let root = std::env::temp_dir().join(format!("micdrop-drain-{}", uuid::Uuid::new_v4()));
        let mut journal = Journal::create(&root)?;
        append_frames_to_recovery(
            &mut journal,
            vec![
                capture_frame(vec![0.1; 160]),
                CaptureEvent::Error("synthetic capture fault".into()),
                capture_frame(vec![0.2; 320]),
                CaptureEvent::Overflow(7),
                capture_frame(vec![0.3; 80]),
            ],
        )?;
        assert!((journal.record.audio_seconds - 560.0 / 16_000.0).abs() < f64::EPSILON);
        let id = journal.record.id.clone();
        journal.fail("synthetic capture fault")?;
        let audio = micdrop_audio::read_wav(recovery::audio_path(&root, &id)?)?;
        assert_eq!(audio.len(), 560);
        drop(journal);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn cleanup_menu_saves_only_the_fresh_disk_setting() -> Result<()> {
        let root =
            std::env::temp_dir().join(format!("micdrop-cleanup-ui-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root)?;
        let path = root.join("config.toml");
        let persisted_model = root.join("saved-model");
        Config {
            model_dir: persisted_model.clone(),
            cleanup: "light".into(),
            ..Config::default()
        }
        .save(&path)?;
        let mut runtime = Config {
            model_dir: root.join("transient-cli-model"),
            cleanup: "medium".into(),
            ..Config::default()
        };
        persist_cleanup_level(&mut runtime, &path, 4)?;
        assert_eq!(runtime.cleanup, "high");
        assert!(runtime.model_dir.ends_with("transient-cli-model"));
        let saved = Config::load(&path)?;
        assert_eq!(saved.cleanup, "high");
        assert_eq!(saved.model_dir, persisted_model);

        let before_invalid = std::fs::read(&path)?;
        for invalid in [0, 5, -1] {
            assert!(persist_cleanup_level(&mut runtime, &path, invalid).is_err());
            assert_eq!(runtime.cleanup, "high");
            assert_eq!(std::fs::read(&path)?, before_invalid);
        }

        let blocked_parent = root.join("not-a-directory");
        std::fs::write(&blocked_parent, "block")?;
        let save_failure = blocked_parent.join("config.toml");
        assert!(persist_cleanup_level(&mut runtime, &save_failure, 1).is_err());
        assert_eq!(runtime.cleanup, "high");

        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn cleanup_menu_value_mapping_matches_the_native_contract() {
        for (name, value) in [("none", 1), ("light", 2), ("medium", 3), ("high", 4)] {
            assert_eq!(cleanup_name_from_ui(value), Some(name));
            assert_eq!(
                cleanup_ui_value(&Config {
                    cleanup: name.into(),
                    ..Config::default()
                }),
                value
            );
        }
        for invalid in [0, 5, -1] {
            assert_eq!(cleanup_name_from_ui(invalid), None);
        }
    }

    #[test]
    fn snippet_expansions_are_hidden_from_previews_but_keep_exact_final_bytes() {
        let body = "\n  let value = 1;  \n\n";
        let engine = TextEngine::new(
            Vec::new(),
            vec![micdrop_text::Snippet {
                trigger: "signature".into(),
                body: body.into(),
            }],
        );
        for command in [
            "insert snippet signature",
            "insert snippet signature end snippet",
        ] {
            let processed = engine.process(command, CleanupLevel::Light, &AppContext::default());
            assert!(processed.snippet_expanded);
            assert_eq!(processed.text, body);
            assert_eq!(publishable_preview(&processed), None);
        }

        let ordinary = engine.process("hello there", CleanupLevel::Light, &AppContext::default());
        assert_eq!(publishable_preview(&ordinary), Some(ordinary.text.as_str()));
    }

    #[test]
    fn spoken_suggestion_observations_are_unique_and_skip_conflicts_or_chains() {
        assert_eq!(
            spoken_correction_observations("Meet sam. replace sam with Sam."),
            vec![("sam".into(), "Sam".into())]
        );
        assert!(spoken_correction_observations(
            "Meet Sam. replace Sam with Samantha. replace Samantha with Emma."
        )
        .is_empty());
        assert!(spoken_correction_observations(
            "Meet Friday. replace Friday with Thursday. replace Thursday with Friday."
        )
        .is_empty());
        assert!(spoken_correction_observations(
            "Meet sam. replace sam with Sam. replace Sam with Samuel."
        )
        .is_empty());
        assert!(spoken_correction_observations("Meet sam. replace sam with sam.").is_empty());
    }

    #[test]
    fn correction_observation_gate_requires_verified_original_prose_delivery() {
        let prose = AppContext::default();
        let verified = Some(recovery::DeliveryState::Verified);
        let eligible = |retry, snippet, context: &AppContext, write, text, state| {
            should_observe_spoken_corrections(retry, snippet, context, write, text, state)
        };
        assert!(eligible(
            false,
            false,
            &prose,
            FinalWrite::InjectFinal,
            "corrected text",
            verified.clone()
        ));
        assert!(!eligible(
            false,
            false,
            &prose,
            FinalWrite::InjectFinal,
            "corrected text",
            Some(recovery::DeliveryState::AttemptedUnverified)
        ));
        assert!(!eligible(
            true,
            false,
            &prose,
            FinalWrite::InjectFinal,
            "corrected text",
            verified.clone()
        ));
        assert!(!eligible(
            false,
            true,
            &prose,
            FinalWrite::InjectFinal,
            "corrected text",
            verified.clone()
        ));
        for bundle in ["com.apple.Terminal", "com.todesktop.cursor"] {
            let context = AppContext {
                bundle_id: bundle.into(),
                window_title: String::new(),
            };
            assert!(!eligible(
                false,
                false,
                &context,
                FinalWrite::InjectFinal,
                "corrected text",
                verified.clone()
            ));
        }
        assert!(!eligible(
            false,
            false,
            &prose,
            FinalWrite::Skip,
            "corrected text",
            verified.clone()
        ));
        assert!(!eligible(
            false,
            false,
            &prose,
            FinalWrite::RestoreLive,
            "",
            verified
        ));
    }

    #[test]
    fn repeated_voice_corrections_reach_next_session_and_respect_manual_choices() -> Result<()> {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = root.join("dictionary.sqlite");
        let store = Store::open(&path)?;
        let raw = "Call Sarah. Replace Sarah with spelled S-A-R-A.";
        for n in 1..=3 {
            let pairs = spoken_correction_observations(raw);
            assert_eq!(pairs.len(), 1);
            for (spoken, corrected) in pairs {
                assert_eq!(
                    store.learn_verified_replacement(&spoken, &corrected)?,
                    n == 3
                );
            }
        }
        drop(store);
        let store = Store::open(&path)?;
        assert_eq!(
            engine(&store)?
                .process(
                    "Call Sarah.",
                    micdrop_text::CleanupLevel::Medium,
                    &AppContext::default()
                )
                .text,
            "Call Sara."
        );
        assert!(hotwords(&store, &Config::default())?.contains(&"Sara".into()));
        assert!(store.suggestions()?.is_empty());
        store.remove_vocabulary("Sarah")?;
        assert!(!store.learn_verified_replacement("Sarah", "Sara")?);
        store.set_vocabulary("Sarah", "Saira")?;
        for _ in 0..3 {
            assert!(!store.learn_verified_replacement("Sarah", "Sara")?);
            assert!(!store.learn_verified_replacement("Monday", "Wednesday")?);
        }
        assert_eq!(store.vocabulary()?[0].written, "Saira");
        assert_eq!(store.suggestions()?[0].written, "Wednesday");
        drop(store);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn reviewed_suggestions_enter_hotwords_only_after_acceptance() -> Result<()> {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let store = Store::open(root.join("dictionary.sqlite"))?;
        for _ in 0..3 {
            store.observe_spoken_correction("n cube", "NCube")?;
        }
        let config = Config::default();
        assert!(!hotwords(&store, &config)?.contains(&"NCube".into()));
        assert!(store.review_suggestion("n cube", "NCube", true)?);
        assert!(hotwords(&store, &config)?.contains(&"NCube".into()));
        drop(store);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn phase_reflects_work_and_never_masks_an_error_with_success() {
        let mut state = UiUpdate {
            busy: true,
            ..Default::default()
        };
        assert_eq!(ui_phase(&state, false, false, None), UiPhase::Loading);
        assert_eq!(ui_phase(&state, true, false, None), UiPhase::Transcribing);
        assert_eq!(ui_phase(&state, true, true, None), UiPhase::Cleaning);
        state.busy = false;
        state.recording = true;
        assert_eq!(ui_phase(&state, true, false, None), UiPhase::Listening);
        state.rms = SPEAKING_RMS_THRESHOLD;
        assert_eq!(ui_phase(&state, true, false, None), UiPhase::Speaking);
        state.recording = false;
        assert_eq!(
            ui_phase(&state, true, false, Some(UiPhase::Success)),
            UiPhase::Success
        );
        state.error = Some(notice::describe("Unverified"));
        assert_eq!(
            ui_phase(&state, true, false, Some(UiPhase::Success)),
            UiPhase::Error
        );
    }

    #[test]
    fn local_cleanup_is_success_only_when_delivery_is_verified() {
        let mut state = UiUpdate::default();
        let local = Some(UiPhase::LocalSuccess);
        assert_eq!(ui_phase(&state, true, false, local), UiPhase::LocalSuccess);
        state.error = Some(notice::describe("Delivery unconfirmed"));
        assert_eq!(ui_phase(&state, true, false, local), UiPhase::Error);
    }

    #[test]
    fn release_stops_only_a_session_started_by_the_hold_shortcut() {
        // A Start press ignored during manual recording must not let its
        // unmatched release stop that recording.
        assert!(!should_stop_for_action(UserAction::Stop, None));
        assert!(!should_stop_for_action(UserAction::Stop, Some(false)));
        assert!(should_stop_for_action(UserAction::Stop, Some(true)));

        // Toggle remains able to stop hold sessions, and a retry/manual
        // session remains protected from a stale hold release.
        assert!(should_stop_for_action(UserAction::Toggle, Some(true)));
        assert!(should_stop_for_action(UserAction::Toggle, Some(false)));
        assert!(!should_stop_for_action(UserAction::Stop, Some(false)));
    }

    #[test]
    fn ignored_shortcut_feedback_is_actionless_and_presentation_only() {
        let now = Instant::now();
        let hint = ActionHint {
            until: now + ACTION_HINT_DURATION,
        };
        let state = UiUpdate {
            phase: UiPhase::Loading,
            busy: true,
            transcript: Some("Loading local speech model…".into()),
            ..Default::default()
        };
        let overlay = presentation_update(&state, Some(&hint), now);
        assert_eq!(overlay.error.as_ref().unwrap().actions, 0);
        assert_eq!(overlay.error.as_ref().unwrap().title, "Shortcut received");
        assert_eq!(overlay.phase, UiPhase::Error);
        assert_eq!(overlay.transcript, state.transcript);
        assert!(state.error.is_none());
        assert!(presentation_update(&state, Some(&hint), hint.until)
            .error
            .is_none());
    }

    #[test]
    fn ignored_shortcut_notices_match_loading_busy_and_ready_copy() {
        assert_eq!(
            ignored_press_notice(UiPhase::Loading).body,
            "The speech model is loading. No recording started. Try again when ready."
        );
        for phase in [UiPhase::Transcribing, UiPhase::Cleaning] {
            assert_eq!(
                ignored_press_notice(phase).body,
                "Still finishing the last take. No new recording started."
            );
        }
        assert_eq!(
            ignored_press_notice(UiPhase::Idle).body,
            "Ready now. Press the shortcut again to dictate."
        );
    }

    #[test]
    fn ignored_shortcut_feedback_yields_to_recording_and_real_errors() {
        let now = Instant::now();
        let hint = ActionHint {
            until: now + ACTION_HINT_DURATION,
        };
        let recording = UiUpdate {
            recording: true,
            ..Default::default()
        };
        assert!(presentation_update(&recording, Some(&hint), now)
            .error
            .is_none());
        let success = UiUpdate {
            phase: UiPhase::Success,
            ..Default::default()
        };
        assert!(presentation_update(&success, Some(&hint), now)
            .error
            .is_none());
        let error = UiUpdate {
            error: Some(notice::describe("Delivery failed")),
            ..Default::default()
        };
        assert_eq!(
            presentation_update(&error, Some(&hint), now).error,
            error.error
        );
    }

    #[test]
    fn ignored_shortcut_classifier_preserves_manual_controls_and_reports_busy_states() {
        assert!(should_hint_ignored_press(&UserAction::Start, false, None));
        assert!(should_hint_ignored_press(
            &UserAction::Toggle,
            true,
            Some(true)
        ));
        assert!(!should_hint_ignored_press(
            &UserAction::Start,
            true,
            Some(false)
        ));
        assert!(!should_hint_ignored_press(
            &UserAction::Toggle,
            true,
            Some(false)
        ));
        assert!(!should_hint_ignored_press(&UserAction::Stop, false, None));
    }

    #[test]
    fn queued_press_during_finalization_is_stale_but_later_press_is_valid() {
        let start = Instant::now();
        let cutoff = start + Duration::from_millis(500);
        assert!(is_stale_shortcut_press(
            &UserAction::Start,
            Some(start),
            Some(cutoff)
        ));
        assert!(is_stale_shortcut_press(
            &UserAction::Toggle,
            Some(cutoff),
            Some(cutoff)
        ));
        assert!(!is_stale_shortcut_press(
            &UserAction::Start,
            Some(cutoff + Duration::from_nanos(1)),
            Some(cutoff)
        ));
        assert!(!is_stale_shortcut_press(
            &UserAction::Stop,
            Some(start),
            Some(cutoff)
        ));

        let queued = UserAction::StartAt(start);
        let (action, pressed_at) = queued.into_timed_action();
        assert_eq!(action, UserAction::Start);
        assert!(is_stale_shortcut_press(&action, pressed_at, Some(cutoff)));
        let (retry, retry_at) = UserAction::Retry.into_timed_action();
        assert_eq!(retry, UserAction::Retry);
        assert_eq!(retry_at, None);
        assert!(is_new_take_action(&retry, true, false));
        assert!(!is_new_take_action(&retry, true, true));
    }

    #[test]
    fn unchanged_replacement_hint_requires_verified_prose_insertion() {
        assert!(should_show_unchanged_replacement_hint(true, true, false));
        for (verified, had_error) in [(false, false), (true, true)] {
            assert!(!should_show_unchanged_replacement_hint(
                true, verified, had_error
            ));
        }
        assert!(!should_show_unchanged_replacement_hint(false, true, false));
    }

    #[test]
    fn unchanged_replacement_hint_uses_success_phase_then_clears_cleanly() {
        let mut state = UiUpdate {
            error: Some(notice::unchanged_replacement_hint()),
            ..Default::default()
        };
        assert_eq!(
            ui_phase(&state, true, false, Some(UiPhase::Success)),
            UiPhase::Success
        );
        state.error = None;
        assert_eq!(ui_phase(&state, true, false, None), UiPhase::Idle);
        state.error = Some(notice::describe("Delivery failed"));
        assert_eq!(
            ui_phase(&state, true, false, Some(UiPhase::Success)),
            UiPhase::Error
        );
    }

    #[test]
    fn pauses_only_fill_missing_punctuation() {
        let mut text = String::new();
        append_transcript(&mut text, "Hello", 400);
        append_transcript(&mut text, "world!", 1200);
        assert_eq!(text, "Hello, world!");
    }

    #[test]
    fn acoustic_pause_does_not_override_model_or_literal_punctuation() {
        assert!(should_auto_pause(400, false, false, "model text"));
        assert!(!should_auto_pause(400, false, false, "model text,"));
        assert!(!should_auto_pause(400, true, false, "literal text"));
        assert!(!should_auto_pause(400, false, true, "code text"));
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
