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
    Recent,
    Automation,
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
            Self::Recent => "最近使用",
            Self::Automation => "自动化密钥",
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
    Import,
    Export,
    Settings,
    Rekey,
    #[cfg(target_os = "macos")]
    Tool(crate::file_menu::Tool),
}
#[derive(Clone, Copy)]
pub struct Store {
    pub root: Signal<Result<std::path::PathBuf>>,
    pub prefs: Signal<crate::preferences::Prefs>,
    pub vault_name: Signal<String>,
    pub choosing_vault: Signal<bool>,
    #[cfg(target_os = "android")]
    pub bio_attempt: Signal<Option<(u64, String)>>,
    #[cfg(target_os = "macos")]
    pub bio_attempt: Signal<Option<(u64, String, u64)>>,
    pub session: Signal<Option<Rc<RefCell<Session>>>>,
    pub bridge: Signal<Option<Rc<crate::extension::Bridge>>>,
    #[cfg(target_os = "macos")]
    pub agent: Signal<Option<Rc<crate::key_agent::Agent>>>,
    #[cfg(target_os = "macos")]
    pub agent_prompt: Signal<Option<Rc<crate::key_agent::Prompt>>>,
    #[cfg(target_os = "macos")]
    pub(crate) proxy: Signal<Option<Rc<crate::cli_access::proxy::Grant>>>,
    pub filter: Signal<Filter>,
    pub query: Signal<String>,
    pub selected: Signal<Option<u64>>,
    pub recent: Signal<Vec<u64>>,
    pub sync_status: Signal<String>,
    pub page: Signal<Page>,
    pub inspector: Signal<Inspector>,
    pub rev: Signal<u64>,
    pub epoch: Signal<u64>,
    pub quick: Signal<bool>,
    pub hotkey_failed: Signal<bool>,
    pub recording_hotkey: Signal<bool>,
    pub audit: Signal<u8>,
    pub sync_work: Signal<bool>,
    pub tag_target: Signal<String>,
    pub message: Signal<String>,
    pub sync_summary: Signal<String>,
}
impl Store {
    pub fn new() -> Self {
        let root = crate::vault::home();
        let prefs = root
            .as_ref()
            .map(|p| crate::preferences::Prefs::load(p))
            .unwrap_or_default();
        let name = root
            .as_ref()
            .ok()
            .and_then(|r| crate::library::path(r, &prefs.last_vault).ok())
            .filter(|p| crate::vault::exists(p))
            .map(|_| prefs.last_vault.clone())
            .unwrap_or_else(|| crate::library::PERSONAL.into());
        Self {
            prefs: signal(prefs),
            root: signal(root),
            vault_name: signal(name),
            choosing_vault: signal(false),
            #[cfg(any(target_os = "macos", target_os = "android"))]
            bio_attempt: signal(None),
            session: signal_with(None, SignalEquals::Never),
            bridge: signal_with(None, SignalEquals::Never),
            #[cfg(target_os = "macos")]
            agent: signal_with(None, SignalEquals::Never),
            #[cfg(target_os = "macos")]
            agent_prompt: signal_with(None, SignalEquals::Never),
            #[cfg(target_os = "macos")]
            proxy: signal_with(None, SignalEquals::Never),
            filter: signal(Filter::All),
            query: signal(String::new()),
            selected: signal(None),
            recent: signal(Vec::new()),
            sync_status: signal(String::new()),
            page: signal(Page::Browse),
            inspector: signal(Inspector::Detail),
            rev: signal(0),
            epoch: signal(0),
            quick: signal(false),
            hotkey_failed: signal(false),
            recording_hotkey: signal(false),
            audit: signal(0),
            sync_work: signal(false),
            tag_target: signal(String::new()),
            message: signal(String::new()),
            sync_summary: signal(String::new()),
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
        self.recent.set(Vec::new());
        self.sync_status.set(String::new());
        self.sync_summary.set(String::new());
        #[cfg(target_os = "macos")]
        self.proxy.set(None);
        self.bridge.set(None);
        if !s.is_demo() {
            self.set_pref(|p| p.last_vault = self.vault_name.get_untracked());
            #[cfg(target_os = "macos")]
            if let Ok(Some(pair)) = s.load_pairing() {
                let _ =
                    crate::local_names::remember(&pair.endpoint, &self.vault_name.get_untracked());
            }
        }
        let backup_error = s.rotate_backups().err();
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let backup_error = match s.trusted_browser() {
            Ok(Some(key)) => match crate::extension::Bridge::start() {
                Ok(b) => {
                    self.bridge.set(Some(Rc::new(b.trust(key))));
                    backup_error
                }
                Err(_) => Some("无法启动本机连接，请检查端口 47631 是否被占用。"),
            },
            Ok(None) => backup_error,
            Err(e) => Some(e),
        };
        self.filter.set(Filter::All);
        self.query.set(String::new());
        self.selected.set(None);
        let page = Page::Browse;
        #[cfg(target_os = "android")]
        let page = if s.is_demo() {
            page
        } else {
            match crate::biometry::document_ready(&self.vault_name.get_untracked()) {
                1 | 2 => Page::Import,
                3 | 4 => Page::Export,
                _ => page,
            }
        };
        self.page.set(page);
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
        self.recent.set(Vec::new());
        self.sync_status.set(String::new());
        self.sync_summary.set(String::new());
        #[cfg(target_os = "macos")]
        self.proxy.set(None);
        self.choosing_vault.set(false);
        #[cfg(target_os = "macos")]
        {
            self.agent_prompt.set(None);
            self.agent.set(None);
        }
        if self.session.with_untracked(Option::is_some) {
            let parked = self
                .bridge
                .with_untracked(|b| b.as_ref().and_then(|b| b.park()).map(Rc::new));
            self.bridge.set(parked);
        }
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
                #[cfg(target_os = "macos")]
                self.proxy.set(None);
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
        #[cfg(target_os = "macos")]
        let previous = self.rev.get_untracked();
        let ok = self.change(|s| s.transact(f));
        #[cfg(target_os = "macos")]
        if ok && let Some(agent) = self.agent.get_untracked() {
            self.read(|s| agent.after_entry_edit(&s.data, previous, self.rev.get_untracked()));
        }
        ok
    }
    pub fn pick(self, filter: Filter) {
        self.page.set(Page::Browse);
        self.filter.set(filter);
        self.query.set(String::new());
        self.selected.set(None);
        self.say("");
    }
    pub fn used(self, id: u64) {
        if !self.prefs.get_untracked().disable_recent
            && self.read(|s| s.data.get(id).is_some_and(Entry::active))
        {
            self.recent.update(|v| {
                v.retain(|old| *old != id);
                v.insert(0, id);
                v.truncate(20);
            });
        }
    }
    pub fn visible(self) -> Vec<u64> {
        let f = self.filter.get();
        let recent = if f == Filter::Recent {
            self.recent.get()
        } else {
            Vec::new()
        };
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
                                Filter::Recent => recent.contains(&e.id),
                                Filter::Automation => e.automation.keys().any(|key| {
                                    e.automation_access(key) != crate::model::Access::Private
                                }),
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
            if f == Filter::Recent {
                v.sort_by_key(|e| recent.iter().position(|id| *id == e.id));
            } else {
                v.sort_by_cached_key(|e| e.title.to_lowercase());
            }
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
