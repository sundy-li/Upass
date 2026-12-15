# Migration, backup and sync

[Home](../../README.md) · [Simplified Chinese](../zh/data.md)

## Import and export

| Feature | Behavior and limits |
|---|---|
| 1Password and Enpass migration | Unlock a vault and choose **File → Import…** on macOS (Android: **Menu → Import / Export → Import**; other platforms: **Import / Export** in the toolbar). Choose a source and preview a **plaintext** 1Password `.1pux` v3 or Enpass 6 JSON export in a new vault. Confirm the selection and review the result before removing the source. 1PUX imports skip an already imported source ID; they do not sync later changes. Upass cannot use passkeys. Enpass import flattens supported folder/tag names, not folder trees, attachments or history. Import rollback restores the *entire* pre-import vault, not just one item. |
| Export | On macOS, **File → Export…** offers an encrypted backup or a plaintext export. `upass-portable` JSON includes archived and trashed entries, history, TOTP seeds and Base64 attachments. It is **plaintext**, not a restorable `.upass` backup. Keep plaintext imports and exports out of shared folders. |

## Backup and recovery

Rotating backups retain the last seven changed UTC dates. By default they are on the same disk; use another location for protection against disk failure. Changing the master password does not re-encrypt old backups. Folder sync is manual: it appends encrypted snapshots and stops on divergence rather than merging concurrent edits.

To test a backup, restore the `.upass` file into a new vault using the master password from the time of backup. Verify the records before changing the original vault.

## Optional encrypted server sync (0.5 source preview)

Self-host one vault slot per vault, then manually sync from a phone or desktop. After a successful sync or restore, the URL and token are saved encrypted on that device for that vault, not in the snapshot. Next time, unlock and choose **Sync now**, or explicitly enable automatic sync on this device. New clients check every minute while browsing an unlocked vault, not during editing. Divergence disables automatic sync pending manual review. Use **Forget connection** to remove them locally before switching servers or tokens. Devices encrypt before upload and resolve concurrent edits locally; the server never needs the master password. See the [deployment, pairing and conflict guide](../../server/README.md). This feature is in the source preview, not the published 0.4.1 binaries. No paid account is required.
