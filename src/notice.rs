//! Short user-facing notices for controller and delivery errors.
//! Callers should retain the original error for diagnostics.

pub use micdrop_platform::Notice;

/// Available UI actions. `actions` is a bit field of these values.
pub const COPY: i32 = 1;
pub const RETRY: i32 = 2;
pub const PERMISSIONS: i32 = 4;
pub const HISTORY: i32 = 8;

fn notice(title: &str, body: &str, actions: i32) -> Notice {
    Notice {
        title: title.into(),
        body: body.into(),
        actions,
    }
}

/// Turn an internal error into a concise, actionable notice.
pub fn describe(error: &str) -> Notice {
    let e = error.to_lowercase();

    if e.contains("clipboard") || e.contains("pasteboard") {
        return notice(
            "Couldn’t copy text",
            "Try Copy again or open History to select the text manually.",
            COPY | HISTORY,
        );
    }
    if e.contains("secure") || e.contains("password field") || e.contains("protected field") {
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
            "Click where you want to type, then hold the dictation shortcut and speak.",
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
    if e.contains("disconnected") || e.contains("stopped delivering audio") {
        return notice(
            "Microphone stopped",
            "Reconnect the microphone or choose another input in Sound settings.",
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
    if e.contains("openai") || e.contains("cleanup") {
        return notice(
            "Text cleanup unavailable",
            "Your local transcript is available in History.",
            COPY | HISTORY,
        );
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

fn paste_notice() -> Notice {
    notice(
        "Check your draft",
        "MicDrop couldn’t confirm the paste. If the text is missing, click Copy and paste it with ⌘V.",
        COPY | HISTORY,
    )
}

/// Describe a delivery failure using its journal method and diagnostic message.
/// `method` is one of paste, accessibility, unicode_events, none, or pending.
pub fn delivery(method: &str, safe_retry: bool, message: &str) -> Notice {
    let e = message.to_lowercase();
    if method == "paste" {
        return paste_notice();
    }
    if e.contains("clipboard") || e.contains("could not prepare paste") {
        return notice(
            "Paste stopped",
            "MicDrop couldn’t safely use the clipboard. Click Copy, then paste with ⌘V.",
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
    if e.contains("secure") || e.contains("password field") || e.contains("protected field") {
        return notice(
            "This field blocks dictation",
            "This secure field does not allow MicDrop to insert text. Use Copy if you need the transcript.",
            COPY | HISTORY,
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
            "Click the destination field, then use Copy to paste the transcript.",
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
            assert_eq!(n.title, "Check your draft");
            assert_eq!(n.body, "MicDrop couldn’t confirm the paste. If the text is missing, click Copy and paste it with ⌘V.");
            assert_eq!(n.actions & RETRY, 0);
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
}
