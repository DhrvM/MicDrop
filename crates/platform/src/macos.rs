use super::*;
use anyhow::{anyhow, Context};
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::{Arc, Mutex};

#[repr(C)]
struct NativeUpdate {
    phase: i32,
    recording: i32,
    busy: i32,
    elapsed_seconds: f64,
    rms: f32,
    transcript: *const c_char,
    error: *const c_char,
    opacity: f64,
    error_title: *const c_char,
    error_actions: i32,
    cleanup_level: i32,
}

extern "C" {
    fn md_run_ui(
        context: *mut c_void,
        action: extern "C" fn(*mut c_void, i32, f64),
        poll: extern "C" fn(*mut c_void),
        display: i32,
        reduce_motion: i32,
        error: *mut *mut c_char,
    ) -> i32;
    fn md_update_ui(update: *const NativeUpdate);
    fn md_snapshot_focus(
        pid: *mut i32,
        bundle: *mut *mut c_char,
        title: *mut *mut c_char,
        error: *mut *mut c_char,
    ) -> *mut c_void;
    fn md_contextual_dictation(token: *mut c_void, text: *const c_char) -> *mut c_char;
    fn md_release_snapshot(snapshot: *mut c_void);
    fn md_inject_text(snapshot: *mut c_void, text: *const c_char, error: *mut *mut c_char) -> i32;
    fn md_replace_live_text(
        snapshot: *mut c_void,
        text: *const c_char,
        error: *mut *mut c_char,
    ) -> i32;
    fn md_cancel_live_text(snapshot: *mut c_void, error: *mut *mut c_char) -> i32;
    fn md_delete_word(snapshot: *mut c_void, error: *mut *mut c_char) -> i32;
    fn md_copy_text(text: *const c_char, error: *mut *mut c_char) -> i32;
    fn md_accessibility_granted(prompt: i32) -> i32;
    fn md_microphone_permission(error: *mut *mut c_char) -> i32;
    fn md_keychain_delete(error: *mut *mut c_char) -> i32;
    fn md_free(value: *mut c_void);
}

struct NativeSnapshot(Mutex<*mut c_void>);
// The AX target has mutable live-range state. Serialize native calls across
// cloned snapshots so the native verification and replacement stay coherent.
unsafe impl Send for NativeSnapshot {}
unsafe impl Sync for NativeSnapshot {}
impl Drop for NativeSnapshot {
    fn drop(&mut self) {
        unsafe { md_release_snapshot(*self.0.get_mut().expect("snapshot lock poisoned")) }
    }
}

#[derive(Clone)]
pub struct TargetSnapshot {
    pub pid: i32,
    pub bundle_id: String,
    pub window_title: String,
    native: Arc<NativeSnapshot>,
}
impl std::fmt::Debug for TargetSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TargetSnapshot")
            .field("pid", &self.pid)
            .field("bundle_id", &self.bundle_id)
            .field("window_title", &self.window_title)
            .finish_non_exhaustive()
    }
}

unsafe fn take_string(value: *mut c_char) -> String {
    if value.is_null() {
        return String::new();
    }
    let text = CStr::from_ptr(value).to_string_lossy().into_owned();
    md_free(value.cast());
    text
}
fn native_result(ok: i32, error: *mut c_char) -> Result<()> {
    let message = unsafe { take_string(error) };
    if ok != 0 {
        Ok(())
    } else {
        Err(anyhow!(if message.is_empty() {
            "Native macOS operation failed".to_owned()
        } else {
            message
        }))
    }
}
fn cstring(text: &str) -> Result<CString> {
    CString::new(text).context("Text contains an embedded NUL character")
}

