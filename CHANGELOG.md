# Upass changelog

## Unreleased

- Desktop vault creation now defaults to v3. On macOS, verified copies let paired vaults migrate without overwriting their original; eligible standalone vaults also support in-place upgrades. Mobile creation remains v2. Settings report the actual format.
- Hybrid TLS for hosted sync and pairing (`pq-sync`) and strict ML-DSA-65 verification (`pq-signatures`) remain opt-in build features. Existing vaults are not migrated automatically; check [compatibility](docs/SECURITY.md) before testing.
- Local MLX support is optional in Cargo. Apple Silicon release kits retain it by default; set `UPASS_LOCAL_AI=0` for a kit without MLX.

## [0.5.0 Preview 2 · build 36](docs/releases/0.5.0-preview.2.md)

- Unified Rust server and CLI, device pairing, sync summaries and local vault names.
- Private-by-default automation, service account administration, grant audit and rotation, optional GitHub Actions identity checks.
- In-memory recent items, sidebar sync feedback and manual release checks on macOS.

**Upgrade:** Existing automation references need explicit field permissions. Previously issued grants must be revoked separately.

## [0.5.0 Preview · build 35](https://github.com/sundy-li/Upass/releases/tag/v0.5.0)

Original 0.5.0 preview. Its tag and assets are unchanged.
