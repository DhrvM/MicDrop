# Mac dictation parity plan

The comparison covers the seven areas requested for MicDrop. Wispr Flow's documentation establishes the expected workflows. It provides no matched measurements for this Mac. A parity claim requires running both builds with the same inputs, device, app versions and network conditions.

## Work order

1. Protect the destination and recorded speech first. Guard live mutations, cancellation, shortcut releases and interruption recovery. On a microphone fault, stop and preserve captured speech instead of silently switching inputs.
2. Make recovery and customization accessible from the menu bar. Keep literal snippets local and expose the full saved transcript before copying.
3. Verify local cleanup and recovery with networking disabled. Compare intentional corrections, literal mentions, repeated starts and mixed punctuation. Keep transcription quality and recognition timing with the separate evaluation effort.
4. Run the automated checks below. Complete the paired trials before calling the product equivalent or better.

## Evidence and release checks

| Area | MicDrop evidence | Remaining check |
| --- | --- | --- |
| Local recognition | Resident local model, timing fields in recovery records | Use the independent eval results for accuracy. Compare release-to-verified-insertion p50/p95 separately, including cleanup and UI time. |
| Capture and VAD | CoreAudio device identity checks, ambiguous name rejection, callback watchdog and buffered audio recovery | Test built-in, USB and Bluetooth microphones, including same-name devices, profile changes, disconnects, a silent room and unplugging while speaking. Check that partial audio survives and the next session starts. |
| Local cleanup | [Command replays and literal safety checks](validation.md), local autocorrect, and spoken formatting | Compare corrections and unintended edits on matched spontaneous dictation. Test with Wi-Fi off and an older profile. |
| Dictionary and snippets | Local editor, persisted changes, literal multiline snippets and explicit inline commands | Compare adding, finding, editing, deleting and invoking entries. In prose, say “insert snippet NAME finish snippet”. Test accidental expansion when discussing commands. Passive phrase triggers remain out of scope for this build. |
| Crash recovery | Journal, history preview and copy, abrupt process exit and mismatched record tests | Terminate at first preview, release, cleanup, native write and receipt persistence. Verify copy after relaunch, no duplicate delivery, and retained audio when available. |
| Insertion | Focus, value and UTF-16 selection checks. The 0.1.27 candidate adds targeted paste for Chrome, Slack, Outlook and Grok Bot. | Verify live insertion, spacing, undo, selection restoration, rich text, IME, terminal and protected fields. Use the unsent draft checks in [the stress guide](stress-test.txt). |
| Shortcut | Four presets, hold and hands-free modes, press/release detection in setup and conflict recovery | Exercise 100 physical holds, rapid taps, modifier-first release, cancel while held, sleep and relaunch. Check one session per hold and no stuck microphone. Repeat with two presses per session in hands-free mode. |

## Paired trials

Use a disposable document in TextEdit, Notes, Safari and Chrome text areas, Slack, VS Code and Terminal. Record app and OS versions, input route, cleanup setting and build. Alternate the product order. Use the same prerecorded speech through the same input path and at least 30 paired trials per app and condition. Record unsuccessful attempts separately so a fast failure cannot improve latency.

- Try an empty field, a selected phrase next to emoji, an edited caret, app switch, cancellation and a single Undo. Check the entire value, selection and formatting after each action.
- In Terminal use harmless plain text. Confirm multiline content never executes. In a test password field verify zero writes.
- Require zero wrong-field writes, duplicate insertions, destructive rollbacks, unintended submissions and lost recoverable drafts. Any incident blocks release.
- Compare verified delivery rate, single-undo restoration rate, recovery steps and p50/p95 release latency per app. Report counts and paired differences. Treat small or noisy differences as inconclusive. Record each product’s processing mode.

## Reference workflows

- [Flow desktop dictionary and snippets](https://docs.wisprflow.ai/articles/9639977157-view-shared-dictionary-words-and-snippets-in-the-admin-portal) and [snippet matching](https://docs.wisprflow.ai/articles/5784437944-create-and-use-snippets)
- [Flow transcript recovery and copy/paste shortcuts](https://docs.wisprflow.ai/articles/7971211038-fix-text-not-pasting-after-dictation)
- [Flow push-to-talk and cancellation](https://docs.wisprflow.ai/articles/6409258247-starting-your-first-dictation) and [hands-free mode](https://docs.wisprflow.ai/articles/6391241694-use-flow-hands-free)

## Reproduction

Run from the repository root on macOS. The library and notch preview checks need a desktop session. They use synthetic data.

```sh
scripts/cargo.sh test --workspace --offline
scripts/cargo.sh clippy --workspace --lib --bins --tests --offline -- -D warnings
sh scripts/tests/permissions.sh
sh scripts/tests/composer.sh
sh scripts/tests/composer-transaction.sh
sh scripts/tests/web-composer.sh
sh scripts/tests/insertion-safety.sh
sh scripts/tests/insertion-context.sh
sh scripts/tests/panel-state.sh
sh scripts/tests/carbon-handler.sh
sh scripts/tests/library.sh
sh scripts/tests/notch-preview.sh
```

Run `sh scripts/tests/composer-cross-process.sh` separately in a logged-in
macOS desktop session with Accessibility access. It briefly brings a
disposable editor to the foreground and targets that process with Command-V.
Use it between dictations. The editor reads a private pasteboard.

The [Chrome focus checks](validation.md#chrome-focus-and-insertion-in-0127)
open disposable browser windows. Real paste requires an explicit opt-in.