struct UiContext {
    actions: Sender<UserAction>,
    updates: Receiver<UiUpdate>,
}
extern "C" fn action_callback(context: *mut c_void, action: i32, value: f64) {
    // No panics may cross the C ABI. A closed channel merely means shutdown.
    let context = unsafe { &*(context.cast::<UiContext>()) };
    let action = match action {
        0 => UserAction::ToggleAt(std::time::Instant::now()),
        1 => UserAction::Copy,
        2 => UserAction::Retry,
        3 => UserAction::DeleteWord,
        4 => UserAction::Quit,
        5 => UserAction::SetOpacity(value),
        6 => UserAction::Cancel,
        7 => UserAction::StartAt(std::time::Instant::now()),
        8 => UserAction::Stop,
        9 => UserAction::NextState,
        10 => UserAction::PreviousState,
        11 => match cleanup_level_from_ui(value) {
            Some(level) => UserAction::SetCleanupLevel(level),
            None => return,
        },
        _ => return,
    };
    let _ = context.actions.send(action);
}
extern "C" fn poll_callback(context: *mut c_void) {
    let context = unsafe { &*(context.cast::<UiContext>()) };
    // Bound work per tick so a burst of audio meter updates cannot starve AppKit.
    for update in context.updates.try_iter().take(128) {
        let transcript = update
            .transcript
            .as_deref()
            .and_then(|s| CString::new(s).ok());
        let notice = update.error.as_ref();
        let error = notice.and_then(|n| CString::new(n.body.as_str()).ok());
        let title = notice.and_then(|n| CString::new(n.title.as_str()).ok());
        let native = NativeUpdate {
            phase: update.phase as i32,
            recording: i32::from(update.recording),
            busy: i32::from(update.busy),
            elapsed_seconds: update.elapsed_seconds.max(0.0),
            rms: update.rms.clamp(0.0, 1.0),
            transcript: transcript.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            error: error.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            error_title: title.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            error_actions: notice.map_or(0, |n| n.actions),
            cleanup_level: update.cleanup_level.unwrap_or(0),
            opacity: update.opacity.map_or(-1.0, |v| v.clamp(0.25, 1.0)),
        };
        unsafe { md_update_ui(&native) };
    }
}

/// Run the AppKit event loop. Must be called exactly once, from the main thread.
/// The nonactivating HUD preserves the target app's keyboard focus.
pub fn run_ui(actions: Sender<UserAction>, updates: Receiver<UiUpdate>) -> Result<()> {
    run_shell(actions, updates, -1, false)
}

/// Preview uses local controls only and never registers the dictation shortcut.
pub fn run_preview(
    actions: Sender<UserAction>,
    updates: Receiver<UiUpdate>,
    display: i32,
    reduce_motion: bool,
) -> Result<()> {
    anyhow::ensure!((0..=2).contains(&display), "Invalid display simulation");
    run_shell(actions, updates, display, reduce_motion)
}

fn run_shell(
    actions: Sender<UserAction>,
    updates: Receiver<UiUpdate>,
    display: i32,
    reduce_motion: bool,
) -> Result<()> {
    let mut context = Box::new(UiContext { actions, updates });
    let mut error = std::ptr::null_mut();
    let result = unsafe {
        md_run_ui(
            (&mut *context as *mut UiContext).cast(),
            action_callback,
            poll_callback,
            display,
            i32::from(reduce_motion),
            &mut error,
        )
    };
    native_result(result, error)
}

pub fn snapshot_focus() -> Result<TargetSnapshot> {
    let mut pid = 0;
    let mut bundle = std::ptr::null_mut();
    let mut title = std::ptr::null_mut();
    let mut error = std::ptr::null_mut();
    let ptr = unsafe { md_snapshot_focus(&mut pid, &mut bundle, &mut title, &mut error) };
    let bundle_id = unsafe { take_string(bundle) };
    let window_title = unsafe { take_string(title) };
    native_result(i32::from(!ptr.is_null()), error)?;
    Ok(TargetSnapshot {
        pid,
        bundle_id,
        window_title,
        native: Arc::new(NativeSnapshot(Mutex::new(ptr))),
    })
}

