use anyhow::Result;
use micdrop_platform::{UiUpdate, UserAction};
use std::{
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};

/// Drives the notch panel without loading a speech model.
pub fn run() -> Result<()> {
    eprintln!("MicDrop notch preview. Hover or click the pill under the menu bar. Quit from the MicDrop menu.");
    let (actions_tx, actions_rx) = std::sync::mpsc::channel();
    let (ui_tx, ui_rx) = std::sync::mpsc::channel();
    let shutdown = actions_tx.clone();
    let worker = std::thread::Builder::new()
        .name("micdrop-preview".into())
        .spawn(move || drive(actions_rx, ui_tx))?;
    let result = micdrop_platform::run_ui(actions_tx, ui_rx);
    let _ = shutdown.send(UserAction::Quit);
    worker
        .join()
        .map_err(|_| anyhow::anyhow!("Notch preview stopped unexpectedly"))?;
    result
}

fn drive(actions: Receiver<UserAction>, ui: Sender<UiUpdate>) {
    let mut recording = false;
    let mut busy = false;
    let mut transcript = "Hover or click the notch.".to_string();
    let mut error = None;
    let mut started = Instant::now();
    let born = Instant::now();
    let mut touched = false;
    let mut demo = 0u8;
    loop {
        while let Ok(action) = actions.try_recv() {
            touched = true;
            match action {
                UserAction::Quit => return,
                UserAction::Toggle | UserAction::Start if !recording => {
                    recording = true;
                    busy = false;
                    error = None;
                    started = Instant::now();
                    transcript = "Listening. Release the shortcut or press Stop.".into();
                }
                UserAction::Toggle | UserAction::Stop if recording => {
                    recording = false;
                    busy = true;
                    error = None;
                    started = Instant::now();
                    transcript = "Cleaning up the preview…".into();
                }
                UserAction::Cancel => {
                    recording = false;
                    busy = false;
                    error = Some("Cancelled. The full app would keep this audio for retry.".into());
                }
                UserAction::Copy => {
                    error = None;
                    transcript = "Copy will put the last transcript on the clipboard.".into();
                }
                UserAction::Retry => {
                    recording = true;
                    busy = false;
                    error = None;
                    started = Instant::now();
                    transcript = "Retrying the last preview phrase.".into();
                }
                UserAction::DeleteWord => {
                    error = None;
                    transcript = "Delete previous word stays in the menu bar.".into();
                }
                _ => {}
            }
        }
        if busy && started.elapsed() >= Duration::from_millis(700) {
            busy = false;
            transcript = "Inserted once, under the notch.".into();
        }
        if !touched {
            let elapsed = born.elapsed();
            if demo == 0 && elapsed >= Duration::from_millis(900) {
                recording = true;
                error = None;
                started = Instant::now();
                transcript = "Preview recording. This is not your microphone.".into();
                demo = 1;
            } else if demo == 1 && elapsed >= Duration::from_millis(3200) {
                recording = false;
                busy = true;
                started = Instant::now();
                transcript = "Cleaning up the preview…".into();
                demo = 2;
            } else if demo == 2 && !busy {
                demo = 3;
            }
        }
        if ui
            .send(UiUpdate {
                recording,
                busy,
                elapsed_seconds: if recording {
                    started.elapsed().as_secs_f64()
                } else {
                    0.0
                },
                rms: if recording { 0.35 } else { 0.0 },
                transcript: Some(transcript.clone()),
                error: error.clone(),
                opacity: None,
            })
            .is_err()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
