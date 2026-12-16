//! macOS menu-bar navigation. Opening a tool never starts a transfer or grants access.
use crate::{
    browser,
    entry_menu::{self, Command},
    state::{Filter, Inspector, Page, Store},
    transfer::{self, Ticket},
    ui::*,
};
use nsh_core::{
    desktop::MenuRole::*,
    element::desktop::{MenuItem as Item, set_application_menu},
    prelude::*,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Backups,
    Updates,
    #[cfg(feature = "vault-v3")]
    Upgrade,
    Receive,
    Sync,
    Pairing,
    Devices,
}
impl Tool {
    fn label(self) -> &'static str {
        match self {
            #[cfg(feature = "vault-v3")]
            Self::Upgrade => "升级保管库加密",
            Self::Backups => "备份与恢复",
            Self::Updates => "检查更新",
            Self::Receive => "接收加密分享",
            Self::Sync => "保管库同步",
            Self::Pairing => "扩展配对",
            Self::Devices => "连接与管理设备",
        }
    }
}
pub fn tool_page(st: Store, tool: Tool) -> impl IntoElement {
    let body = match tool {
        #[cfg(feature = "vault-v3")]
        Tool::Upgrade => {
            let password = signal(String::new());
            let ticket = Ticket::capture(st);
            let name = signal(String::new());
            let version = st.read(|s| s.format_version());
            if version == 3 {
                view().child(label("保管库已是 v3。", 14., GREEN))
            } else {
                view()
                    .gap_3()
                    .child(label(
                        "请先同步所有设备并另存备份。旧版客户端不能打开 v3。",
                        14.,
                        ALERT,
                    ))
                    .child(label(
                        "推荐创建副本：只复制本机已保存内容，原库及旧同步连接不变。",
                        14.,
                        MUTED,
                    ))
                    .child(label(
                        "新库沿用主密码。请重新启用生物验证、配对浏览器，并使用全新的同步槽位。",
                        14.,
                        MUTED,
                    ))
                    .child(named("新库名称", field("新库名称", name, false)))
                    .child(named("当前主密码", field("当前主密码", password, true)))
                    .child(action("创建 v3 副本并锁定", true, move || {
                        let pass = zeroize::Zeroizing::new(password.get_untracked());
                        password.set(String::new());
                        let target = name.get_untracked();
                        if !ticket.valid(st)
                            || !available(st, true)
                            || st.page.get_untracked() != Page::Tool(Tool::Upgrade)
                        {
                            return;
                        }
                        if st.sync_work.get_untracked() {
                            st.say("正在同步，请稍后重试。");
                            return;
                        }
                        let Ok(root) = st.root.get_untracked() else {
                            return;
                        };
                        if st.change(|s| s.copy_v3(&root, &target, &pass)) {
                            st.lock();
                            st.vault_name.set(target);
                            st.say("v3 副本已创建，请解锁并核对内容。");
                        }
                    }))
                    .child(label(
                        "仅限独立本地库。旧版应用无法打开 v3，主密码不变。",
                        14.,
                        MUTED,
                    ))
                    .child(label(
                        "原库将在同目录保留为 before-v3.upass。升级后将锁定。",
                        14.,
                        MUTED,
                    ))
                    .child(action("确认升级至 v3 并锁定", false, move || {
                        let pass = zeroize::Zeroizing::new(password.get_untracked());
                        password.set(String::new());
                        if ticket.valid(st)
                            && available(st, true)
                            && st.page.get_untracked() == Page::Tool(Tool::Upgrade)
                            && !st.sync_work.get_untracked()
                            && st.change(|s| s.upgrade_v3(&pass))
                        {
                            st.lock();
                        }
                    }))
                    .child(label(move || tr(&st.message.get()).to_owned(), 13., ALERT))
            }
        }
        Tool::Backups => view()
            .gap_3()
            .child(crate::portability::rotation(st))
            .child(transfer::import_recovery(st)),
        Tool::Receive => transfer::receive_share(st),
        Tool::Updates => crate::updates::panel(),
        Tool::Sync => view()
            .gap_3()
            .child(crate::hosted_sync::tools(st))
            .child(transfer::folder_sync(st)),
        Tool::Pairing => crate::settings::extension_settings(st),
        Tool::Devices => crate::hosted_sync::pair::devices(st),
    };
    let back = escape_action(move || {
        st.say("");
        st.page.set(Page::Browse);
    });
    scroll().flex_1().bg(PAPER).child(
        view().p_6().items_center().child(
            view()
                .w_full()
                .max_w(px(650.))
                .gap_4()
                .child(
                    row()
                        .justify_between()
                        .child(title(tool.label(), 24.))
                        .child(action("返回条目", false, back)),
                )
                .child(body),
        ),
    )
}

fn available(st: Store, real_only: bool) -> bool {
    st.session.with(|s| {
        s.as_ref()
            .is_some_and(|s| !real_only || !s.borrow().is_demo())
    }) && !st.quick.get()
        && st.agent_prompt.with(Option::is_none)
        && st.page.get() != Page::Rekey
}

