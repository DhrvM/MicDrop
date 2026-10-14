//! A deliberately small native macOS surface. The dictation pipeline stays in Rust;
//! AppKit, Accessibility, Carbon hotkeys and Keychain are isolated behind this bridge.
use anyhow::Result;
use std::sync::mpsc::{Receiver, Sender};

#[derive(Debug, Clone, PartialEq)]
pub enum UserAction {
    Toggle,
    Start,
    Stop,
    Copy,
    Retry,
    DeleteWord,
    Quit,
    Cancel,
    SetOpacity(f64),
}

/// Optional values leave the corresponding native control unchanged. All other
/// fields represent the complete current state, so callers should retain a state.
#[derive(Debug, Clone)]
pub struct UiUpdate {
    pub recording: bool,
    pub busy: bool,
    pub elapsed_seconds: f64,
    pub rms: f32,
    pub transcript: Option<String>,
    pub error: Option<String>,
    pub opacity: Option<f64>,
}
impl Default for UiUpdate {
    fn default() -> Self {
        Self {
            recording: false,
            busy: false,
            elapsed_seconds: 0.0,
            rms: 0.0,
            transcript: None,
            error: None,
            opacity: None,
        }
    }
}

/// System-output samples, timestamped at the end of the captured audio buffer.
#[derive(Debug)]
pub struct SystemAudioFrame {
    pub samples: Vec<f32>,
    pub captured_at: std::time::Instant,
}

/// Result of asking a focused field to host a live, MicDrop-owned draft.
/// Unsupported fields retain the existing final-insertion behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveUpdate {
    Applied,
    Unsupported,
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(target_os = "macos"))]
mod unsupported {
    use super::*;
    #[derive(Debug, Clone)]
    pub struct TargetSnapshot {
        pub pid: i32,
        pub bundle_id: String,
        pub window_title: String,
    }
    fn unsupported<T>() -> Result<T> {
        anyhow::bail!("MicDrop's native shell requires macOS 13.3 or later")
    }
    pub fn run_ui(_: Sender<UserAction>, _: Receiver<UiUpdate>) -> Result<()> {
        unsupported()
    }
    pub fn snapshot_focus() -> Result<TargetSnapshot> {
        unsupported()
    }
    pub fn inject_text(_: &TargetSnapshot, _: &str) -> Result<()> {
        unsupported()
    }
    pub fn replace_live_text(_: &TargetSnapshot, _: &str) -> Result<LiveUpdate> {
        unsupported()
    }
    pub fn cancel_live_text(_: &TargetSnapshot) -> Result<()> {
        unsupported()
    }
    pub fn delete_word(_: &TargetSnapshot) -> Result<()> {
        unsupported()
    }
    pub fn copy_to_clipboard(_: &str) -> Result<()> {
        unsupported()
    }
    pub fn accessibility_granted(_: bool) -> bool {
        false
    }
    pub fn request_microphone_permission() -> Result<bool> {
        unsupported()
    }
    pub fn keychain_set_api_key(_: &str) -> Result<()> {
        unsupported()
    }
    pub fn keychain_get_api_key() -> Result<Option<String>> {
        unsupported()
    }
    pub fn keychain_delete_api_key() -> Result<()> {
        unsupported()
    }
    pub struct SystemAudioCapture;
    impl SystemAudioCapture {
        pub fn start() -> Result<Self> {
            unsupported()
        }
        pub fn take_receiver(&mut self) -> Result<Receiver<SystemAudioFrame>> {
            unsupported()
        }
        pub fn take_error_receiver(&mut self) -> Result<Receiver<String>> {
            unsupported()
        }
        pub fn stop(&mut self) -> Result<()> {
            unsupported()
        }
    }
}
#[cfg(not(target_os = "macos"))]
pub use unsupported::*;
