# Native macOS shell

MicDrop uses Rust for application state and the dictation pipeline. `micdrop-platform`
contains a narrow Objective-C bridge for AppKit and system APIs, compiled directly
by Clang and linked to Apple frameworks. There is no browser view or JavaScript
runtime. The supported deployment target is macOS 13.3 or newer.

## UI and controls

The menu bar app owns a small, nonactivating floating panel. It does not become the
key window, so starting or stopping dictation preserves the editor's input focus.
The panel displays elapsed time, the last transcript or error, a microphone level
width response, Start/Stop, Copy, Retry, Cancel, and an opacity slider. The menu can
hide or show the panel. App state, timer values, and audio levels arrive through
Rust channels; controls emit `UserAction` events. The UI thread never runs STT or
network cleanup.

The global **Control–Option–Space** shortcut uses Carbon's registered hotkey API:
key-down starts dictation, key-up stops it. The panel button separately toggles
hands-free recording.
A conflicting shortcut produces an explicit startup error. It does not install a
global keyboard event tap or collect unrelated keystrokes. Whole-word deletion is
available through `delete_word`, which sends Option–Delete only to a freshly
validated captured target through the “Delete previous word” menu command.

## Focus and insertion

`snapshot_focus` retains the target Accessibility element plus the foreground
process identity, bundle ID, and window title. It requires an exposed text-input
or selection element and rejects secure text fields. The controller captures this
at the start of dictation, before processing. `inject_text` checks that the same
app and same AX element still have focus at completion. When exposed by the app,
the selected range and field value must also match the capture-start snapshot.

Insertion first attempts the element's `AXSelectedText` setter. If the app does not
support that setter, single-line text is sent as Unicode CoreGraphics keyboard
events. Every chunk rechecks the target. Events have no modifier flags and do not
emit the Return key. The fallback refuses newlines, tabs, and control characters.
Recognized terminal apps also reject multiline AX insertion. The transcript stays
available for explicit Copy when safe insertion is unsupported. No clipboard
replacement is used as an automatic insertion fallback.

This cannot guarantee compatibility with every application. Password fields,
inaccessible editors, read-only/custom controls, and multiline controls without a
working selected-text setter may require manual paste. An app can change focus
between the last AX check and the OS processing a queued event; that OS race cannot
be eliminated with global keyboard event injection. Changing apps or fields while
STT/cleanup is in flight normally fails closed instead of redirecting text.

## Permissions and secrets

Build a bundle with `./scripts/bundle.sh`, then open `dist/MicDrop.app`. The bundle
contains microphone usage text and keeps its icon out of the Dock. The shell can
ask for microphone permission when dictation begins. Grant Accessibility in
System Settings → Privacy & Security to enable text insertion. Development CLI
runs may inherit the launching terminal's microphone permission; use the bundle
for the clearest permission identity.

API key helpers use a local generic-password Keychain item under service
`com.bombaylabs.micdrop.openai`, account `api-key`. The item is marked
`AfterFirstUnlockThisDeviceOnly`, so it is not a cloud-sync mechanism. Key text is
never included in native errors or bundle resources. Ad-hoc signing is adequate
for a local build; distributing the app requires the developer's own signing and
notarization workflow, and permission grants can need renewal after local rebuilds.

## Meeting system audio

`SystemAudioCapture::start` creates a ScreenCaptureKit stream and delivers mono
16 kHz Float32 frames through a bounded Rust channel. It captures application
output, excluding MicDrop's own audio. The microphone is a separate audio source
owned by the audio crate and can be mixed by the controller. System-audio startup
requests Screen & System Audio Recording permission if necessary; a restart may
be required after granting it. Audio capture has an error channel, and queue
overflow is surfaced rather than silently presented as a complete recording.

Only audio output is registered with the stream. No video buffers are delivered
to Rust or written to disk. ScreenCaptureKit still uses a display content filter
and a tiny, low-rate display configuration internally. This is not a virtual
microphone device or a CoreAudio driver, and it does not provide speaker identity.

Apple documents [16 kHz among the supported sample rates](https://developer.apple.com/documentation/screencapturekit/scstreamconfiguration/samplerate)
and [mono audio capture](https://developer.apple.com/documentation/screencapturekit/scstreamconfiguration/channelcount).

## Verification boundary

`cargo check -p micdrop-platform` compiles the Rust wrapper and the Objective-C
bridge against the local macOS SDK. Native rendering, TCC prompts, app-specific AX
behavior, and system audio require an interactive macOS session with permission.
They are not represented as completed by a compile-only check.
