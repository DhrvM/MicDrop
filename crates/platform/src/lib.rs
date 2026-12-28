//! A deliberately small native macOS surface. The dictation pipeline stays in Rust;
//! AppKit, Accessibility, Carbon hotkeys and Keychain are isolated behind this bridge.
use anyhow::Result;
use std::sync::mpsc::{Receiver, Sender};

#[derive(Debug, Clone, PartialEq)]
pub enum UserAction {
    NextState,
    PreviousState,
    Toggle,
    Start,
    /// Toggle queued by a native control, timestamped before blocking delivery.
    ToggleAt(std::time::Instant),
    /// Start queued by a native control, timestamped before blocking delivery.
    StartAt(std::time::Instant),
    Stop,
    SetCleanupLevel(i32),
    Copy,
    Retry,
    DeleteWord,
    Quit,
    Cancel,
    SetOpacity(f64),
}

impl UserAction {
    /// Strip enqueue time from actions while retaining it for admission logic.
    pub fn into_timed_action(self) -> (Self, Option<std::time::Instant>) {
        match self {
            Self::StartAt(at) => (Self::Start, Some(at)),
            Self::ToggleAt(at) => (Self::Toggle, Some(at)),
            action => (action, None),
        }
    }
}

/// Stable values shared with native/notch/NotchState.h.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiPhase {
    Idle = 0,
    Loading,
    Listening,
    Speaking,
    Transcribing,
    Cleaning,
    Success,
    Error,
    LocalSuccess,
    Copied,
}

/// A user-facing problem and the recovery actions valid for this attempt.
/// The mask is shared with MDUpdate: Copy 1, Retry 2, Permissions 4, History 8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
    pub actions: i32,
}

/// Optional values leave the corresponding native control unchanged. All other
/// fields represent the complete current state, so callers should retain a state.
#[derive(Debug, Clone)]
pub struct UiUpdate {
    pub phase: UiPhase,
    pub recording: bool,
    pub busy: bool,
    pub elapsed_seconds: f64,
    pub rms: f32,
    pub transcript: Option<String>,
    pub error: Option<Notice>,
    pub opacity: Option<f64>,
    /// 0 leaves the native control unavailable; values 1–4 map to none/light/medium/high.
    pub cleanup_level: Option<i32>,
}
impl Default for UiUpdate {
    fn default() -> Self {
        Self {
            phase: UiPhase::Idle,
            recording: false,
            busy: false,
            elapsed_seconds: 0.0,
            rms: 0.0,
            transcript: None,
            error: None,
            opacity: None,
            cleanup_level: None,
        }
    }
}

pub fn cleanup_level_from_ui(value: f64) -> Option<i32> {
    match value {
        1.0 => Some(1),
        2.0 => Some(2),
        3.0 => Some(3),
        4.0 => Some(4),
        _ => None,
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

/// The honest result of a delivery attempt. A successful native call is not
/// proof that another application accepted the text, so callers must retain
/// the transcript unless the outcome is `Verified`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryOutcome {
    NotAttempted,
    Verified,
    AttemptedUnverified,
    PartialOrAmbiguous,
    CopyRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryMethod {
    None,
    Accessibility,
    UnicodeEvents,
    Paste,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryReceipt {
    pub outcome: DeliveryOutcome,
    pub method: DeliveryMethod,
    pub message: Option<String>,
}

impl DeliveryReceipt {
    pub fn safe_to_retry(&self) -> bool {
        matches!(
            self.outcome,
            DeliveryOutcome::NotAttempted | DeliveryOutcome::CopyRequired
        )
    }

    pub fn is_verified(&self) -> bool {
        self.outcome == DeliveryOutcome::Verified
    }

    pub fn mutation_possible(&self) -> bool {
        matches!(
            self.outcome,
            DeliveryOutcome::Verified
                | DeliveryOutcome::AttemptedUnverified
                | DeliveryOutcome::PartialOrAmbiguous
        )
    }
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
    pub fn run_preview(
        _: Sender<UserAction>,
        _: Receiver<UiUpdate>,
        _: i32,
        _: bool,
    ) -> Result<()> {
        unsupported()
    }
    pub fn snapshot_focus() -> Result<TargetSnapshot> {
        unsupported()
    }
    pub fn inject_text(_: &TargetSnapshot, _: &str) -> Result<()> {
        unsupported()
    }
    pub fn contextual_dictation(_: &TargetSnapshot, _: &str) -> Option<String> {
        None
    }
    pub fn deliver_text(_: &TargetSnapshot, _: &str) -> DeliveryReceipt {
        DeliveryReceipt {
            outcome: DeliveryOutcome::NotAttempted,
            method: DeliveryMethod::None,
            message: Some("MicDrop's native shell requires macOS 13.3 or later".to_owned()),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn receipt(outcome: DeliveryOutcome) -> DeliveryReceipt {
        DeliveryReceipt {
            outcome,
            method: DeliveryMethod::None,
            message: None,
        }
    }

    #[test]
    fn delivery_retry_and_verification_mapping_is_conservative() {
        assert!(receipt(DeliveryOutcome::NotAttempted).safe_to_retry());
        assert!(receipt(DeliveryOutcome::CopyRequired).safe_to_retry());
        assert!(!receipt(DeliveryOutcome::Verified).safe_to_retry());
        assert!(!receipt(DeliveryOutcome::AttemptedUnverified).safe_to_retry());
        assert!(!receipt(DeliveryOutcome::PartialOrAmbiguous).safe_to_retry());
        assert!(receipt(DeliveryOutcome::Verified).is_verified());
        assert!(!receipt(DeliveryOutcome::AttemptedUnverified).is_verified());
        assert!(!receipt(DeliveryOutcome::NotAttempted).mutation_possible());
        assert!(!receipt(DeliveryOutcome::CopyRequired).mutation_possible());
        assert!(receipt(DeliveryOutcome::AttemptedUnverified).mutation_possible());
        assert!(receipt(DeliveryOutcome::PartialOrAmbiguous).mutation_possible());
    }

    #[test]
    fn cleanup_menu_accepts_only_exact_level_values() {
        for value in 1..=4 {
            assert_eq!(cleanup_level_from_ui(value as f64), Some(value));
        }
        for value in [0.0, 5.0, -1.0, 1.5, f64::NAN, f64::INFINITY] {
            assert_eq!(cleanup_level_from_ui(value), None);
        }
    }

    #[test]
    fn timed_actions_normalize_and_preserve_enqueue_time() {
        let at = std::time::Instant::now();
        assert_eq!(
            UserAction::StartAt(at).into_timed_action(),
            (UserAction::Start, Some(at))
        );
        assert_eq!(
            UserAction::ToggleAt(at).into_timed_action(),
            (UserAction::Toggle, Some(at))
        );
        assert_eq!(
            UserAction::Retry.into_timed_action(),
            (UserAction::Retry, None)
        );
    }
}
