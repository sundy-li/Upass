# Self-hosted encrypted sync (0.5 source preview)

Upass works offline without this service. Deploy it only if you want to share a vault across your devices. The `server/` code is MIT licensed. See the [proposed managed offer](../docs/HOSTED-OFFER.md) for the distinction between self-hosting and a future subscription. No hosted subscription, analytics or cloud AI is required. The 0.4.1 binaries do not implement this protocol.

## Run directly with host Supervisor (no Docker)

Use a private directory owned by an unprivileged service account. Example below assumes `/srv/upass-sync` on Linux; on macOS a directory such as `$HOME/.local/share/upass-sync` works as well. As that account, from `server/`, run:

```sh
ROOT=/srv/upass-sync  # replace with your writable service directory
umask 077
mkdir -p "$ROOT/app" "$ROOT/data"
# Source checkout: build at repository root. In the macOS kit use ../upass instead.
(cd .. && cargo build --release --locked -p upass-cli)
install -m 700 ../target/release/upass "$ROOT/app/upass"
export PATH="$ROOT/app:$PATH" UPASS_DB="$ROOT/data/sync.db"
```

Copy `upass-server.ini.example` to the existing host Supervisor include directory (Homebrew on Apple Silicon: `/opt/homebrew/etc/supervisor.d/upass-server.ini`). Replace `/srv/upass-sync` throughout with the actual **absolute path** and set `user=` to the service account (or omit it for Supervisor running as that same non-root user). The Rust executable binds only `127.0.0.1:18765`; keep a trusted HTTPS proxy, such as Tailscale Serve, in front of it. Do not publish the HTTP port.

```sh
sudo supervisorctl reread
sudo supervisorctl update upass-server
sudo supervisorctl status upass-server
# Maintenance: sudo supervisorctl restart upass-server
```

For a **new** slot only, run `UPASS_DB="$ROOT/data/sync.db" upass server --provision` as the service account. For an existing server, stop the original writer, migrate a consistent SQLite backup (including all slots), and start only the new service. No token rotation or re-pairing is needed. Keep the old database offline as a backup; do not roll back to a stale copy after new writes.

### Local Web Admin

One `upass server` process serves sync and local admin on separate listeners. Run `upass server web` on the host to open http://127.0.0.1:18766 and get a single-use two-minute login code. The session lasts 15 minutes. Set HOME and UPASS_DB consistently for the service and local administrator. Never forward the admin listener. Use `--admin-bind 127.0.0.1:PORT` to change its port, or `--no-admin` for sync only. Both configured ports must be available. The Docker loopback listener is internal to the container, not published.

## Alternative: Docker Compose

Use Docker Compose on a host with persistent local disk. Point a DNS name at it and allow inbound TCP 80/443. Caddy obtains a publicly trusted certificate. The app requires HTTPS with a trusted public CA, including on phones: do not disable certificate checks or expose the internal HTTP port.

```sh
cd server
export SYNC_DOMAIN=sync.example.org  # replace with your DNS name
# Save SYNC_DOMAIN in your deployment environment for subsequent compose commands.
docker compose up --build -d
docker compose exec -T sync upass server --provision --base-url "https://$SYNC_DOMAIN"
```

The last command provisions **one** vault and prints a private sync link. Without `--base-url`, prepend your HTTPS origin to the printed path, keeping its `#token=…` fragment. Paste only into Upass. The app removes the fragment before networking. Treat the entire link as a credential. Never put a token in a query string, browser, issue, screenshot or log. The token authorizes reads and writes to only this slot; it is **not** the master password. There is no public signup or list-vaults route. Provision a different slot for each vault/user. To revoke a lost token, run `docker compose exec -T sync upass server --rotate <vault-id>` and give the replacement to the remaining devices. This does not recall downloaded data.

## Pair by QR code

Upgrade `upass` and restart the service with the same SQLite database (Docker: rebuild the image). First publish a snapshot using the owner token as described below. On the server, use an interactive terminal with the same UPASS_DB: `upass server --pair https://YOUR_DOMAIN/v1/vaults/VAULT_ID --role reader` (Docker: `docker compose exec sync upass server --pair https://YOUR_DOMAIN/v1/vaults/VAULT_ID --role reader`). QR rendering is built in. Alternatively use Tools → Pair and Manage Devices on the owner's Mac. Use `editor` for two-way sync. Never display a QR in logs, a shared terminal or a recording. Check that the supplied HTTPS URL points to this exact server.

Scan in the new Android app, verify the server and role, and type the six digits shown by that device on the issuing side. The server accepts only one claim per invite and one active invitation per slot; a new invitation replaces the previous one. Invitations expire in five minutes. The joining device generates its own credential; approval registers its digest. The server also stores the device label, grant time and last sync request time. Approval alone does not decrypt the snapshot; enter the original master password locally. Revoke on the owner Mac or use `upass server --remove-member MEMBER_ID`. Revocation does not remove offline copies.

## Connect two devices

1. On device A, back up and unlock a real vault. Open **Tools → Vault sync… → Encrypted server sync** on macOS (on other platforms: **Settings → Encrypted server sync**), paste the private sync link, and select **Sync now**. This publishes an encrypted snapshot to the empty slot. Demo vaults cannot sync.
2. On device B (desktop or phone), open **Restore from sync server…** on the lock screen. Paste a private sync link and choose **Download encrypted snapshot**. Next choose an **unused local vault name**, enter the **original vault's master password**, and verify to restore. Do not select Create vault: that would create a different key. Restore authenticates the snapshot locally and never replaces an existing vault.
3. After editing, open the same sync panel and sync. Sync is **manual by default**. New clients can opt in per device to a check every minute while browsing an unlocked vault. Divergence disables automatic sync for manual review. Offline unlock does not need the server. After a successful sync or restore, this device encrypts the URL and token separately from the vault snapshot. Unlock the same local vault and select **Sync now** to reuse the connection. **Forget connection** removes the saved pair from this device; it does not revoke the server token or erase sync history. An in-flight upload can finish after locking, but a late result cannot change a new session.

