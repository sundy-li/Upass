//! Native item menus capture an entry ID, not the selection or a recycled list index.
use crate::{
    model::{Entry, Kind, join_tags, tag_names},
    state::{Inspector, Store},
    ui::*,
};
use nsh_core::{
    element::desktop::{MenuItem, popup_menu_at},
    prelude::*,
};

#[derive(Clone, Copy)]
pub(crate) enum Command {
    Edit,
    Duplicate,
    Favorite,
    Trash,
    Archive,
    Tags,
    Share,
    Category(Kind),
    Restore,
}
impl Command {
    fn key(self) -> Option<&'static str> {
        match self {
            Self::Edit => Some("mod+e"),
            Self::Duplicate => Some("mod+d"),
            Self::Trash => Some("backspace"),
            Self::Archive => Some("shift+backspace"),
            _ => None,
        }
    }
}
pub(crate) fn run(st: Store, mode: Signal<Inspector>, id: u64, cmd: Command) {
    if mode.get_untracked() != Inspector::Detail {
        return;
    }
    let Some(mut item) = st.entry(id) else {
        return;
    };
    if item.trashed != matches!(cmd, Command::Restore) {
        return;
    }
    if item.archived && !item.trashed && !matches!(cmd, Command::Archive) {
        return;
    }
    st.selected.set(Some(id));
    st.say("");
    match cmd {
        Command::Edit => mode.set(Inspector::Edit(Some(id))),
        Command::Tags => mode.set(Inspector::AddTags(id)),
        Command::Share => mode.set(Inspector::Share(id)),
        Command::Duplicate => {
            let mut new_id = id;
            if st.mutate(|r| {
                while r.get(new_id).is_some() {
                    new_id = Entry::blank(item.kind).id;
                }
                item.id = new_id;
                // Signing keys belong to the original entry, never duplicate them.
                item.agent_key = None;
                let base = format!("{} ({})", item.title, tr("副本"));
                let titles: std::collections::HashSet<_> =
                    r.entries.iter().map(|e| e.title.as_str()).collect();
                item.title = base.clone();
                let mut n = 2;
                while titles.contains(item.title.as_str()) {
                    item.title = format!("{base} {n}");
                    n += 1;
                }
                r.put(item)
            }) {
                st.selected.set(Some(new_id));
            }
        }
        _ => {
            match cmd {
                Command::Favorite => item.favorite = !item.favorite,
                Command::Trash => item.trashed = true,
                Command::Restore => item.trashed = false,
                Command::Archive => item.archived = !item.archived,
                Command::Category(to) => item.recategorize(to),
                _ => unreachable!(),
            }
            if st.mutate(|r| r.put(item)) && matches!(cmd, Command::Trash) {
                st.say("已移入回收站，可随时恢复。");
            }
        }
    }
}
pub fn shortcuts(
    st: Store,
    mode: Signal<Inspector>,
    current: impl Fn() -> Option<u64> + Copy + 'static,
) {
    for cmd in [
        Command::Edit,
        Command::Duplicate,
        Command::Trash,
        Command::Archive,
    ] {
        #[cfg(target_os = "macos")]
        if matches!(cmd, Command::Edit | Command::Duplicate) {
            continue;
        } // Provided by Item in the native menu bar.
        on_key_with(
            cmd.key().unwrap(),
            nsh_core::element::KeyOptions {
                when: nsh_core::keymap::When::NotEditing,
                ..Default::default()
            },
            move |_| {
                if let Some(id) = current() {
                    run(st, mode, id, cmd)
                }
            },
        );
    }
}
pub fn show(st: Store, mode: Signal<Inspector>, id: u64, event: &ContextMenuEvent) {
    let Some(item) = st.entry(id) else {
        return;
    };
    let drafting = mode.get_untracked() != Inspector::Detail;
    if !drafting {
        st.selected.set(Some(id));
    }
    let action = |name: &str, cmd: Command| {
        let mut a = MenuItem::new(tr(name))
            .disabled(drafting)
            .on_select(move || run(st, mode, id, cmd));
        if let Some(key) = cmd.key() {
            a = a.shortcut(key);
        }
        a
    };
    let items = if item.trashed {
        vec![action("恢复条目", Command::Restore)]
    } else if item.archived {
        vec![action("取消归档", Command::Archive)]
    } else {
        vec![
            action("编辑", Command::Edit),
            action("创建副本", Command::Duplicate),
            action(
                if item.favorite {
                    "取消收藏"
                } else {
                    "收藏"
                },
                Command::Favorite,
            ),
            action("移入回收站", Command::Trash),
            action(
                if item.archived {
                    "取消归档"
                } else {
                    "归档"
                },
                Command::Archive,
            ),
            action("添加标签", Command::Tags),
            action("加密分享", Command::Share),
            MenuItem::submenu(
                tr("更改分类"),
                Kind::OFFERED.map(|k| {
                    action(k.label(), Command::Category(k))
                        .checked(k == item.kind)
                        .disabled(drafting || k == item.kind)
                }),
            )
            .disabled(drafting),
        ]
    };
    drop(popup_menu_at(items, event.page_position));
}
pub fn tags_panel(st: Store, mode: Signal<Inspector>, id: u64) -> View {
    let value = signal(String::new());
    let query = signal(String::new());
    let checked = signal(Vec::<String>::new());
    let available = st.read(|s| s.data.tag_counts());
    let picker = dynamic(move || {
        let q = query.get().to_lowercase();
        let set = checked.get();
        let mut v = row().flex_wrap();
        for (tag, _) in available
            .iter()
            .filter(|(n, _)| n.to_lowercase().contains(&q))
        {
            let t = tag.clone();
            let on = set.contains(tag);
            v = v.child(action(
                format!("{}{}", if on { "✓ " } else { "" }, tag),
                on,
                move || {
                    checked.update(|s| {
                        if let Some(i) = s.iter().position(|x| x == &t) {
                            s.remove(i);
                        } else {
                            s.push(t.clone())
                        }
                    })
                },
            ));
        }
        v
    });
    let save = move || {
        let raw = format!(
            "{},{}",
            checked.get_untracked().join(","),
            value.get_untracked()
        );
        if tag_names(&raw).next().is_none()
            || tag_names(&raw).any(|t| t.chars().count() > 64 || t.chars().any(char::is_control))
        {
            st.say("请输入一个 1–64 字符、不含逗号的标签名。");
            return;
        }
        if st.mutate(|r| {
            let mut item = r
                .get(id)
                .filter(|e| !e.trashed)
                .cloned()
                .ok_or("找不到条目。")?;
            item.tags = join_tags(&format!("{},{}", item.tags, raw));
            r.put(item)
        }) {
            mode.set(Inspector::Detail);
            st.say("条目已保存。");
        }
    };
    let back = escape_action(move || {
        mode.set(Inspector::Detail);
        st.say("");
    });
    view()
        .p_5()
        .gap_4()
        .child(title("添加标签", 24.))
        .child(label(
            st.entry(id).map(|e| e.title.clone()).unwrap_or_default(),
            15.,
            MUTED,
        ))
        .child(field("查找已有标签", query, false))
        .child(
            scroll()
                .test_id("tag-options")
                .max_h(px(140.))
                .child(picker),
        )
        .child(named(
            "标签",
            field("例如：工作, 个人", value, false)
                .auto_focus(true)
                .on_submit(move |_: &str| save()),
        ))
        .child(
            row()
                .child(action("取消", false, back))
                .child(action("保存条目", true, save)),
        )
}
