# Upass · Private vault

**Free password management. Encrypted storage on your device.** No account required. Upass works offline on macOS, Windows, Android and iOS.

**English** · [Simplified Chinese](README.zh-CN.md) · [Website](https://upass-vault.pages.dev/) · [Downloads](https://github.com/sundy-li/Upass/releases)

| Browse and inspect an item | Create an entry in dark mode |
| --- | --- |
| ![Filtered vault list beside the selected login’s details](docs/en-light-vault.png) | ![New entry editor with the vault list still visible](docs/en-dark-new-entry.png) |

## Design principles

**Security comes first.** Our goal is to let you replace 1Password without having to put your vault in the cloud. That is a design goal, not a claim of feature parity: Upass does not yet support passkeys. Check the [migration guide](docs/en/data.md) before switching.

**Zero bytes by default.** Upass stores your encrypted vault on your device. Unlocking it, searching for a login or saving a password sends zero bytes over the network. Sync is manual unless you opt this device into periodic foreground sync: your device encrypts the snapshot before upload, and your master password stays on your device.

## Install and try it

[0.5.0 Preview 2 (build 36) upgrade notes](docs/releases/0.5.0-preview.2.md) · [Self-hosting and CLI](docs/CLI.md). Back up before upgrading. Existing fields default to Private; previously issued grants are not automatically revoked.

1. **Apple Silicon Mac, macOS 14+:** Download the macOS ZIP from [Releases](https://github.com/sundy-li/Upass/releases), unzip it and open `Upass.app`. The preview is ad-hoc signed, not notarized. For other platforms, see the [platform guide](docs/en/build.md).
2. If the app opens in Chinese, open Settings (`⌘,` on Mac) and select **English** under **Language**. On the welcome screen, select **Try demo vault** to explore with sample logins. Demo changes are not saved.
3. Create your own vault with a master password of at least 12 characters. Add and save a test login, press `⌘L` on Mac, then unlock it again. There is no password reset service; keep an independent encrypted backup.

## Guides

- [Upass CLI](docs/CLI.md) — authenticated secret injection, scoped service grants and offline password audit

- [Using your vault](docs/en/vault.md) — entries, Quick Access, shortcuts and Chrome pairing
- [Locking and security](docs/en/security.md) — auto-lock, biometrics and SSH keys
- [Moving your data](docs/en/data.md) — import, export, backup, recovery and optional sync
- [Build and test](docs/en/build.md) — platform requirements, commands and preview packages