/// Ask the frozen focus snapshot for a contextual dictation rewrite. A NULL
/// result means the native context was unavailable and the original survives.
/// Returned strings are allocated by native code and released with `md_free`.
pub fn contextual_dictation(target: &TargetSnapshot, text: &str) -> Option<String> {
    let text = CString::new(text).ok()?;
    let native = target.native.0.lock().ok()?;
    let value = unsafe { md_contextual_dictation(*native, text.as_ptr()) };
    if value.is_null() {
        None
    } else {
        Some(unsafe { take_string(value) })
    }
}

/// Replace the target's selected text through AX when supported. Otherwise send
/// Unicode keyboard events after revalidating focus; never emit a Return key.
/// Multiline fallback and all multiline terminal injection are refused.
pub fn inject_text(target: &TargetSnapshot, text: &str) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let receipt = deliver_text(target, text);
    if receipt.is_verified() {
        Ok(())
    } else {
        Err(anyhow!(receipt.message.unwrap_or_else(|| {
            "Native macOS delivery was not verified".to_owned()
        })))
    }
}

/// Deliver final text and preserve uncertainty from the native target. The
/// legacy `inject_text` wrapper remains available for callers that only need a
/// `Result`, while new code should persist this receipt before retrying.
pub fn deliver_text(target: &TargetSnapshot, value: &str) -> DeliveryReceipt {
    if value.is_empty() {
        return DeliveryReceipt {
            outcome: DeliveryOutcome::NotAttempted,
            method: DeliveryMethod::None,
            message: None,
        };
    }
    let text = match cstring(value) {
        Ok(text) => text,
        Err(error) => {
            return DeliveryReceipt {
                outcome: DeliveryOutcome::NotAttempted,
                method: DeliveryMethod::None,
                message: Some(error.to_string()),
            }
        }
    };
    let mut error = std::ptr::null_mut();
    let native = target.native.0.lock().expect("snapshot lock poisoned");
    let result = unsafe { md_inject_text(*native, text.as_ptr(), &mut error) };
    let message = unsafe { take_string(error) };
    let (outcome, method) = match result {
        1 => (DeliveryOutcome::Verified, DeliveryMethod::Accessibility),
        2 => (
            DeliveryOutcome::AttemptedUnverified,
            DeliveryMethod::Accessibility,
        ),
        3 => (
            DeliveryOutcome::PartialOrAmbiguous,
            DeliveryMethod::Accessibility,
        ),
        4 => (DeliveryOutcome::CopyRequired, DeliveryMethod::None),
        5 => (
            DeliveryOutcome::AttemptedUnverified,
            DeliveryMethod::UnicodeEvents,
        ),
        6 => (
            DeliveryOutcome::PartialOrAmbiguous,
            DeliveryMethod::UnicodeEvents,
        ),
        7 => (DeliveryOutcome::Verified, DeliveryMethod::UnicodeEvents),
        8 => (DeliveryOutcome::Verified, DeliveryMethod::Paste),
        9 => (DeliveryOutcome::AttemptedUnverified, DeliveryMethod::Paste),
        _ => (DeliveryOutcome::NotAttempted, DeliveryMethod::None),
    };
    DeliveryReceipt {
        outcome,
        method,
        message: (!message.is_empty()).then_some(message),
    }
}

/// Replace only the AX range MicDrop inserted during this session. `Unsupported`
/// means the untouched field can still use normal final insertion; any error means
/// the target changed and live insertion must stop for this session.
pub fn replace_live_text(target: &TargetSnapshot, text: &str) -> Result<LiveUpdate> {
    let text = cstring(text)?;
    let mut error = std::ptr::null_mut();
    let native = target.native.0.lock().expect("snapshot lock poisoned");
    let result = unsafe { md_replace_live_text(*native, text.as_ptr(), &mut error) };
    match result {
        1 => Ok(LiveUpdate::Applied),
        0 => Ok(LiveUpdate::Unsupported),
        _ => Err(anyhow!(unsafe { take_string(error) })),
    }
}

