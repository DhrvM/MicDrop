# Local signing and Accessibility troubleshooting

MicDrop must keep a stable code identity between builds so macOS can recognize a previously authorized app. Ad-hoc signing binds its designated requirement to the executable hash; changing the executable can invalidate the permission even while Settings shows an enabled entry.

## One-time local setup

With the user's approval, run `scripts/setup-local-signing.sh --install`. It creates **MicDrop Local Development** in the login Keychain, trusted for code signing only. The private key remains in Keychain; temporary certificate-generation files are removed. This is a local development identity, not an Apple Developer ID or notarized release. The script does not grant Accessibility or microphone access.

Quit MicDrop and run `scripts/bundle.sh`. It selects that identity automatically, or honors `MICDROP_SIGNING_IDENTITY`. It signs and verifies a staged bundle before replacing `dist/MicDrop.app`, refuses to replace a running app, and refuses to silently downgrade an existing certificate-signed app to ad-hoc signing. Keep using the same certificate and app path; recreating the certificate changes the identity.

The October 17 installation was approved by the user. Two actual release executables with different hashes retained the same designated requirement:

```text
identifier "com.bombaylabs.micdrop" and certificate leaf = H"f3efabbfbb481db4bea83926ac0692f6d900496d"
```

## Verify permission from the app bundle

Launch the permission-only command through LaunchServices so the check is attributed to MicDrop:

```sh
open -n -W dist/MicDrop.app --args permissions --output /private/tmp/micdrop-permissions.json
cat /private/tmp/micdrop-permissions.json
```

This checks Accessibility without capturing audio, loading speech models, accessing Keychain, or injecting text. `accessibility_granted: true` confirms the OS check; it does not prove compatibility with any particular text field. Launching an unsigned CLI from a terminal may have different permission attribution.

If access is denied, add the exact `dist/MicDrop.app` to the relevant Privacy & Security page and enable it manually. The page on the tested macOS 27.0.1 system is labeled **Device Control and Data Access**; older systems use **Accessibility**.

If re-adding does not work, inspect MicDrop-specific TCC logs before asking the user to repeat it. On October 17 the log explicitly reported `Failed to match existing code requirement` and showed the old ad-hoc hash alongside the new certificate requirement. Removing/re-adding in Settings had retained the stale requirement. The targeted recovery was:

```sh
tccutil reset Accessibility com.bombaylabs.micdrop
```

This removes only MicDrop's Accessibility approval. The user must add/enable the app again afterward. Do not reset all applications, edit the TCC database, or automate granting privacy access. Verify the app's own check after the manual grant. On October 17, the fresh grant after this targeted reset was verified: the exact installed app returned `accessibility_granted: true`. Live text-field insertion remains a separate device test.

## Panel behavior

An error expands the panel for five seconds. Repeated UI refreshes do not extend that deadline. Cancel dismisses it; a deliberate new Start/Retry can show the same error again. Hover or Show can reveal an expired error for inspection. Recording and processing keep the panel open normally. `scripts/tests/panel-state.sh` exercises these state transitions without creating windows, capturing audio, or posting keystrokes.
