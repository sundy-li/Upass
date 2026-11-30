# Upass · Private vault

**Free password management. Encrypted storage on your device.**

[Product website & screenshots](https://upass-vault.pages.dev/) · [Preview downloads](https://github.com/sundy-li/Upass/releases) · [Security design](docs/SECURITY.md)

**English** · [简体中文](README.zh-CN.md)

Upass stores your passwords and secure notes on your device. It works offline without an account. Each vault uses Argon2id to derive a key from your master password and AES-256-GCM to encrypt its contents. Cross-device sync is optional.

Built in Rust with [NSH 0.5.1](https://github.com/longbridge/nsh/tree/v0.5.1), Upass runs natively on macOS, Windows, Android and iOS. The published **0.4.1 release is a preview**. Start with the demo and keep an independent backup of your important credentials.

![Upass demo vault in English, light appearance](docs/en-light-vault.png)

[View the English dark appearance](docs/en-dark-vault.png).

## Getting started

On an Apple Silicon Mac running macOS 14 or later, unzip the macOS package and open `Upass.app`. For a build in this workspace, run `open dist/Upass-0.1.9/Upass.app`. The folder name stays fixed across upgrades. The app is ad-hoc signed, not notarized; you do not need to disable Gatekeeper. For other platforms, see the build table below.

1. Select **体验演示库** to try the demo without entering real credentials. To switch the initial Chinese interface to English, open settings (`⌘,` on Mac), then select **软件语言 → English**.
2. Create a real vault with a master password of at least 12 characters. Add a test entry, lock the vault, then unlock it again to check persistence. There is no master-password reset service.
3. Use separate vaults for separate purposes. Their files, salts and passwords are independent. **Vault names are not encrypted.** To test a backup, restore it into a *new* vault using the password from the time of backup; do not delete the original vault.

## Optional encrypted server sync (0.5 source preview)

Self-host one vault slot per vault, then manually sync from a phone or desktop. Devices encrypt before upload and resolve concurrent edits locally; the server never needs the master password. See the [deployment, pairing and conflict guide](server/README.md). This feature is in the source preview, not the published 0.4.1 binaries. No paid account is required.

## Biometric unlock

First unlock a real vault with its master password. In vault settings, under **Privacy and locking**, re-enter the password and choose **Enable biometrics for this vault**. The lock screen will then offer **Unlock with biometrics**. On Android, select **Always try biometrics first** on the lock screen to show the system prompt on subsequent unlocks. Back or Cancel returns to password entry; clear the checkbox to return to manual prompts. This is an opt-in for one vault on one device. macOS supports Touch ID, iOS supports Touch ID or Face ID, and Android uses a system-classified strong biometric. Windows uses the master password and does not provide Windows Hello.

The app does not store your master password or fingerprint. The OS protects access to the vault key; Upass still authenticates the encrypted vault before opening it. If authentication is cancelled, the device has no enrolled biometric or the enrollment changes, use the master password. Re-enable biometrics after changing the master password or moving to another device. Test success, cancellation, changes to enrollment and password fallback on a physical device before relying on it.

## Working with a vault

| Feature | Behavior and limits |
|---|---|
| Entries | Create logins, cards, notes, email accounts, identities and servers. Add custom secret fields, tags and favorites. Archive an item or move it to the trash and restore it later. Search does not scan passwords, TOTP seeds, secret-field values or notes. |
| Passwords and TOTP | Generate 16-, 24- or 32-character passwords. Check for missing, short or repeated passwords locally. Import Base32 or `otpauth://totp` seeds; SHA-1/256/512, six or eight digits and custom periods are supported. No HOTP or QR scanning. |
| History, attachments and sharing | Keep up to five previous passwords. Up to four attachments per entry, 1 MiB each; the whole vault is limited to 16 MiB. Exporting an attachment writes plaintext. An encrypted item share uses a separate passphrase, excludes history and cannot be revoked. |
| Backups and sync | Rotating backups retain the last seven changed UTC dates. By default they are on the same disk; use another location for protection against disk failure. Changing the master password does not re-encrypt old backups. Folder sync is manual: it appends encrypted snapshots and stops on divergence rather than merging concurrent edits. |
| 1Password and Enpass migration | Unlock a vault and choose **File → Import…** on macOS (Android: **Menu → Import / Export → Import**; other platforms: **Import / Export** in the toolbar). Choose a source and preview a **plaintext** 1Password `.1pux` v3 or Enpass 6 JSON export in a new vault. Confirm the selection and review the result before removing the source. 1PUX imports skip an already imported source ID; they do not sync later changes. Upass cannot use passkeys. Enpass import flattens supported folder/tag names, not folder trees, attachments or history. Import rollback restores the *entire* pre-import vault, not just one item. |
| Export | On macOS, **File → Export…** offers an encrypted backup or a plaintext export. `upass-portable` JSON includes archived and trashed entries, history, TOTP seeds and Base64 attachments. It is **plaintext**, not a restorable `.upass` backup. Keep plaintext imports and exports out of shared folders. |
| SSH | A server entry stores connection details and an optional password. Copy the connection command or credential when needed; there is no password autofill or key association. Create/import Ed25519 keys in separate SSH Key entries, enable the macOS agent and select it with `IdentityAgent ~/.upass-ssh/sign.sock`. Signing approvals support once, until lock or up to 168 hours (locking revokes early). Existing embedded server keys remain usable. |

**macOS menu bar:** **File** holds import, export, backup/recovery and receiving encrypted shares. **View** switches lists; **Items** creates, edits and duplicates entries. **Tools** opens password checks, vault sync or Chrome extension pairing. Opening a tool does not start a transfer or enable pairing. Appearance, language, shortcuts and biometric preferences remain in vault settings.

**macOS:** `⌘F` searches, `⌘N` creates an entry, `⌘S` saves a draft and `⌘L` locks (discarding unsaved edits). Quick Access defaults to `⌃⌥Space`; search and select with the arrow keys. Return opens the selected item’s actions; type to filter them and press Return to execute. Escape returns to the original query, then dismisses the panel. `⌘U` and `⌘T` still copy the username and TOTP directly. It does not type into other applications. Adjust shortcuts, language and light/dark themes in settings. In **Settings → Privacy and locking**, timed mode defaults to five minutes of inactivity and locks on sleep or screen lock. Enter a positive whole number of minutes to change the timeout, or choose **Stay unlocked until quit** to disable automatic locking, including on sleep or screen lock. Manual lock and authentication after restarting still apply. Copy buttons clear *their own* clipboard item after 30 seconds, not a newer item.

**Other platforms:** Timed mode locks on a background event or after the selected session duration (default: five minutes). Stay unlocked until quit disables both triggers. The macOS global Quick Access window, shortcut recorder and timed clipboard are not available. Phones show categories, entries and details as separate views and do not pair with the Chrome extension.

**Chrome (optional):** load the kit's `extension/` folder as an unpacked extension. Enable pairing in an unlocked real vault, and paste the session code into the extension popup, **not the website**. Grant access only to trusted HTTPS sites. Locking the app ends pairing; the extension does not submit logins for you. See the [English quick start](docs/START-HERE.en.txt).

## Build from source

Use the Rust toolchain in [`rust-toolchain.toml`](rust-toolchain.toml), the **NSH 0.5.1** CLI, and the platform SDKs. Install [just](https://just.systems/) and run `just` from the repository root to list tasks.

| Target | Command | Output / prerequisites |
|---|---|---|
| macOS 14+ | `just package-macos` | Xcode. Produces `dist/Upass-0.1.9/Upass.app`, a versioned ZIP and its SHA-256. |
| Windows x64 | `just package-windows` | Run on Windows with MSVC Build Tools and Windows SDK; unpack `Upass.zip` and run `Upass.exe`. On a Unix host with MinGW-w64 and the `x86_64-pc-windows-gnu` Rust target, `scripts/package-windows-gnu.sh` makes a portable preview. |
| Android 11+, arm64 | `just package-android` | JDK, SDK Platform 35, build-tools 35.0.0 and NDK r27. Set `ANDROID_HOME` and `ANDROID_NDK_HOME`. Use the final APK in `dist/android/`, not the intermediate NSH APK (which lacks the biometric host). |
| iOS 16+, arm64 | `just package-ios` | Xcode. Produces an unsigned device app. Add `--sign "$IOS_SIGN_IDENTITY" --profile "$IOS_PROFILE"` for an installable IPA; the profile must cover `app.upass.desktop`. |

For an Apple Silicon iOS simulator, install the `aarch64-apple-ios-sim` Rust target and package with `--target ios-simulator`. It is not a substitute for a Secure Enclave hardware test. For an Android release APK, replace `--debug` with `--keystore /path/to/release.keystore --key-alias YOUR_ALIAS` and supply `NSH_KEYSTORE_PASSWORD` through the environment. Do not commit signing material; the script does not produce a Play Store AAB.

The default Mac vault is `~/Library/Application Support/Upass/personal.upass`; named vaults live under `vaults/` in that directory. Windows uses `%LOCALAPPDATA%\Upass`, and mobile hosts use the app's private data directory. Transfer encrypted `.upass` backups, not biometric enrollment files. The vault uses Argon2id and AES-256-GCM; it reads format v1 and writes v2. Encryption at rest cannot protect data already visible on a compromised or unlocked device.

## GitHub Actions and local testing

The [workflow](.github/workflows/ci.yml) runs on pushes, pull requests and manual dispatch. Build jobs have read-only repository permissions and need no production signing secrets.

| Job | Automated checks | Preview artifact |
|---|---|---|
| macOS | Rust formatting, Clippy and unit tests; private-pasteboard and shortcut probes; AppKit UI, persistence and preferences; bundled extension matches source | Ad-hoc signed ZIP + SHA-256 |
| Windows x64 | Rust formatting, Clippy and unit tests; native MSVC package and ZIP contents | Portable ZIP |
| Android arm64 | Build and verify APK signature, biometric permission, Java host and native library | Debug-signed APK |
| iOS arm64 | Build the device app and verify its identifier, version and Face ID usage description | ZIP of unsigned `.app` |

Open **Actions → Test and package Upass → a run → Artifacts** to download `upass-<platform>-preview`. Artifacts are retained for 14 days. Ordinary runs do not publish. To publish a preview, update `Cargo.toml`, `Cargo.lock`, and the version/build in `nsh.json` on `main`, then run `just release 0.4.1` (substitute the new version). Only after all four packages pass does the release job create a prerelease and tag the tested commit. No store submission is performed. Temporary-vault tests cover wrong keys, cancellation, password rotation and vault isolation; a green build is not proof of successful fingerprint or Face ID authentication on a device.

```sh
just check
just qa-macos      # isolated persistence, UI and preferences
just verify macos  # verify the existing macOS package
just site-check    # validate both website languages
```

The package check also accepts `windows`, `android` (requires `ANDROID_HOME`) and `ios` (expects a ZIP containing the top-level `Upass.app/`, not an IPA). For implementation details see the [security design](docs/SECURITY.md) and [platform acceptance checklist](docs/PLATFORMS.md) (Chinese).
