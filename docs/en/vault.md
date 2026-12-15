# Using your vault

[Home](../../README.md) · [Simplified Chinese](../zh/vault.md)

## Choose a vault

1. If the app opens in Chinese, open Settings (`⌘,` on Mac) and select **English** under **Language**. On the welcome screen, select **Try demo vault** to explore with sample logins. Demo changes are not saved.
2. Create a real vault with a master password of at least 12 characters. Add a test entry, lock the vault, then unlock it again to check persistence. There is no master-password reset service.
3. Use separate vaults for separate purposes. Their files, salts and passwords are independent. **Vault names are not encrypted.** To test a backup, restore it into a *new* vault using the password from the time of backup; do not delete the original vault.

**Delete a local vault:** lock Upass and open the vault chooser (macOS also offers **File → Manage local vaults…**). Select **Delete…** beside the vault, enter its master password and confirm permanent deletion. This removes its local vault file, default automatic backups, pairing and trust data, not other vaults, external backups, the server slot or other devices. This is file deletion, not secure disk erasure. The built-in private vault name remains available for creating a new vault.

## Entries, search and attachments

| Feature | Behavior and limits |
|---|---|
| Entries | Create logins, cards, notes, email accounts, identities and servers. Add custom secret fields, tags and favorites. Archive an item or move it to the trash and restore it later. Search does not scan passwords, TOTP seeds, secret-field values or notes. |
| Passwords and TOTP | Generate 16-, 24- or 32-character passwords. Check for missing, short or repeated passwords locally. Import Base32 or `otpauth://totp` seeds; SHA-1/256/512, six or eight digits and custom periods are supported. No HOTP or QR scanning. |
| History, attachments and sharing | Keep up to five previous passwords. Up to four attachments per entry, 1 MiB each; the whole vault is limited to 16 MiB. Exporting an attachment writes plaintext. An encrypted item share uses a separate passphrase, excludes history and cannot be revoked. |

**macOS menu bar:** **File** holds import, export, backup/recovery and receiving encrypted shares. **View** switches lists; **Items** creates, edits and duplicates entries. **Tools** opens password checks, vault sync or Chrome extension pairing. Opening a tool does not start a transfer or enable pairing. Appearance, language, shortcuts and biometric preferences remain in vault settings.

**macOS:** `⌘F` searches, `⌘N` creates an entry, `⌘S` saves a draft and `⌘L` locks (discarding unsaved edits). Quick Access defaults to `⌃⌥Space`; search and select with the arrow keys. Return opens the selected item’s actions; type to filter them and press Return to execute. Escape returns to the original query, then dismisses the panel. `⌘U` and `⌘T` still copy the username and TOTP directly. It does not type into other applications. Adjust shortcuts, language and light/dark themes in settings.

## Chrome extension

**Chrome (optional):** load the kit's `extension/` folder as an unpacked extension. On macOS, open **Tools → Extension pairing** in an unlocked real vault, and select session pairing or **Trust this browser…**. Paste the code into the extension popup, **not the website**. Grant access only to trusted HTTPS sites. Locking blocks reads, saves and fills in both modes. A trusted browser reconnects after you unlock this same vault and retains your per-site fill preferences. Revoke trust in the same desktop panel. If Upass has quit or just restarted, open and unlock it manually first. See the [English quick start](../START-HERE.en.txt).
