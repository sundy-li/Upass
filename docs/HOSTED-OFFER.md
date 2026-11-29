# Hosted sync: proposed offer, not a live service

**Decision:** ship one open self-hosted protocol first. Test demand for an operated service before building checkout or promising availability. Do not sell access to users' own data.

| Offer | Value | Boundary |
| --- | --- | --- |
| Local / self-hosted | Offline vault, full sync protocol, client-side merge, backup and export | Free; bring your own domain, storage and operational responsibility. |
| Managed personal | No server setup, device onboarding, monitored backups, restore assistance, longer encrypted history | Charge per account (with a documented storage/history allowance), not per device. Support can restore bytes, never recover a master password. |
| AI add-on (later) | Optional assisted workflows; first prefer on-device inference | Separate consent and entitlement. No sync-token access for AI. Never send an entire vault, passwords, recovery codes, private keys or TOTP seeds to a model. Do not take away existing offline features. |

**Test the economics:** invite a small opt-in cohort. Track activation (a second device successfully syncs), retention, restore requests and voluntary conversion without collecting entry names or contents. At the current limit a full vault is 16 MiB; 16 distinct revisions cost up to 256 MiB before replicas and backups. One upload and two downloads of a full-size vault per day is roughly 1.4 GiB of traffic per month. Measure the actual distribution plus off-site retention, payment fees, on-call and support before setting a price. An inexpensive individual subscription is a hypothesis, not evidence of willingness to pay.

**Before accepting payment:** independently review the client/protocol, drill recovery after database loss, provide explicit RPO/RTO and retention/deletion policies, and complete physical iOS/Android acceptance. Add tenant/account ownership, device-specific revocable credentials, recovery and deletion workflows, abuse/rate limits, quotas, billing webhooks with idempotency and privacy-safe monitoring. Isolate billing identities from vault slots. The current single-node SQLite service and shared per-vault token are for trusted self-hosting, not a public SaaS launch.

**Cancellation:** stop new managed writes after a published grace period; allow a documented download/migration window. Local unlock, decryption, merge, export and self-hosting must continue without contacting a billing system. Store subscriptions and AI usage in a separate control plane, never in the encrypted vault format.