/// Restore the selection captured before a live draft, only while its full field
/// value and caret still match the text MicDrop most recently wrote.
pub fn cancel_live_text(target: &TargetSnapshot) -> Result<()> {
    let mut error = std::ptr::null_mut();
    let native = target.native.0.lock().expect("snapshot lock poisoned");
    let result = unsafe { md_cancel_live_text(*native, &mut error) };
    native_result(result, error)
}

/// User-requested whole-word deletion (Option+Delete), with target validation.
pub fn delete_word(target: &TargetSnapshot) -> Result<()> {
    let mut error = std::ptr::null_mut();
    let native = target.native.0.lock().expect("snapshot lock poisoned");
    let result = unsafe { md_delete_word(*native, &mut error) };
    native_result(result, error)
}
pub fn copy_to_clipboard(text: &str) -> Result<()> {
    let text = cstring(text)?;
    let mut error = std::ptr::null_mut();
    let result = unsafe { md_copy_text(text.as_ptr(), &mut error) };
    native_result(result, error)
}
pub fn accessibility_granted(prompt: bool) -> bool {
    unsafe { md_accessibility_granted(i32::from(prompt)) != 0 }
}
/// TCC authorization is requested only when this function is explicitly called.
pub fn request_microphone_permission() -> Result<bool> {
    let mut error = std::ptr::null_mut();
    let result = unsafe { md_microphone_permission(&mut error) };
    if result < 0 {
        native_result(0, error)?;
    }
    Ok(result == 1)
}
pub fn keychain_delete_api_key() -> Result<()> {
    let mut error = std::ptr::null_mut();
    let result = unsafe { md_keychain_delete(&mut error) };
    native_result(result, error)
}

extern "C" {
    fn md_system_audio_start(
        context: *mut c_void,
        frames: extern "C" fn(*mut c_void, *const f32, usize, f64),
        failure: extern "C" fn(*mut c_void, *const c_char),
        error: *mut *mut c_char,
    ) -> *mut c_void;
    fn md_system_audio_stop(handle: *mut c_void, error: *mut *mut c_char) -> i32;
}
struct SystemAudioContext {
    frames: std::sync::mpsc::SyncSender<SystemAudioFrame>,
    errors: std::sync::mpsc::SyncSender<String>,
}
extern "C" fn system_audio_frames(
    context: *mut c_void,
    samples: *const f32,
    length: usize,
    capture_lag: f64,
) {
    if context.is_null() || samples.is_null() || length == 0 || length > 1_600_000 {
        return;
    }
    let context = unsafe { &*context.cast::<SystemAudioContext>() };
    if !capture_lag.is_finite() || !(0.0..=3600.0).contains(&capture_lag) {
        let _ = context
            .errors
            .try_send("System audio returned an invalid capture timestamp".to_owned());
        return;
    }
    let captured_at = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs_f64(capture_lag))
        .unwrap_or_else(std::time::Instant::now);
    let frame = SystemAudioFrame {
        samples: unsafe { std::slice::from_raw_parts(samples, length) }.to_vec(),
        captured_at,
    };
    if let Err(std::sync::mpsc::TrySendError::Full(_)) = context.frames.try_send(frame) {
        let _ = context.errors.try_send(
            "System audio queue overflowed; the meeting recording has missing audio".to_owned(),
        );
    }
}
extern "C" fn system_audio_failure(context: *mut c_void, error: *const c_char) {
    if context.is_null() || error.is_null() {
        return;
    }
    let context = unsafe { &*context.cast::<SystemAudioContext>() };
    let message = unsafe { CStr::from_ptr(error) }
        .to_string_lossy()
        .into_owned();
    let _ = context.errors.try_send(message);
}

