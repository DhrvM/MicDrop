# Native macOS shell

MicDrop uses Rust for application state and the dictation pipeline. `micdrop-platform`
contains a narrow Objective-C bridge for AppKit and system APIs, compiled directly
by Clang and linked to Apple frameworks. There is no browser view or JavaScript
runtime. The supported deployment target is macOS 13.3 or newer.

## UI and controls

The menu bar app owns a nonactivating notch chrome. It does not become the key
window, so starting or stopping dictation preserves the editor's input focus.
While idle, pure black wings sit in the menu-bar band on either side of the
camera housing, and nothing is drawn below the notch. The only idle mark is the
white seven-bar audio M, sized and centered on the menu-bar text line, with a
wider gap between the bars. While the user is speaking, those gaps stay at
least that wide and the bars keep pulsing
through the sound-wave poses and return to the M only after speech stops. Their
fill is a conic sweep of blue, violet, coral, and amber, turning clockwise once
every 7 seconds, with a faint glow around the bars. The menu bar item is that same still M and does not change
while recording. Hover, click, recording,
cleanup, or an error opens a pure black panel directly underneath, with the
timer, a three-line preview, and Start/Stop, Copy, Retry, and Cancel. Displays
without a notch keep that panel hidden until it is active. `micdrop preview`
opens this chrome with sample states and does not load a speech model. The
opacity slider is not part of this prototype. The menu can hide or show the
chrome. App state and timer values arrive through Rust channels; controls emit
`UserAction` events. The UI thread never runs STT or network cleanup.

A second nonactivating, click-through panel draws a small rotating rainbow halo
around the normal mouse pointer. It follows global mouse coordinates at 30 Hz
while recording and during subsequent cleanup; model loading does not activate
it. Reduce Motion freezes the rainbow. It never hides the system pointer or
intercepts clicks. The current drawing uses native AppKit/CoreGraphics paths;
no external UI toolkit is involved.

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

Live dictation additionally requires a readable full value and writable selected
text and selection range. The bridge owns one UTF-16 range, validates the full
expected value and caret, selects only that range, writes the new draft, and
checks the result. Native snapshot calls are serialized. Terminal apps use the
existing final-only path. The controller sends local partial/completed drafts to
the live range; final cleanup updates that range without a second insertion.
The panel shows a status message for live fields rather than duplicate text.

Cancellation attempts to restore the original selected text only when state
still matches. Before attempting a live write, the journal disables automatic
retry insertion: a crash or ambiguous write might leave text in the destination.
A verified rollback can re-enable retry. Copy and CLI transcript recovery remain
available for blocked records. AX checks are not an atomic transaction with the
other app; rich text, undo grouping, and compatibility require manual testing.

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
never included in native errors or bundle resources.

### Signing troubleshooting

`./scripts/bundle.sh` signs local builds ad hoc by default. Each rebuilt ad-hoc
bundle has a new code identity, so macOS can require Accessibility to be granted
again for the exact app path printed by the script, normally
`dist/MicDrop.app`.

If Settings already shows MicDrop as enabled but the app reports denied, quit
MicDrop, remove its old entry under Privacy & Security → Accessibility, and add
the current `dist/MicDrop.app` with the + button. Enable that entry and relaunch
the same app. For this checkout the path is
`/Users/dhruv/BombayLabs/MicDrop/dist/MicDrop.app`. This is an Accessibility issue;
granting Screen Recording or Full Disk Access does not resolve it. MicDrop checks
trust silently on every start attempt and requests the system prompt at most
once per denied episode, resetting the guard after trust is observed.

The permission-prompt fix does not itself authorize the new binary. macOS must
recognize a grant for the current app; the user performs that Settings change.
See Apple's [designated-requirement explanation](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements).

For a stable local development identity that is already installed, set
`MICDROP_SIGNING_IDENTITY` when building, for example:

```sh
MICDROP_SIGNING_IDENTITY='Apple Development: Your Name (TEAMID)' ./scripts/bundle.sh
```

The script uses that identity exactly, verifies the completed signature, and stops
if signing fails; it never falls back to ad-hoc signing. Switching from ad hoc to
a stable identity can reduce repeated permission prompts on later rebuilds, but
macOS does not guarantee that Accessibility grants made before the switch will
persist. Distributing the app requires the developer's own signing and
notarization workflow.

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
