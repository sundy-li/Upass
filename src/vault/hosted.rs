//! Local side of sync. No transport ever receives Records, passwords or vault keys.
use super::*;
use crate::model::Entry;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Head {
    pub rev: u64,
    pub bytes: Vec<u8>,
}
const BAD: &str = "Invalid or rolled-back sync history. No changes applied.";
const KEY: &str = "Different vault key. Use a new slot after changing the master password.";

impl Session {
    fn cache(&self, endpoint: &str) -> Result<PathBuf> {
        let d = self.disk.as_ref().ok_or(IO)?;
        Ok(d.path.with_file_name(format!(
            "hosted-{:x}.base",
            Sha256::digest(endpoint.as_bytes())
        )))
    }
    fn base(&self, endpoint: &str) -> Result<Option<Head>> {
        let f = match File::open(self.cache(endpoint)?) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(IO),
        };
        let mut buf = Vec::new();
        f.take(MAX + 9).read_to_end(&mut buf).map_err(|_| IO)?;
        if !(60..=MAX as usize + 8).contains(&buf.len()) {
            return Err(BAD);
        }
        let rev = u64::from_be_bytes(buf[..8].try_into().unwrap());
        if rev == 0 {
            return Err(BAD);
        }
        Ok(Some(Head {
            rev,
            bytes: buf.split_off(8),
        }))
    }
    pub(crate) fn remember(&self, endpoint: &str, head: &Head) -> Result<()> {
        let mut buf = Vec::with_capacity(head.bytes.len() + 8);
        buf.extend(head.rev.to_be_bytes());
        buf.extend(&head.bytes);
        write(&self.cache(endpoint)?, &buf, false)
    }
    pub(crate) fn reconcile(&mut self, endpoint: &str, head: Head) -> Result<Step> {
        let d = self.disk.as_ref().ok_or(IO)?;
        if read(&d.path)? != d.last {
            return Err(BAD);
        }
        let base = self.base(endpoint)?;
        if let Some(b) = &base
            && (head.rev < b.rev || (head.rev == b.rev && head.bytes != b.bytes))
        {
            return Err(BAD);
        }
        if head.rev == 0 {
            if !head.bytes.is_empty() {
                return Err(BAD);
            }
            return Ok(Step::Push(0, d.last.clone()));
        }
        let remote = d.authenticate(&head.bytes).map_err(|_| KEY)?;
        if d.last == head.bytes {
            self.remember(endpoint, &head)?;
            return Ok(Step::Done("Vault is up to date."));
        }
        let base = base.ok_or("No common base. Restore the server copy into a new local vault, or use a new server slot.")?;
        if base.bytes == head.bytes {
            return Ok(Step::Push(head.rev, d.last.clone()));
        }
        if base.bytes == d.last {
            self.install_remote(endpoint, &head, remote)?;
            return Ok(Step::Done(
                "Downloaded and authenticated the new version. Previous copy backed up.",
            ));
        }
        let ancestor = d.authenticate(&base.bytes)?;
        Ok(Step::Merge(Box::new(Merge::new(
            &ancestor, &self.data, &remote, head,
        ))))
    }
    fn install_remote(&mut self, endpoint: &str, head: &Head, remote: Records) -> Result<()> {
        let d = self.disk.as_mut().ok_or(IO)?;
        write(
            &d.path.with_file_name("before-hosted-sync.upass"),
            &d.last,
            false,
        )?;
        d.replace(head.bytes.clone())?;
        self.data = remote;
        self.remember(endpoint, head)
    }
    pub(crate) fn apply_merge(
        &mut self,
        endpoint: &str,
        plan: &Merge,
        choices: &[bool],
    ) -> Result<()> {
        let merged = plan.resolve(choices)?;
        let d = self.disk.as_mut().ok_or(IO)?;
        let bytes = seal(&merged, &d.key, &d.salt)?;
        write(
            &d.path.with_file_name("server-before-merge.upass"),
            &plan.remote.bytes,
            false,
        )?;
        write(
            &d.path.with_file_name("before-hosted-sync.upass"),
            &d.last,
            false,
        )?;
        d.replace(bytes)?;
        self.data = merged;
        // The next sync pushes only against this remote revision. If a third writer
        // wins meanwhile the next comparison is another three-way merge, not a force push.
        self.remember(endpoint, &plan.remote)
    }
}
pub(crate) enum Step {
    Done(&'static str),
    Push(u64, Vec<u8>),
    Merge(Box<Merge>),
}

// Unilateral edits (including deletion) are deterministic. Two different edits
// to the same entry always require a user choice. Never rebuild via Records::put:
// that would change timestamps, history and encrypted SSH key material.
pub(crate) struct Merge {
    remote: Head,
    clean: Records,
    conflicts: Vec<(Option<Entry>, Option<Entry>)>,
    label_conflict: Option<Vec<String>>,
}
impl Merge {
    fn new(base: &Records, local: &Records, other: &Records, remote: Head) -> Self {
        fn index(r: &Records) -> BTreeMap<u64, &Entry> {
            r.entries.iter().map(|e| (e.id, e)).collect()
        }
        let (b, l, r) = (index(base), index(local), index(other));
        let ids: BTreeSet<_> = b.keys().chain(l.keys()).chain(r.keys()).copied().collect();
        let mut clean = Records::default();
        let mut conflicts = Vec::new();
        for id in ids {
            let (b, l, r) = (
                b.get(&id).copied(),
                l.get(&id).copied(),
                r.get(&id).copied(),
            );
            let item = if l == r || r == b {
                l
            } else if l == b {
                r
            } else {
                conflicts.push((l.cloned(), r.cloned()));
                continue;
            };
            if let Some(e) = item {
                clean.entries.push(e.clone());
            }
        }
        let mut label_conflict = None;
        clean.labels = if local.labels == base.labels {
            other.labels.clone()
        } else {
            if other.labels != base.labels && local.labels != other.labels {
                label_conflict = Some(other.labels.clone());
            }
            local.labels.clone()
        };
        Self {
            remote,
            clean,
            conflicts,
            label_conflict,
        }
    }
    pub(crate) fn descriptions(&self) -> Vec<String> {
        fn summary(e: &Option<Entry>) -> String {
            e.as_ref().map_or_else(
                || "(deleted)".into(),
                |e| format!("{} · {}", e.title, e.updated),
            )
        }
        let mut rows: Vec<_> = self
            .conflicts
            .iter()
            .map(|(l, r)| {
                let mut fields = Vec::new();
                if let (Some(a), Some(b)) = (l, r) {
                    for (changed, name) in [
                        (a.kind != b.kind, "type"),
                        (a.title != b.title, "title"),
                        (a.account != b.account, "account"),
                        (a.secret != b.secret, "password"),
                        (a.otp != b.otp, "TOTP"),
                        (a.extra != b.extra, "address"),
                        (a.tags != b.tags, "tags"),
                        (a.custom != b.custom, "custom fields"),
                        (a.notes != b.notes, "notes"),
                        (a.attachments != b.attachments, "attachments"),
                        (a.agent_key != b.agent_key, "SSH key"),
                        (a.history != b.history, "history"),
                        (a.favorite != b.favorite, "favorite"),
                        (a.archived != b.archived, "archive"),
                        (a.trashed != b.trashed, "trash"),
                    ] {
                        if changed {
                            fields.push(name);
                        }
                    }
                }
                format!(
                    "Local: {} / Server: {}\n{}",
                    summary(l),
                    summary(r),
                    fields.join(", ")
                )
            })
            .collect();
        if self.label_conflict.is_some() {
            rows.push("Vault label list".into());
        }
        rows
    }
    fn resolve(&self, choices: &[bool]) -> Result<Records> {
        if choices.len() != self.conflicts.len() + usize::from(self.label_conflict.is_some()) {
            return Err("Choose a side for every conflict.");
        }
        let mut records = self.clean.clone();
        for ((l, r), other) in self.conflicts.iter().zip(choices) {
            if let Some(e) = if *other { r } else { l } {
                records.entries.push(e.clone());
            }
        }
        if let Some(labels) = &self.label_conflict
            && choices.last() == Some(&true)
        {
            records.labels.clone_from(labels);
        }
        if records.entries.len() > 10000 || records.labels.len() > 1024 {
            return Err("Merged vault exceeds its limits.");
        }
        Ok(records)
    }
}
