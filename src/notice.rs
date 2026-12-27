//! Short user-facing notices for controller and delivery errors.
//! Callers should retain the original error for diagnostics.

pub use micdrop_platform::Notice;

/// Available UI actions. `actions` is a bit field of these values.
pub const COPY: i32 = 1;
pub const RETRY: i32 = 2;
pub const PERMISSIONS: i32 = 4;
pub const HISTORY: i32 = 8;
pub const UNCHANGED_REPLACEMENT_TITLE: &str = "Same word heard twice";

fn notice(title: &str, body: &str, actions: i32) -> Notice {
    Notice {
        title: title.into(),
        body: body.into(),
        actions,
    }
}

pub fn unchanged_replacement_hint() -> Notice {
    notice(
        UNCHANGED_REPLACEMENT_TITLE,
        "Text inserted. For a different spelling, try “Replace the last word with spelled S A R A” while dictating.",
        0,
    )
}

pub fn is_unchanged_replacement_hint(notice: &Notice) -> bool {
    notice.title == UNCHANGED_REPLACEMENT_TITLE && notice.actions == 0
}

/// Turn an internal error into a concise, actionable notice.
pub fn describe(error: &str) -> Notice {
    let e = error.to_lowercase();

    if e.contains("multiple microphones") || e.contains("more than one microphone") {
        return notice(
            "Choose a microphone",
            "Clear MicDrop’s microphone setting, then choose the default in System Settings › Sound › Input.",
            0,
        );
    }
    if e.contains("no microphone named")
        || ((e.contains("configured microphone")
            || e.contains("named microphone")
            || e.contains("microphone '"))
            && (e.contains("not found") || e.contains("missing") || e.contains("unavailable")))
    {
        return notice(
            "Microphone not found",
            "Reconnect it, choose another input in System Settings › Sound › Input, or clear MicDrop’s microphone setting.",
            0,
        );
    }
    if e.contains("no input") || e.contains("no microphone input") || e.contains("no audio input") {
        return notice(
            "No microphone input",
            "Connect a microphone and choose it in System Settings › Sound › Input.",
            0,
        );
    }

    if e.contains("clipboard") || e.contains("pasteboard") {
        return notice(
            "Couldn’t copy text",
            "Try Copy again or open History to select the text manually.",
            COPY | HISTORY,
        );
    }
    if e.contains("secure") || e.contains("password field") || e.contains("protected") {
        return notice(
            "Protected field",
            "For privacy, dictation is off here. Click a regular text field to start.",
            0,
        );
    }
    if e.contains("no focused") || e.contains("focus an editable") || e.contains("focus is missing")
    {
        return notice(
            "Choose a text field",
            "Click where you want text to appear, then use the dictation shortcut to speak.",
            0,
        );
    }
    if e.contains("paste was requested") || e.contains("unverified paste") {
        return paste_notice();
    }
    if e.contains("focus")
        || e.contains("field changed")
        || e.contains("live draft may remain")
        || e.contains("restoration was unsafe")
    {
        return notice(
            "Check your draft",
            "The destination changed during dictation. Check the field, then use Copy if the text is missing.",
            COPY | HISTORY,
        );
    }
    if e.contains("accessibility")
        && (e.contains("not authorized")
            || e.contains("permission")
            || e.contains("enable")
            || e.contains("grant")
            || e.contains("denied"))
    {
        return notice(
            "Allow Accessibility access",
            "Enable MicDrop in System Settings → Privacy & Security → Accessibility, then try again.",
            PERMISSIONS,
        );
    }
    if e.contains("microphone")
        && (e.contains("access") || e.contains("permission") || e.contains("enable"))
    {
        return notice(
            "Allow microphone access",
            "Enable MicDrop in System Settings → Privacy & Security → Microphone, then try again.",
            PERMISSIONS,
        );
    }
    if e.contains("no failed dictation")
        || e.contains("no retry source")
        || e.contains("no dictation available to retry")
    {
        return notice(
            "Nothing to retry",
            "No interrupted recording is available to retry. Check History for saved text.",
            HISTORY,
        );
    }
    if e.contains("disk")
        || e.contains("storage")
        || e.contains("recovery write")
        || e.contains("no space")
    {
        return notice(
            "Could not save dictation",
            "Check available disk space. Review History for any saved transcript.",
            HISTORY | COPY,
        );
    }
    if e.contains("model")
        || e.contains("recognizer")
        || e.contains("transcription failed")
        || e.contains("transcrib")
        || e.contains("speech work queue")
    {
        return notice(
            "Speech model unavailable",
            "Check the speech model setup, then try again.",
            0,
        );
    }
    if e.contains("no speech") || e.contains("empty transcript") || e.contains("no transcript") {
        return notice(
            "No speech detected",
            "Try again and speak closer to the microphone.",
            0,
        );
    }
    if e.contains("default microphone changed") {
        return notice(
            "Microphone changed",
            "Start a new dictation to use the new input.",
            0,
        );
    }
    if e.contains("disconnected") {
        return notice(
            "Microphone disconnected",
            "Reconnect the microphone or choose another input in Sound settings.",
            0,
        );
    }
    if e.contains("stalled")
        || e.contains("microphone stall")
        || e.contains("no audio received")
        || e.contains("stopped delivering audio")
    {
        return notice(
            "Microphone stalled",
            "No audio arrived. Check the microphone, then start a new dictation.",
            0,
        );
    }
    if e.contains("microphone") || e.contains("audio capture") || e.contains("overflow") {
        return notice(
            "Microphone stopped",
            "Check the microphone, then start a new dictation.",
            0,
        );
    }
    if e.contains("cancel") {
        return notice("Dictation cancelled", "Your dictation was cancelled.", 0);
    }
    if e.contains("delivery") || e.contains("insert") {
        return notice(
            "Check your draft",
            "Check the destination. If the text is missing, click Copy and paste it with ⌘V.",
            COPY | HISTORY,
        );
    }
    notice(
        "Couldn’t finish dictation",
        "Try again in a text field. If the problem continues, restart MicDrop.",
        0,
    )
}

