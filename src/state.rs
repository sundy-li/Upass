use crate::{
    model::{Entry, Kind, Records, Result},
    privacy,
    vault::Session,
};
use nsh_core::prelude::*;
use std::{cell::RefCell, rc::Rc};
#[derive(Clone, PartialEq, Eq)]
pub enum Filter {
    All,
    Star,
    Type(Kind),
    Risk,
    Archive,
    Trash,
    Tag(String),
}
impl Filter {
    pub fn label(&self) -> &str {
        match self {
            Self::All => "全部条目",
            Self::Star => "收藏夹",
            Self::Type(k) => k.label(),
            Self::Risk => "密码检查",
            Self::Trash => "回收站",
            Self::Archive => "已归档",
            Self::Tag(name) => name,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Inspector {
    Detail,
    Edit(Option<u64>),
    NewTag,
    AddTags(u64),
    ManageTag(u8),
    Share(u64),
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Browse,
    Settings,
    Rekey,
}
#[derive(Clone, Copy)]
pub struct Store {
    pub root: Signal<Result<std::path::PathBuf>>,
    pub prefs: Signal<crate::preferences::Prefs>,
    pub vault_name: Signal<String>,
    pub session: Signal<Option<Rc<RefCell<Session>>>>,
    pub bridge: Signal<Option<Rc<crate::extension::Bridge>>>,
    #[cfg(target_os = "macos")]
    pub ssh_grant: Signal<Option<Rc<crate::ssh_login::Grant>>>,
    #[cfg(target_os = "macos")]
    pub password_broker: Signal<Option<Rc<crate::ssh_login::approval::Broker>>>,
    #[cfg(target_os = "macos")]
    pub password_prompt: Signal<Option<Rc<crate::ssh_login::approval::Prompt>>>,
    #[cfg(target_os = "macos")]
    pub agent: Signal<Option<Rc<crate::key_agent::Agent>>>,
    #[cfg(target_os = "macos")]
    pub agent_prompt: Signal<Option<Rc<crate::key_agent::Prompt>>>,
    pub filter: Signal<Filter>,
    pub query: Signal<String>,
    pub selected: Signal<Option<u64>>,
    pub page: Signal<Page>,
    pub rev: Signal<u64>,
    pub epoch: Signal<u64>,
    pub quick: Signal<bool>,
    pub hotkey_failed: Signal<bool>,
    pub recording_hotkey: Signal<bool>,
    pub audit: Signal<u8>,
    pub tag_target: Signal<String>,
    pub message: Signal<String>,
}
impl Store {
    pub fn new() -> Self {
        let root = crate::vault::home();
        Self {
            prefs: signal(
                root.as_ref()
                    .map(|p| crate::preferences::Prefs::load(p))
                    .unwrap_or_default(),
            ),
            root: signal(root),
            vault_name: signal(crate::library::PERSONAL.to_owned()),
            session: signal_with(None, SignalEquals::Never),
            bridge: signal_with(None, SignalEquals::Never),
            #[cfg(target_os = "macos")]
            ssh_grant: signal_with(None, SignalEquals::Never),
            #[cfg(target_os = "macos")]
            password_broker: signal_with(None, SignalEquals::Never),
            #[cfg(target_os = "macos")]
            password_prompt: signal_with(None, SignalEquals::Never),
            #[cfg(target_os = "macos")]
            agent: signal_with(None, SignalEquals::Never),
            #[cfg(target_os = "macos")]
            agent_prompt: signal_with(None, SignalEquals::Never),
            filter: signal(Filter::All),
            query: signal(String::new()),
            selected: signal(None),
            page: signal(Page::Browse),
            rev: signal(0),
            epoch: signal(0),
            quick: signal(false),
            hotkey_failed: signal(false),
            recording_hotkey: signal(false),
            audit: signal(0),
            tag_target: signal(String::new()),
            message: signal(String::new()),
        }
    }
    pub fn set_pref(self, edit: impl FnOnce(&mut crate::preferences::Prefs)) {
        let mut next = self.prefs.get_untracked();
        edit(&mut next);
        if next == self.prefs.get_untracked() {
            return;
        }
        if self
            .root
            .with_untracked(|r| r.as_ref().is_ok_and(|root| next.save(root).is_ok()))
        {
            self.say("");
            self.prefs.set(next);
        } else {
            self.say("无法保存本机偏好设置。");
        }
    }
    pub fn begin(self, s: Session) {
        #[cfg(target_os = "macos")]
        self.ssh_grant.set(None);
        self.bridge.set(None);
        let backup_error = s.rotate_backups().err();
        self.filter.set(Filter::All);
        self.query.set(String::new());
        self.selected.set(None);
        self.page.set(Page::Browse);
        self.say(backup_error.unwrap_or(""));
        self.epoch.update(|n| *n += 1);
        privacy::touch();
        self.session.set(Some(Rc::new(RefCell::new(s))));
        #[cfg(target_os = "macos")]
        self.refresh_agent();
    }
    #[cfg(target_os = "macos")]
    pub fn refresh_agent(self) {
        self.agent_prompt.set(None);
        self.agent.set(None);
        if self.prefs.get_untracked().ssh_agent && self.read(|s| !s.is_demo()) {
            match crate::key_agent::Agent::start() {
                Ok(a) => self.agent.set(Some(Rc::new(a))),
                Err(_) => self.say("SSH Agent 未启动，请检查本机 socket 目录或其他 Upass 实例。"),
            }
        }
    }
    pub fn lock(self) {
        #[cfg(target_os = "macos")]
        {
            if let Some(p) = self.password_prompt.get_untracked() {
                crate::ssh_login::approval::deny(self, &p)
            }
            if let Some(b) = self.password_broker.get_untracked() {
                b.clear()
            }
            self.agent_prompt.set(None);
            self.agent.set(None);
        }
        #[cfg(target_os = "macos")]
        self.ssh_grant.set(None);
        self.bridge.set(None);
        self.recording_hotkey.set(false);
        self.quick.set(false);
        self.epoch.update(|n| *n += 1);
        self.tag_target.set(String::new());
        self.audit.set(0);
        privacy::clear();
        self.session.set(None);
        self.query.set(String::new());
        self.selected.set(None);
        self.page.set(Page::Browse);
        self.filter.set(Filter::All);
        self.say("");
    }
    pub fn say(self, m: &str) {
        self.message.set(m.to_owned());
    }
    pub fn read<T: Default>(self, f: impl FnOnce(&Session) -> T) -> T {
        self.session
            .with_untracked(|s| s.as_ref().map(|s| f(&s.borrow())).unwrap_or_default())
    }
    pub fn change(self, f: impl FnOnce(&mut Session) -> Result<()>) -> bool {
        let result = self.session.with_untracked(|s| {
            s.as_ref()
                .ok_or("保管库已锁定。")
                .and_then(|s| f(&mut s.borrow_mut()))
        });
        match result {
            Ok(()) => {
                self.rev.update(|v| *v += 1);
                true
            }
            Err(m) => {
                self.say(m);
                false
            }
        }
    }
    pub fn mutate(self, f: impl FnOnce(&mut Records) -> Result<()>) -> bool {
        self.change(|s| s.transact(f))
    }
    pub fn pick(self, filter: Filter) {
        self.page.set(Page::Browse);
        self.filter.set(filter);
        self.query.set(String::new());
        self.selected.set(None);
        self.say("");
    }
    pub fn visible(self) -> Vec<u64> {
        let f = self.filter.get();
        let q = self.query.get();
        self.rev.get();
        self.read(|s| {
            let tag = if let Filter::Tag(n) = &f {
                Some(n.to_lowercase())
            } else {
                None
            };
            let risk_ids = (f == Filter::Risk).then(|| s.data.filtered_risks(self.audit.get()));
            let mut v: Vec<&Entry> = s
                .data
                .entries
                .iter()
                .filter(|e| {
                    if f == Filter::Trash {
                        e.trashed
                    } else if f == Filter::Archive {
                        e.archived && !e.trashed
                    } else {
                        e.active()
                            && match f {
                                Filter::Tag(_) => crate::model::tag_names(&e.tags)
                                    .any(|t| tag.as_deref() == Some(t.to_lowercase().as_str())),
                                Filter::Star => e.favorite,
                                Filter::Type(k) => e.kind == k,
                                Filter::Risk => {
                                    risk_ids.as_ref().is_some_and(|ids| ids.contains(&e.id))
                                }
                                _ => true,
                            }
                    }
                })
                .filter(|e| e.matches(&q))
                .collect();
            v.sort_by_cached_key(|e| e.title.to_lowercase());
            v.into_iter().map(|e| e.id).collect()
        })
    }
    pub fn entry(self, id: u64) -> Option<Entry> {
        self.read(|s| s.data.get(id).cloned())
    }
    pub fn copy(self, value: &str) {
        if !value.is_empty() {
            self.say(if privacy::copy(value) {
                "已复制 · 剪贴板将在 30 秒后清除"
            } else {
                "未能写入剪贴板。"
            });
        }
    }
}
