//! Local side of sync. No transport ever receives Records, passwords or vault keys.
use super::*;
use crate::model::Entry;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Delta {
    pub added: usize,
    pub deleted: usize,
    pub changed: usize,
    pub total: usize,
}
impl Delta {
    pub fn between(before: &Records, after: &Records) -> Self {
        fn live(r: &Records) -> BTreeMap<u64, &Entry> {
            r.entries
                .iter()
                .filter(|e| !e.trashed)
                .map(|e| (e.id, e))
                .collect()
        }
        let mut old = live(before);
        let current = live(after);
        let mut diff = Self {
            total: current.len(),
            ..Default::default()
        };
        for (id, e) in current {
            match old.remove(&id) {
                None => diff.added += 1,
                Some(prev) if prev != e => diff.changed += 1,
                _ => {}
            }
        }
        diff.deleted = old.len();
        diff
    }
}
pub(crate) struct Upload {
    pub bytes: Vec<u8>,
    pub delta: Delta,
}
#[derive(Default, Clone, Copy)]
pub(crate) struct Info {
    pub rev: u64,
    pub modified: Option<i64>,
    pub needs_count: bool,
    pub delta: Delta,
}
pub(crate) struct Head {
    pub info: Info,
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
            info: Info {
                rev,
                ..Default::default()
            },
            bytes: buf.split_off(8),
        }))
    }
    pub(crate) fn remember(&self, endpoint: &str, head: &Head) -> Result<()> {
        let mut buf = Vec::with_capacity(head.bytes.len() + 8);
        buf.extend(head.rev.to_be_bytes());
        buf.extend(&head.bytes);
        write(&self.cache(endpoint)?, &buf, false)
    }
    /// Only send a conditional GET when the encrypted local vault still equals the last shared head.
    pub(crate) fn clean_revision(&self, endpoint: &str) -> Result<Option<u64>> {
        let d = self.disk.as_ref().ok_or(IO)?;
        Ok(self
            .base(endpoint)?
            .filter(|h| h.bytes == d.last)
            .map(|h| h.rev))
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
            return Ok(Step::Push(
                0,
                Upload {
                    bytes: d.last.clone(),
                    delta: Delta::between(&Records::default(), &self.data),
                },
            ));
        }
        let remote = d.authenticate(&head.bytes).map_err(|_| KEY)?;
        if d.last == head.bytes {
            self.remember(endpoint, &head)?;
            return Ok(Step::Done(Info {
                delta: Delta {
                    total: self.data.entries.iter().filter(|e| !e.trashed).count(),
                    ..Default::default()
                },
                ..head.info
            }));
        }
        let base = base.ok_or("No common base. Restore the server copy into a new local vault, or use a new server slot.")?;
        if base.bytes == head.bytes {
            return Ok(Step::Push(
                head.rev,
                Upload {
                    bytes: d.last.clone(),
                    delta: Delta::between(&remote, &self.data),
                },
            ));
        }
        if base.bytes == d.last {
            let delta = Delta::between(&self.data, &remote);
            self.install_remote(endpoint, &head, remote)?;
            return Ok(Step::Done(Info { delta, ..head.info }));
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
        let bytes = seal(&merged, &d.key, &d.salt, d.last.starts_with(V3))?;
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
    Done(Info),
    Push(u64, Upload),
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
    pub(crate) fn descriptions(&self, english: bool) -> Vec<String> {
        let summary = |e: &Option<Entry>| -> String {
            e.as_ref().map_or_else(
                || {
                    if english {
                        "(deleted)"
                    } else {
                        "（已删除）"
                    }
                    .into()
                },
                |e| format!("{} · {}", e.title, e.updated),
            )
        };
        let loc = |en, zh| if english { en } else { zh };
        let mut rows: Vec<_> = self
            .conflicts
            .iter()
            .map(|(l, r)| {
                let mut fields = Vec::new();
                if let (Some(a), Some(b)) = (l, r) {
                    for (changed, name) in [
                        (a.kind != b.kind, loc("type", "类型")),
                        (a.title != b.title, loc("title", "名称")),
                        (a.account != b.account, loc("account", "账号")),
                        (a.secret != b.secret, loc("password", "密码")),
                        (a.otp != b.otp, "TOTP"),
                        (a.extra != b.extra, loc("address", "地址")),
                        (a.tags != b.tags, loc("tags", "标签")),
                        (a.custom != b.custom, loc("custom fields", "自定义字段")),
                        (a.notes != b.notes, loc("notes", "备注")),
                        (a.attachments != b.attachments, loc("attachments", "附件")),
                        (a.agent_key != b.agent_key, loc("SSH key", "SSH 密钥")),
                        (a.history != b.history, loc("history", "历史")),
                        (a.favorite != b.favorite, loc("favorite", "收藏")),
                        (a.archived != b.archived, loc("archive", "归档")),
                        (a.trashed != b.trashed, loc("trash", "回收站")),
                    ] {
                        if changed {
                            fields.push(name);
                        }
                    }
                }
                format!(
                    "{}: {} / {}: {}\n{}",
                    loc("Local", "本机"),
                    summary(l),
                    loc("Server", "服务器"),
                    summary(r),
                    fields.join(", ")
                )
            })
            .collect();
        if self.label_conflict.is_some() {
            rows.push(loc("Vault label list", "保管库标签列表").into());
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
