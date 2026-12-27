# Designing MicDrop

The seven-bar M is both the identity and the input meter. Keep it quiet at rest. A user looking at their editor should be able to tell whether the microphone is on, whether speech is reaching it, and whether delivery succeeded.

## Work on one state

Run these from the repository root on macOS with Rust and Xcode Command Line Tools. The first build compiles the application dependencies. Model downloads, microphone access, Accessibility access and a cleanup key are unnecessary for preview.

```sh
./scripts/cargo.sh run -- preview --state speaking --display notch
./scripts/cargo.sh run -- preview --state error --display no-notch
./scripts/cargo.sh run -- preview --loop --reduce-motion
```

Focus the preview control window and use ← or → to step. A named state stays put unless you interact or pass `--loop`, which advances every 1.4 seconds. Drag the width slider to open the detailed view at 340–480 pt. These changes last for one preview session. Quit from that window. The two simulated layouts run on the actual desktop, so they cannot reproduce every physical screen or menu bar.

## State reference

| State | What to inspect |
| --- | --- |
| Loading | A distinct model-loading label. No recording timer or cursor halo. |
| Idle | Static white M in the left wing. Without a notch only the menu item remains. |
| Listening | Active gradient, recording dot and elapsed time. Quiet input leaves the bars still. |
| Speaking | The seven bars follow microphone energy. The preview repeats a one-second synthetic pattern. |
| Transcribing | Timer disappears. Color rotates more slowly while bars settle. |
| Cleaning | A distinct cleanup label while the text worker finishes. |
| Success | Green check and “Inserted” for 750 ms after verified, nonempty delivery without warnings. |
| Error | Amber explanation, detailed controls. A new production error opens details for five seconds. Preview holds it for inspection. |

Hover the panel or wings to inspect the transcript and actions. The menu also opens the panel on a display without a notch. Status text carries the meaning even without color. Reduce Motion keeps a static colored M, freezes the cursor gradient and skips animated resizing.

## Change the visuals

| File | Responsibility |
| --- | --- |
| [NotchTheme.h](../crates/platform/native/notch/NotchTheme.h) | Geometry and timing constants, noise threshold and amplitude smoothing |
| [WaveformView.m](../crates/platform/native/notch/WaveformView.m) | Seven-bar poses, menu template, blue #0894FF, violet #C959DD, coral #FF2E54 and amber #FF9004 |
| [NotchController.m](../crates/platform/native/notch/NotchController.m) | Nonactivating panels, screen geometry, controls and preview window |
| [NotchState.h](../crates/platform/native/notch/NotchState.h) | Display strings and phase values mirrored by Rust |
| [preview.rs](../src/preview.rs) | Simulated levels, state order and preview actions |
| [App icon](brand/micdrop-app-icon.svg) | Editable 1024-unit source. Run `./scripts/build-icon.sh` to regenerate `target/MicDrop.icns`. |
| [Black mark](../resources/micdrop-audio-m-black.svg) and [motion study](../resources/micdrop-audio-m-animated.svg) | Original vector studies. The native mark uses wider spacing for menu-bar legibility. |

The compact panel is 38 pt tall, with 46 pt on either side of the camera. Details default to 340 × 156 pt. A 200 ms resize connects the two. The meter uses a 55 ms attack and 190 ms decay. A full recording color cycle takes seven seconds. The icon uses the cool end of the palette to distinguish it from the active microphone.

## Check a change

Run `./scripts/tests/panel-state.sh` for headless state and meter tests. Run `./scripts/tests/notch-preview.sh` on a logged-in desktop for two brief simulated AppKit sessions. Include before and after captures with the same preview arguments, display scaling and motion setting. Use synthetic transcripts in public screenshots. Check a real camera housing, auto-hidden menu bar, external display, full-screen app and keyboard focus separately before shipping.

To export the native component views as PNGs for a design review, run the following commands. The test renders only its own views with simulated text. Reduce Motion is enabled except for an additional speech-peak frame when the system allows motion.

```sh
mkdir -p target/notch-previews
MICDROP_SNAPSHOT_DIR="$PWD/target/notch-previews" ./scripts/tests/notch-preview.sh
```