fn item(name: &str, key: Option<&str>, enabled: bool, run: impl Fn() + 'static) -> Item {
    let i = Item::new(name).disabled(!enabled).on_select(run);
    if let Some(key) = key {
        i.shortcut(key)
    } else {
        i
    }
}

/// Recheck the session after the discard-draft sheet, not only when the menu is built.
fn navigate(st: Store, real_only: bool, next: impl FnOnce() + 'static) {
    let ticket = Ticket::capture(st);
    if !available(st, real_only) || !ticket.valid(st) {
        return;
    }
    let go = move || {
        if ticket.valid(st) && available(st, real_only) {
            st.say("");
            next();
        }
    };
    if st.page.get_untracked() == Page::Browse {
        browser::navigate(st.inspector, go);
    } else {
        go();
    }
}

pub fn setup(st: Store) {
    let target = computed(move || {
        if !available(st, false)
            || st.page.get() != Page::Browse
            || st.inspector.get() != Inspector::Detail
            || matches!(st.filter.get(), Filter::Archive | Filter::Trash)
        {
            return None;
        }
        let ids = st.visible();
        st.selected
            .get()
            .filter(|id| ids.contains(id))
            .or_else(|| ids.first().copied())
    });
    effect(move || {
        st.prefs.get();
        let enabled = available(st, false);
        let real = available(st, true);
        let browsing = enabled && st.page.get() == Page::Browse;
        let id = target.get();
        let page = |name: &str, key, dest| {
            item(name, key, real, move || {
                navigate(st, true, move || st.page.set(dest))
            })
        };
        let tool = |t: Tool, key| page(&format!("{}…", tr(t.label())), key, Page::Tool(t));
        let list = |f: Filter, key| {
            let checked = browsing && st.filter.get() == f;
            let label = tr(f.label()).to_owned();
            item(&label, key, enabled, move || {
                let f = f.clone();
                navigate(st, false, move || {
                    st.inspector.set(Inspector::Detail);
                    st.pick(f);
                });
            })
            .checked(checked)
        };
        let edit = |name, key, cmd| {
            item(tr(name), Some(key), id.is_some(), move || {
                if let Some(id) = id
                    && target.get_untracked() == Some(id)
                    && Ticket::capture(st).valid(st)
                {
                    entry_menu::run(st, st.inspector, id, cmd);
                }
            })
        };
        let new_item = item(
            tr("新建条目"),
            Some("mod+n"),
            browsing && st.inspector.get() != Inspector::Edit(None),
            move || {
                if st.page.get_untracked() == Page::Browse
                    && st.inspector.get_untracked() != Inspector::Edit(None)
                {
                    navigate(st, false, move || st.inspector.set(Inspector::Edit(None)));
                }
            },
        );
        let r = Item::role;
        let sep = Item::separator;
        set_application_menu(vec![
            Item::submenu(
                "Upass",
                [
                    r(About),
                    tool(Tool::Updates, None),
                    sep(),
                    r(Hide),
                    r(HideOthers),
                    sep(),
                    r(Quit),
                ],
            ),
            Item::submenu(
                tr("文件"),
                [
                    page(tr("导入…"), Some("mod+shift+i"), Page::Import),
                    page(tr("导出…"), Some("mod+shift+e"), Page::Export),
                    sep(),
                    tool(Tool::Backups, Some("mod+shift+b")),
                    tool(Tool::Receive, None),
                    sep(),
                    item(tr("管理本机保管库…"), None, enabled, move || {
                        navigate(st, false, move || {
                            st.lock();
                            st.choosing_vault.set(true);
                        })
                    }),
                ],
            ),
            Item::submenu(
                tr("编辑"),
                [
                    r(Undo),
                    r(Redo),
                    sep(),
                    r(Cut),
                    r(Copy),
                    r(Paste),
                    r(SelectAll),
                ],
            ),
            Item::submenu(
                tr("视图"),
                [
                    list(Filter::All, Some("mod+1")),
                    list(Filter::Star, Some("mod+2")),
                    list(Filter::Recent, None),
                    sep(),
                    list(Filter::Archive, None),
                    list(Filter::Trash, None),
                ],
            ),
            Item::submenu(
                tr("条目"),
                [
                    new_item,
                    edit("编辑条目", "mod+e", Command::Edit),
                    edit("创建副本", "mod+d", Command::Duplicate),
                ],
            ),
            Item::submenu(
                tr("工具"),
                [
                    list(Filter::Automation, None),
                    list(Filter::Risk, None),
                    sep(),
                    #[cfg(feature = "vault-v3")]
                    tool(Tool::Upgrade, None),
                    tool(Tool::Sync, Some("mod+shift+s")),
                    tool(Tool::Devices, None),
                    tool(Tool::Pairing, Some("mod+shift+p")),
                    item(tr("授权命令行请求…"), None, real, move || {
                        navigate(st, true, move || crate::cli_access::authorize(st))
                    }),
                    item(
                        tr("撤销本机 API 代理授权"),
                        None,
                        real && st.proxy.with(Option::is_some),
                        move || st.proxy.set(None),
                    ),
                ],
            ),
            Item::submenu(
                tr("窗口"),
                [r(Minimize), r(Zoom), r(ToggleFullScreen), sep(), r(Close)],
            ),
        ]);
    });
}