/// Explain a session failure after capture or transcription. `retryable` means
/// the saved recording can safely be retried; a partial live draft may also exist.
pub fn session_failure(error: &str, retryable: bool, has_final_text: bool) -> Notice {
    let e = error.to_lowercase();
    if e.contains("live draft may remain")
        || e.contains("restoration was unsafe")
        || e.contains("unsafe live rollback")
    {
        return notice(
            "Check your draft",
            "A live draft may remain. Check it before dictating again. Open History if text is missing.",
            HISTORY | if has_final_text { COPY } else { 0 },
        );
    }
    if e.contains("audio recovery write failed") {
        return notice(
            "Could not save dictation",
            "Check available disk space. Review History for any saved transcript.",
            HISTORY,
        );
    }
    if e.contains("overflow") || e.contains("lost ") {
        let body = if retryable {
            if has_final_text {
                "Check the draft, then choose Retry to transcribe the saved portion if needed."
            } else {
                "Choose Retry to transcribe the saved portion."
            }
        } else {
            "Check History for saved text, then start a new dictation."
        };
        return notice(
            "Audio was dropped",
            body,
            HISTORY | if retryable { RETRY } else { 0 } | if has_final_text { COPY } else { 0 },
        );
    }
    let fallback = describe(error);
    let title = if e.contains("speech work queue") || e.contains("speech queue") {
        "Speech queue full"
    } else {
        fallback.title.as_str()
    };
    let fallback_body = if e.contains("speech work queue") || e.contains("speech queue") {
        "Check History for saved text, then start a new dictation."
    } else {
        fallback.body.as_str()
    };
    if retryable {
        return notice(
            title,
            if has_final_text {
                "Check the draft, then choose Retry to transcribe the saved portion if needed."
            } else {
                "Choose Retry to transcribe the saved portion."
            },
            RETRY | HISTORY | if has_final_text { COPY } else { 0 },
        );
    }
    notice(title, fallback_body, HISTORY)
}

fn paste_notice() -> Notice {
    notice(
        "Check the original field",
        "MicDrop couldn’t confirm the paste. If the text is missing, click Copy and press ⌘V in that field.",
        COPY | HISTORY,
    )
}