## A shared family vault (self-hosted preview)

Create a **separate vault, master password and server slot** for family items. Never invite anyone to a slot containing personal items: every member can decrypt the entire shared vault. The operator runs `upass server --add-member VAULT_ID --role editor` (or `reader`, the default) locally against the same database. Keep the member ID; deliver that person's token and the shared vault master password via separate private channels. Do not hand out the original owner's sync token. The member restores the slot to an unused local name. Editors sync ordinary changes to the same encrypted history; a reader can modify a local copy but cannot publish changes.

Remove a member with `upass server --remove-member MEMBER_ID`. This stops future server reads and writes with that token; other members keep their tokens. It **cannot** recall cached credentials, downloaded snapshots or the shared decryption password. For a departure involving sensitive data, rotate the actual website passwords, change the shared vault password, provision a new slot and give only remaining members new credentials. Rotating only the owner token does not revoke any member token. Restoring an older server backup can restore old permissions; recheck revocations. This is slot-level access, not individually wrapped family keys, a public invite link or an account recovery service.

## CI field grants (administrator inventory)

Register a sealed grant from a trusted vault owner with `upass server --service-grant grant.json --task nightly-build --days 7`. Supply only a non-sensitive task label; never put a credential in a label or upload the CI token or the local rotation receipt. `upass server --service-list` lists IDs, labels, Unix timestamps and registration state locally. It is not a public endpoint, access log or field-freshness report. `upass server --service-revoke GRANT_ID` removes the retrievable bundle and keeps a tombstone preventing its re-registration. Upgrade all administrator scripts together; do not mix old writers with the new inventory. Previously deleted grants have no history. Restoring an old database can undo revocations.

## What happens on conflict?

The server keeps a numbered head for each vault. `GET` returns the latest snapshot and a quoted revision (`204`, revision `0` for a new slot). `PUT` accepts an `application/octet-stream` vault envelope and requires `If-Match` for the observed revision. One SQLite transaction checks the parent, advances the head and stores the complete encrypted snapshot. Two writers based on the same parent cannot both win; the loser gets `409` and keeps its local edits. Sync again after a network error or stale write; there is no force-push button.

The client keeps its last shared **encrypted** base locally. An unchanged device fast-forwards. If both sides changed, Upass performs a local three-way comparison by stable entry ID. Independent edits are combined in a draft; edits to the same entry, edit/delete conflicts and competing vault label-list changes need an explicit side. Entries are selected whole, including password history, attachments and SSH key fields, not merged by timestamp. Choose **Apply merge locally**, inspect or edit the result, then **Sync now** again to publish. If another device wrote in the meantime, review again. Cancel leaves both copies untouched. There are no Git repositories or server-side plaintext merges.

Before replacing a local snapshot, the app saves `before-hosted-sync.upass` beside the vault. A merge also saves `server-before-merge.upass`. These are rolling, encrypted recovery copies, not permanent backups. Restore into a **new** vault to compare a discarded side. If the common base is missing and the vaults differ, the client refuses to guess. Preserve a local backup and restore the server copy separately. After a master-password change, publish to a **new slot** and re-pair other devices. Older snapshots still use their original password.

## Deployment and recovery boundaries

- Keys and master passwords never enter the sync protocol. The server stores the existing client-side Argon2id/AES-256-GCM vault envelope, not an export. It rejects ordinary JSON and wrong-format uploads. A server without the key cannot prove that arbitrary bytes supplied by a custom client are genuine ciphertext; official clients authenticate before opening a snapshot. Protect the database and backups against offline password guessing.
- The operator can see vault IDs, token hashes, revision numbers, sizes, request times and client IPs. A malicious host can withhold data or replay an older authentic snapshot under a new revision. TLS, local revision checks and AEAD do not prove global freshness. Keep independent encrypted backups; this is a trusted consistency service, not a Byzantine-safe log.
- Max snapshot 16 MiB; newest 16 revisions retained per slot (up to ~256 MiB plus database overhead and backups). No incremental uploads or indefinite history. A low storage limit on the underlying volume is not a substitute for monitoring free space. Never enable proxy logging of headers/bodies. Keep only the HTTPS proxy internet-facing. This single-node preview has no multi-tenant SLA or payment handling.
- The named `vaults` volume holds `/data/sync.db`; `certs` holds TLS private material. **Do not** run `docker compose down -v` unless you intend to destroy them. Back up with SQLite's online backup API or stop the sync service and snapshot the whole volume. Encrypt off-host backups, restrict access and test restores. Restoring an older database can roll the head back; do not force existing devices to accept it. Start a new slot from a verified device if needed.
- To recover one of the retained revisions, take a consistent offline DB copy, select the single `versions.body` for the desired `slot, rev` with SQLite on a trusted machine, and save it as a `.upass` file. Restore it locally into a new vault with the original master password. Never replace `slots.head` in production to perform a restore.

From the project root: `just sync-test` tests authorization and concurrent writes; `just sync-e2e` runs the Rust client against an isolated TLS endpoint with disposable vaults (Python 3, OpenSSL and desktop Rust build prerequisites). No production service is contacted.
