<h1 align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="docs/images/micdrop.png">
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/micdrop-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/micdrop.gif">
    <img src="docs/images/micdrop-dark.gif" width="360" alt="MicDrop">
  </picture>
</h1>

<p align="center">
  Dictate offline on your Mac. No subscription or weekly word limit.<br>
  Hold <kbd>Control</kbd> + <kbd>Option</kbd> + <kbd>Space</kbd>, speak, and release to type.
</p>

<p align="center">
  <a href="https://github.com/DhrvM/MicDrop/releases/download/v0.1.34/MicDrop-0.1.34-macos-arm64.dmg"><strong>Download MicDrop for Mac ↓</strong></a><br>
  Apple silicon · macOS 13.3 or later · Free and open source
</p>

<p align="center">
  <img src="docs/images/micdrop-notes.gif" width="860" alt="MicDrop expands below the MacBook Pro notch. Holding Control, Option and Space while speaking adds “A quiet morning in the city.” to a note. Releasing the keys confirms insertion."><br>
  <sub>Simulated dictation in Apple Notes on a 14-inch MacBook Pro</sub>
</p>

## Why MicDrop?

MicDrop works offline with no weekly cap. [Wispr Flow requires internet](https://docs.wisprflow.ai/articles/2772472373-what-is-flow) and [limits free dictation](https://wisprflow.ai/pricing). [Handy](https://handy.computer/docs) also runs locally and lets you pick a model. MicDrop bundles one so you can start dictating right after setup.

In supported apps, words appear as you speak. On a MacBook, the notch shows when MicDrop is listening and when your text lands.

### How fast is local dictation?

After the first preview, MicDrop updates your draft about every **250 ms**. In a [real-time replay](docs/benchmarks/0.1.34.md#how-much-work-remains-when-you-stop), MicDrop needed a median of **25 ms** to finish recognizing speech after the audio ended. Cleanup and insertion take additional time.

We tested 30 English recordings on an M5 Pro MacBook Pro. Both apps used Parakeet v3 on Metal and were about equally fast on whole files.

| Median result | MicDrop | Handy 0.10.3 |
| --- | ---: | ---: |
| Warm file transcription | 48 ms | 48.5 ms |
| Peak memory during file transcription | 269 MB | 287 MB |
| Desktop memory while idle | 143 MB | 46 MB |

MicDrop keeps its speech model ready between recordings. Handy had no visible speech worker during the idle test. [Benchmark details and accuracy](docs/benchmarks/0.1.34.md) · [Live preview comparison](docs/benchmarks/live-preview.md)

Speech recognition and text cleanup run on your Mac.

## Try it in Notes

1. Open the downloaded DMG, drag **MicDrop** to **Applications**, then open it.
2. Allow **Microphone** so MicDrop can hear you and **Accessibility** so it can type for you.
3. Open Notes and click in a new note. Hold **Control + Option + Space**, say “A quiet morning in the city,” then release.

<details>
<summary>What does the MicDrop panel look like?</summary>

Hover over the panel to see the transcript and recording controls.

<p align="center">
  <img src="docs/images/dictation.png" width="400" alt="MicDrop showing a live transcript of “A quiet morning in the city.” with Stop, Copy, Retry and Cancel controls">
</p>

A green check confirms that MicDrop inserted the text.

<p align="center">
  <img src="docs/images/inserted.png" width="256" alt="A green checkmark and the word Inserted confirm the text reached your note">
</p>

</details>

<details>
<summary>macOS blocked MicDrop?</summary>

[Version 0.1.34](https://github.com/DhrvM/MicDrop/releases/tag/v0.1.34) is ad-hoc signed. Check the DMG against the SHA-256 checksum on the release page. If it matches and you trust the app, go to **System Settings → Privacy & Security → Open Anyway**.

</details>

## Make it yours

- **Go hands-free.** Click **Start** in the panel, then **Stop** when you're done.
- **Get names right.** Add names and unusual spellings to **Dictionary** in the menu bar.
- **Reuse text.** Add your email sign-off to **Snippets** as “signature” and say “insert snippet signature.”
- **Recover a draft.** If text doesn't appear, copy it from **Dictation History**.

[Release notes](https://github.com/DhrvM/MicDrop/releases) · [Build from source](docs/guide.md#build-from-source) · [Report a bug](https://github.com/DhrvM/MicDrop/issues/new) · [MIT license](LICENSE)
