use anyhow::{bail, Result};
use micdrop_platform::{UiPhase, UiUpdate, UserAction};
use std::{
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};

const PHASES: [UiPhase; 9] = [
    UiPhase::Loading,
    UiPhase::Idle,
    UiPhase::Listening,
    UiPhase::Speaking,
    UiPhase::Transcribing,
    UiPhase::Cleaning,
    UiPhase::Success,
    UiPhase::LocalSuccess,
    UiPhase::Error,
];

pub fn run(state: &str, looping: bool, display: i32, reduce_motion: bool) -> Result<()> {
    let initial = parse_phase(state)?;
    let (actions_tx, actions_rx) = std::sync::mpsc::channel();
    let (ui_tx, ui_rx) = std::sync::mpsc::channel();
    let shutdown = actions_tx.clone();
    let worker = std::thread::Builder::new()
        .name("micdrop-preview".into())
        .spawn(move || drive(actions_rx, ui_tx, initial, looping))?;
    let result = micdrop_platform::run_preview(actions_tx, ui_rx, display, reduce_motion);
    let _ = shutdown.send(UserAction::Quit);
    worker
        .join()
        .map_err(|_| anyhow::anyhow!("Preview state driver stopped unexpectedly"))?;
    result
}

fn parse_phase(state: &str) -> Result<UiPhase> {
    match state {
        "loading" => Ok(UiPhase::Loading),
        "idle" => Ok(UiPhase::Idle),
        "listening" => Ok(UiPhase::Listening),
        "speaking" => Ok(UiPhase::Speaking),
        "transcribing" => Ok(UiPhase::Transcribing),
        "cleaning" => Ok(UiPhase::Cleaning),
        "local" => Ok(UiPhase::LocalSuccess),
        "success" => Ok(UiPhase::Success),
        "error" => Ok(UiPhase::Error),
        _ => bail!("Unknown preview state: {state}"),
    }
}

fn drive(actions: Receiver<UserAction>, ui: Sender<UiUpdate>, initial: UiPhase, looping: bool) {
    let mut index = PHASES
        .iter()
        .position(|phase| *phase == initial)
        .unwrap_or(0);
    let mut changed_at = Instant::now();
    loop {
        while let Ok(action) = actions.try_recv() {
            let (action, _queued_at) = action.into_timed_action();
            let next = match action {
                UserAction::Quit => return,
                UserAction::NextState => PHASES[(index + 1) % PHASES.len()],
                UserAction::PreviousState => PHASES[(index + PHASES.len() - 1) % PHASES.len()],
                UserAction::Toggle
                    if matches!(PHASES[index], UiPhase::Speaking | UiPhase::Listening) =>
                {
                    UiPhase::Transcribing
                }
                UserAction::Toggle | UserAction::Start => UiPhase::Speaking,
                UserAction::Stop | UserAction::Retry => UiPhase::Transcribing,
                UserAction::Cancel => UiPhase::Idle,
                _ => continue,
            };
            index = PHASES.iter().position(|p| *p == next).unwrap();
            changed_at = Instant::now();
        }
        if looping && changed_at.elapsed() >= Duration::from_millis(1_400) {
            index = (index + 1) % PHASES.len();
            changed_at = Instant::now();
        }
        if ui
            .send(sample(PHASES[index], changed_at.elapsed()))
            .is_err()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn sample(phase: UiPhase, elapsed: Duration) -> UiUpdate {
    let recording = matches!(phase, UiPhase::Listening | UiPhase::Speaking);
    let rms = if phase == UiPhase::Speaking {
        let levels = [0.014, 0.024, 0.082, 0.13, 0.048, 0.016, 0.025, 0.061];
        levels[(elapsed.as_millis() / 125) as usize % levels.len()]
    } else {
        0.0
    };
    UiUpdate {
        phase,
        recording,
        busy: matches!(
            phase,
            UiPhase::Loading | UiPhase::Transcribing | UiPhase::Cleaning
        ),
        elapsed_seconds: if recording {
            elapsed.as_secs_f64()
        } else {
            0.0
        },
        rms,
        transcript: Some(match phase {
            UiPhase::Loading => "Loading preview…".into(),
            UiPhase::Idle => "Hover or click the notch.".into(),
            UiPhase::Listening => "Preview recording. This is not your microphone.".into(),
            UiPhase::Speaking => "The waveform follows simulated speech.".into(),
            UiPhase::Transcribing => "Transcribing preview audio…".into(),
            UiPhase::Cleaning => "Cleaning up the preview…".into(),
            UiPhase::LocalSuccess => "She has two meetings tomorrow.".into(),
            UiPhase::Copied => "Transcript copied.".into(),
            UiPhase::Success => "Inserted once, under the notch.".into(),
            UiPhase::Error => "Preview error state.".into(),
        }),
        error: (phase == UiPhase::Error)
            .then(|| crate::notice::delivery("paste", false, "Paste was requested.")),
        opacity: None,
        cleanup_level: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simulated_speech_is_repeatable_and_silence_stays_quiet() {
        let first = sample(UiPhase::Speaking, Duration::ZERO);
        assert!(first.recording && first.rms > 0.0);
        assert_ne!(
            first.rms,
            sample(UiPhase::Speaking, Duration::from_millis(250)).rms
        );
        assert_eq!(
            first.rms,
            sample(UiPhase::Speaking, Duration::from_secs(1)).rms
        );
        assert_eq!(sample(UiPhase::Listening, Duration::ZERO).rms, 0.0);
        assert!(sample(UiPhase::Loading, Duration::ZERO).busy);
    }
}
