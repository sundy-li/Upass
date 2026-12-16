# Locking, biometrics and SSH

[Home](../../README.md) · [Simplified Chinese](../zh/security.md)

## Auto-lock

In **Settings → Privacy and locking**, timed mode defaults to five minutes of inactivity and locks on sleep or screen lock. Enter a positive whole number of minutes to change the timeout, or choose **Stay unlocked until quit** to disable automatic locking, including on sleep or screen lock. Manual lock and authentication after restarting still apply. Copy buttons clear *their own* clipboard item after 30 seconds, not a newer item.

**Other platforms:** Timed mode locks on a background event or after the selected session duration (default: five minutes). Stay unlocked until quit disables both triggers. The macOS global Quick Access window, shortcut recorder and timed clipboard are not available. Phones show categories, entries and details as separate views and do not pair with the Chrome extension.

## Biometric unlock

First unlock a real vault with its master password. In vault settings, under **Privacy and locking**, re-enter the password and choose **Enable biometrics for this vault**. The lock screen will then offer **Unlock with biometrics**. On Android, select **Always try biometrics first** on the lock screen to show the system prompt on subsequent unlocks. Back or Cancel returns to password entry; clear the checkbox to return to manual prompts. This is an opt-in for one vault on one device. macOS supports Touch ID, iOS supports Touch ID or Face ID, and Android uses a system-classified strong biometric. Windows uses the master password and does not provide Windows Hello.

The app does not store your master password or fingerprint. The OS protects access to the vault key; Upass still authenticates the encrypted vault before opening it. If authentication is cancelled, the device has no enrolled biometric or the enrollment changes, use the master password. Re-enable biometrics after changing the master password or moving to another device. Test success, cancellation, changes to enrollment and password fallback on a physical device before relying on it.

## SSH Agent

A server entry stores connection details and an optional password. Copy the connection command or credential when needed; there is no password autofill or key association. Create/import Ed25519 keys in separate SSH Key entries, enable the macOS agent and select it with `IdentityAgent ~/.upass-ssh/sign.sock`. Signing approvals support once, until lock or up to 168 hours (locking revokes early). Server details show the connection command, not key management controls. Previously embedded server keys can still sign through the agent; they are not deleted or migrated. Existing `.pub` attachments remain in the attachments list.

Unlocking the vault does not authorize SSH to sign. On the first request, check the source, account and host key before approving. **Settings → SSH Agent → Sign directly with Touch ID** is on by default. With Touch ID enrolled for this vault, touching the sensor approves signing for the selected duration without an extra click. Turn it off to click Allow before verifying, or enter the master password and press Return. The **Until vault locks** and **Custom duration** options cover only that source process instance, login key, account and server host key. Editing an unrelated entry or saving a login from Chrome does not revoke it. Locking or quitting, disabling the agent, changing the master password or restoring the vault requires fresh approval. Archiving or deleting the approved key also revokes its grant.

**For IDEs and other local apps:** On the first connection, check the host fingerprint, account and key, select **Always trust this connection (all local apps)** and authenticate. Any app running as your macOS user can then use system SSH to log in with that exact combination while the vault is unlocked. This includes background processes and IDE plugins. Two servers sharing a host key are indistinguishable to the agent. This rule survives locking and restarting, but does not travel in vault backups. To remove these rules, choose **Settings → SSH Agent → Revoke all trusted SSH connections for this vault**. Locking stops new signatures; it does not disconnect an existing SSH session.

## Encrypted files

The default Mac vault is `~/Library/Application Support/Upass/personal.upass`; named vaults live under `vaults/` in that directory. Windows uses `%LOCALAPPDATA%\Upass`, and mobile hosts use the app's private data directory. Transfer encrypted `.upass` backups, not biometric enrollment files. The vault uses Argon2id and AES-256-GCM; the development desktop build creates v3 by default (Argon2id 256 MiB, 4 passes and a fresh wrapped data key per save). Mobile creation stays on v2 pending low-memory testing. Saving v1 writes v2, and existing v2 vaults are not automatically migrated. On macOS, sync all devices and verify an independent backup before using Tools → Upgrade Vault Encryption. For paired vaults create a separate named v3 copy, verify its local contents, re-enroll biometrics and browsers, and migrate via a new empty sync slot. Old connections and grants remain unchanged. Only independent vaults can be upgraded in place with a before-v3.upass backup. Storage format does not imply post-quantum transport. Encryption at rest cannot protect data already visible on a compromised or unlocked device.