/// ScreenCaptureKit audio from all system applications except MicDrop, delivered
/// as mono Float32 chunks at 16 kHz. Start explicitly to request OS authorization.
/// This captures system output; it does not create a virtual microphone device.
pub struct SystemAudioCapture {
    native: *mut c_void,
    _context: Box<SystemAudioContext>,
    frames: Option<Receiver<SystemAudioFrame>>,
    errors: Option<Receiver<String>>,
}
// The native handle serializes callbacks and drains them during stop. Receiver
// ownership still follows Rust's ordinary Send (but not Sync) semantics.
unsafe impl Send for SystemAudioCapture {}
impl SystemAudioCapture {
    pub fn start() -> Result<Self> {
        let (frames_tx, frames) = std::sync::mpsc::sync_channel(512);
        let (errors_tx, errors) = std::sync::mpsc::sync_channel(16);
        let mut context = Box::new(SystemAudioContext {
            frames: frames_tx,
            errors: errors_tx,
        });
        let mut error = std::ptr::null_mut();
        let native = unsafe {
            md_system_audio_start(
                (&mut *context as *mut SystemAudioContext).cast(),
                system_audio_frames,
                system_audio_failure,
                &mut error,
            )
        };
        native_result(i32::from(!native.is_null()), error)?;
        Ok(Self {
            native,
            _context: context,
            frames: Some(frames),
            errors: Some(errors),
        })
    }
    pub fn take_receiver(&mut self) -> Result<Receiver<SystemAudioFrame>> {
        self.frames
            .take()
            .context("System audio receiver has already been taken")
    }
    pub fn take_error_receiver(&mut self) -> Result<Receiver<String>> {
        self.errors
            .take()
            .context("System audio error receiver has already been taken")
    }
    pub fn stop(&mut self) -> Result<()> {
        if self.native.is_null() {
            return Ok(());
        }
        let native = std::mem::replace(&mut self.native, std::ptr::null_mut());
        let mut error = std::ptr::null_mut();
        let result = unsafe { md_system_audio_stop(native, &mut error) };
        native_result(result, error)
    }
}
impl Drop for SystemAudioCapture {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_callback_owns_samples_after_native_buffer_is_reused() {
        let (frames, receiver) = std::sync::mpsc::sync_channel(2);
        let (errors, _) = std::sync::mpsc::sync_channel(2);
        let mut context = SystemAudioContext { frames, errors };
        let mut samples = [0.25_f32, -0.5, 0.75];
        system_audio_frames(
            (&mut context as *mut SystemAudioContext).cast(),
            samples.as_ptr(),
            samples.len(),
            0.0,
        );
        samples.fill(0.0);
        assert_eq!(receiver.try_recv().unwrap().samples, vec![0.25, -0.5, 0.75]);
    }

    #[test]
    fn audio_queue_overflow_is_reported_without_blocking_callback() {
        let (frames, _receiver) = std::sync::mpsc::sync_channel(1);
        let (errors, error_receiver) = std::sync::mpsc::sync_channel(2);
        let mut context = SystemAudioContext { frames, errors };
        let samples = [0.5_f32];
        for _ in 0..2 {
            system_audio_frames(
                (&mut context as *mut SystemAudioContext).cast(),
                samples.as_ptr(),
                samples.len(),
                0.0,
            );
        }
        assert!(error_receiver.try_recv().unwrap().contains("missing audio"));
    }

    #[test]
    fn foreign_callbacks_ignore_empty_or_invalid_buffers() {
        let (frames, receiver) = std::sync::mpsc::sync_channel(1);
        let (errors, _) = std::sync::mpsc::sync_channel(1);
        let mut context = SystemAudioContext { frames, errors };
        let pointer = (&mut context as *mut SystemAudioContext).cast();
        system_audio_frames(pointer, std::ptr::null(), 4, 0.0);
        system_audio_frames(pointer, [0_f32].as_ptr(), 0, 0.0);
        assert!(matches!(
            receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
    }
}