fn paste_focus_changed_notice() -> Notice {
    notice(
        "Check the original field",
        "Focus moved before MicDrop could confirm the paste. Copy only if the text is missing.",
        COPY | HISTORY,
    )
}

fn paste_protected_notice() -> Notice {
    notice(
        "Check the original field",
        "The destination became protected before MicDrop could confirm the paste. Use Copy or History if text is missing.",
        COPY | HISTORY,
    )
}

fn paste_unreadable_notice() -> Notice {
    notice(
        "Check the original field",
        "MicDrop couldn’t read the draft or selection. Check the field before pasting again.",
        COPY | HISTORY,
    )
}

fn paste_caret_unconfirmed_notice() -> Notice {
    notice(
        "Check the cursor",
        "The text matches. Click where you want to keep typing. No need to paste again.",
        COPY | HISTORY,
    )
}

fn paste_unchanged_notice() -> Notice {
    notice(
        "Draft looks unchanged",
        "If your words are missing, click Copy, return to the field and press ⌘V.",
        COPY | HISTORY,
    )
}

fn paste_changed_notice() -> Notice {
    notice(
        "Check for missing text",
        "The draft changed. Open History to copy only the missing words.",
        COPY | HISTORY,
    )
}

/// Describe a delivery failure using its journal method and diagnostic message.
/// `method` is one of paste, accessibility, unicode_events, none, or pending.
pub fn delivery(method: &str, safe_retry: bool, message: &str) -> Notice {
    let e = message.to_lowercase();
    if e.contains("secure") || e.contains("password field") || e.contains("protected") {
        if method == "paste" {
            return paste_protected_notice();
        }
        return notice(
            "Protected field",
            "This protected field blocked insertion. Use Copy or History to recover the transcript.",
            COPY | HISTORY,
        );
    }
    if method == "paste" {
        if e.contains("paste matched once, but a second check was unavailable") {
            return notice(
                "Check the original field",
                "The draft matched once. Check it before using Copy to avoid a duplicate.",
                COPY | HISTORY,
            );
        }
        if e.contains("draft matches, but the caret could not be confirmed") {
            return paste_caret_unconfirmed_notice();
        }
        if e.contains("draft appears unchanged") {
            return paste_unchanged_notice();
        }
        if e.contains("draft changed unexpectedly") {
            return paste_changed_notice();
        }
        if e.contains("focus")
            || e.contains("field changed")
            || e.contains("selection changed")
            || e.contains("app changed")
            || e.contains("destination changed")
        {
            return paste_focus_changed_notice();
        }
        if e.contains("unreadable")
            || e.contains("didn’t share enough")
            || e.contains("didn't share enough")
        {
            return paste_unreadable_notice();
        }
        if e.contains("clipboard") || e.contains("could not prepare paste") {
            return notice(
                "Check the original field",
                "MicDrop couldn’t confirm the paste after a clipboard change. Use Copy only if the text is missing.",
                COPY | HISTORY,
            );
        }
        return paste_notice();
    }
    if method == "none" {
        if e.contains("selection is invalid or ambiguous") {
            return notice(
                "Check the selection",
                "Click Copy, select one range in the field, then press ⌘V.",
                COPY | HISTORY,
            );
        }
        if e.contains("selected text range is invalid") {
            return notice(
                "Check the selection",
                "Click Copy, return to the field, select the text, then press ⌘V.",
                COPY | HISTORY,
            );
        }
        if e.contains("original selection became unreadable") {
            return notice(
                "Check the field",
                "Click Copy, return to the field, then press ⌘V.",
                COPY | HISTORY,
            );
        }
        if e.contains("original text became unreadable") {
            return notice(
                "Check the field",
                "Click Copy, return to the field, then press ⌘V.",
                COPY | HISTORY,
            );
        }
        if e.contains("the draft changed") {
            return notice(
                "Draft changed",
                "MicDrop held your text because the draft changed. Review it before using Copy.",
                COPY | HISTORY,
            );
        }
        if e.contains("selected text already matches") {
            return notice(
                "Text already matches",
                "The selected text already matches the transcript. Review it before using Copy.",
                COPY | HISTORY,
            );
        }
    }
    if e.contains("clipboard") || e.contains("could not prepare paste") {
        return notice(
            "Clipboard unavailable",
            "MicDrop couldn’t prepare the clipboard. Use Copy or History to recover the transcript.",
            COPY | HISTORY,
        );
    }
    if e.contains("accessibility") && e.contains("denied") {
        return notice(
            "Accessibility is off",
            "Open Permissions to allow insertion. Click Copy to recover this transcript.",
            COPY | PERMISSIONS,
        );
    }
    if e.contains("multiline") || e.contains("multi-line") || e.contains("single line") {
        return notice(
            "Check your draft",
            "Automatic insertion stopped because the text spans lines. Review it in History before pasting.",
            COPY | HISTORY,
        );
    }
    if e.contains("no focused field") || e.contains("no focused") || e.contains("focus is missing")
    {
        return notice(
            "Choose a text field",
            "Click the destination field, then use Copy if you need the transcript.",
            COPY | HISTORY,
        );
    }
    if e.contains("focus")
        || e.contains("field changed")
        || e.contains("changed during")
        || e.contains("app changed")
        || e.contains("selection changed")
    {
        return notice(
            "Check your draft",
            "The destination changed during dictation. Check the field, then use Copy if the text is missing.",
            COPY | HISTORY,
        );
    }
    if e.contains("disk")
        || e.contains("storage")
        || e.contains("recovery update")
        || e.contains("status could not be saved")
    {
        return notice(
            "Check your draft",
            "Check the destination. Use Copy if the text is missing, and review History for saved text.",
            COPY | HISTORY,
        );
    }
    if safe_retry {
        return notice(
            "Text wasn’t inserted",
            "Click a text field and choose Retry, or click Copy to paste manually.",
            COPY | RETRY | HISTORY,
        );
    }
    notice("Check your draft", "MicDrop couldn’t confirm insertion. If any text is missing, click Copy and paste it with ⌘V.", COPY | HISTORY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_uses_copy_guidance_without_retry() {
        for safe_retry in [false, true] {
            let n = delivery("paste", safe_retry, "paste status unknown");
            assert_eq!(n.title, "Check the original field");
            assert_eq!(n.body, "MicDrop couldn’t confirm the paste. If the text is missing, click Copy and press ⌘V in that field.");
            assert_eq!(n.actions & RETRY, 0);
            assert_eq!(n.actions & (COPY | HISTORY), COPY | HISTORY);
        }
    }

    #[test]
    fn paste_delivery_distinguishes_focus_protection_and_unreadable_fields() {
        let changed = delivery(
            "paste",
            true,
            "The focused field changed while MicDrop was verifying insertion. Use Copy.",
        );
        assert_eq!(changed.title, "Check the original field");
        assert_eq!(
            changed.body,
            "Focus moved before MicDrop could confirm the paste. Copy only if the text is missing."
        );
        assert_eq!(changed.actions, COPY | HISTORY);

        let unreadable = delivery(
            "paste",
            true,
            "Paste was requested. The original text or selection was unreadable.",
        );
        assert_eq!(unreadable.title, "Check the original field");
        assert!(unreadable
            .body
            .contains("couldn’t read the draft or selection"));
        assert_eq!(unreadable.actions & RETRY, 0);

        let clipboard_after_request = delivery(
            "paste",
            true,
            "The clipboard changed before insertion. Use Copy.",
        );
        assert_eq!(clipboard_after_request.title, "Check the original field");
        assert!(clipboard_after_request.body.contains("confirm the paste"));
        assert!(!clipboard_after_request
            .body
            .contains("couldn’t prepare the clipboard"));
        assert_eq!(clipboard_after_request.actions & RETRY, 0);

        let protected = delivery(
            "paste",
            true,
            "The field became protected during verification",
        );
        assert!(protected.body.contains("destination became protected"));
        assert_eq!(protected.actions, COPY | HISTORY);
    }

    #[test]
    fn paste_delivery_classifies_final_text_and_caret_samples_without_retry() {
        let once = delivery(
            "paste",
            true,
            "Paste matched once, but a second check was unavailable. Check the field before continuing.",
        );
        assert_eq!(once.title, "Check the original field");
        assert_eq!(
            once.body,
            "The draft matched once. Check it before using Copy to avoid a duplicate."
        );
        assert_eq!(once.actions, COPY | HISTORY);

        let caret = delivery(
            "paste",
            true,
            "Paste was requested. The resulting draft matches, but the caret could not be confirmed.",
        );
        assert_eq!(caret.title, "Check the cursor");
        assert!(caret.body.contains("No need to paste again"));
        assert_eq!(caret.actions, COPY | HISTORY);

        let unchanged = delivery(
            "paste",
            true,
            "Paste was requested. The draft appears unchanged.",
        );
        assert_eq!(unchanged.title, "Draft looks unchanged");
        assert!(unchanged.body.contains("return to the field"));
        assert_eq!(unchanged.actions, COPY | HISTORY);

        let unreadable = delivery(
            "paste",
            true,
            "Paste was requested. The draft or selection was unreadable for verification.",
        );
        assert_eq!(unreadable.title, "Check the original field");
        assert!(unreadable
            .body
            .contains("couldn’t read the draft or selection"));
        assert_eq!(unreadable.actions, COPY | HISTORY);

        let mismatch = delivery(
            "paste",
            true,
            "Paste was requested. The draft changed unexpectedly.",
        );
        assert_eq!(mismatch.title, "Check for missing text");
        assert!(mismatch.body.contains("copy only the missing words"));
        assert_eq!(mismatch.actions, COPY | HISTORY);
        for notice in [caret, unchanged, unreadable, mismatch] {
            assert_eq!(notice.actions & RETRY, 0);
        }
    }

    #[test]
    fn unchanged_replacement_hint_has_no_actions_or_transcript_content() {
        let hint = unchanged_replacement_hint();
        assert_eq!(hint.title, "Same word heard twice");
        assert!(hint.body.contains("Text inserted"));
        assert!(hint.body.contains("spelled S A R A"));
        assert_eq!(hint.actions, 0);
        assert!(is_unchanged_replacement_hint(&hint));
    }

    #[test]
    fn preflight_failures_do_not_claim_a_paste_was_attempted() {
        let protected = delivery("none", true, "Dictation into protected fields is disabled");
        assert_eq!(protected.title, "Protected field");
        assert!(!protected.body.to_lowercase().contains("paste"));
        assert_eq!(protected.actions, COPY | HISTORY);

        let clipboard = delivery("none", true, "Could not preserve your clipboard");
        assert_eq!(clipboard.title, "Clipboard unavailable");
        assert!(!clipboard.body.to_lowercase().contains("paste"));
        assert_eq!(clipboard.actions & RETRY, 0);

        let field = delivery("none", true, "No focused text field");
        assert_eq!(field.title, "Choose a text field");
        assert!(!field.body.to_lowercase().contains("paste"));
    }

    #[test]
    fn composer_preflight_errors_get_specific_guidance_without_retry() {
        let cases = [
            (
                "The selection is invalid or ambiguous. Use Copy.",
                "Check the selection",
            ),
            (
                "The selected text range is invalid. Use Copy.",
                "Check the selection",
            ),
            (
                "The original selection became unreadable. Use Copy.",
                "Check the field",
            ),
            (
                "The original text became unreadable. Use Copy.",
                "Check the field",
            ),
            (
                "The draft changed. Check the field and use Copy.",
                "Draft changed",
            ),
            (
                "The selected text already matches the transcript. Use Copy if needed.",
                "Text already matches",
            ),
        ];
        for (message, title) in cases {
            let n = delivery("none", true, message);
            assert_eq!(n.title, title, "{message}");
            assert_eq!(n.actions & RETRY, 0, "{message}");
            assert_eq!(n.actions & (COPY | HISTORY), COPY | HISTORY, "{message}");
        }
    }

    #[test]
    fn setup_errors_cannot_copy_an_unrelated_transcript() {
        for err in [
            "No focused text field in Finder",
            "Focus an editable field in another app before dictating",
            "Dictation into protected fields is disabled",
        ] {
            assert_eq!(describe(err).actions, 0);
        }
        let multiline = delivery(
            "none",
            true,
            "This field requires manual paste for multiline or tabbed text. Use Copy.",
        );
        assert!(!multiline.body.contains("confirm the paste"));
        assert_eq!(multiline.actions & RETRY, 0);
    }

    #[test]
    fn permissions_and_no_speech_do_not_offer_retry() {
        let permission = describe("macOS has not authorized Accessibility");
        assert_ne!(permission.actions & PERMISSIONS, 0);
        assert_eq!(permission.actions & RETRY, 0);
        assert_eq!(describe("No speech detected").actions & RETRY, 0);
    }

    #[test]
    fn missing_retry_source_does_not_promise_recovery() {
        let n = describe("No failed dictation is available to retry");
        assert_eq!(n.title, "Nothing to retry");
        assert_eq!(n.actions & RETRY, 0);
    }

    #[test]
    fn method_delivery_uses_retry_only_when_safe() {
        assert_ne!(delivery("unicode_events", true, "").actions & RETRY, 0);
        assert_eq!(delivery("accessibility", false, "").actions & RETRY, 0);
    }

    #[test]
    fn microphone_setup_and_capture_errors_give_specific_guidance() {
        let cases = [
            (
                "Multiple microphones named 'USB'",
                "Choose a microphone",
                "System Settings › Sound › Input",
                "Clear MicDrop’s microphone setting",
            ),
            (
                "No microphone named \"USB\"; list input devices first",
                "Microphone not found",
                "Reconnect it",
                "clear MicDrop’s microphone setting",
            ),
            (
                "No audio input device",
                "No microphone input",
                "Connect a microphone",
                "System Settings › Sound › Input",
            ),
            (
                "Default microphone changed",
                "Microphone changed",
                "Start a new dictation",
                "new input",
            ),
            (
                "Microphone disconnected",
                "Microphone disconnected",
                "Reconnect the microphone",
                "Sound settings",
            ),
            (
                "Microphone \"Built-in Microphone\" stopped delivering audio for 3 seconds; reconnect it or select another input",
                "Microphone stalled",
                "No audio arrived",
                "new dictation",
            ),
        ];
        for (error, title, first, second) in cases {
            let n = describe(error);
            assert_eq!(n.title, title, "{error}");
            assert!(n.body.contains(first), "{error}: {}", n.body);
            assert!(n.body.contains(second), "{error}: {}", n.body);
            assert_eq!(n.actions & RETRY, 0, "{error}");
        }
    }

    #[test]
    fn session_failure_retries_only_saved_safe_audio_and_respects_existing_text() {
        let overflow = session_failure(
            "Microphone overflow; recording saved for retry",
            true,
            false,
        );
        assert_eq!(overflow.title, "Audio was dropped");
        assert!(overflow
            .body
            .contains("Retry to transcribe the saved portion"));
        assert_ne!(overflow.actions & RETRY, 0);

        let unavailable = session_failure("Microphone overflow", false, false);
        assert_eq!(unavailable.title, "Audio was dropped");
        assert!(unavailable.body.contains("start a new dictation"));
        assert_eq!(unavailable.actions & RETRY, 0);

        let text_exists = session_failure("transcription failed", true, true);
        assert_eq!(text_exists.title, "Speech model unavailable");
        assert!(text_exists.body.contains("Check the draft"));
        assert!(text_exists.body.contains("Retry"));
        assert_ne!(text_exists.actions & RETRY, 0);
    }

    #[test]
    fn unsafe_live_rollback_never_offers_retry() {
        let n = session_failure(
            "live draft may remain because restoration was unsafe",
            true,
            false,
        );
        assert_eq!(n.title, "Check your draft");
        assert!(n.body.contains("Check it before dictating again"));
        assert_eq!(n.actions & RETRY, 0);
        assert_eq!(n.actions & HISTORY, HISTORY);
        assert_eq!(n.actions & COPY, 0);
    }

    #[test]
    fn recovery_write_failure_has_no_retry_or_copy_action() {
        let n = session_failure("Audio recovery write failed: disk full", true, false);
        assert_eq!(n.title, "Could not save dictation");
        assert!(n.body.contains("available disk space"));
        assert_eq!(n.actions & RETRY, 0);
        assert_eq!(n.actions & COPY, 0);
        assert_ne!(n.actions & HISTORY, 0);
    }
}
