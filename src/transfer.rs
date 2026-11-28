use crate::{
    model::{Attachment, Entry, Result},
    state::{Filter, Inspector, Store},
    ui::*,
};
use nsh_core::{
    element::desktop::{MenuItem, popup_menu_at},
    file_dialog::{FileFilter, OpenDialog, SaveDialog},
    prelude::*,
};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

pub fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && s != "."
        && s != ".."
        && !s.contains(['/', '\\', ':'])
        && !s.chars().any(char::is_control)
}
fn attachment(path: &Path) -> Result<Attachment> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| safe_name(s))
        .ok_or("附件名称无效。")?;
    let f = File::open(path).map_err(|_| "无法读取附件。")?;
    if !f
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 1048576)
    {
        return Err("请选择不超过 1 MiB 的普通文件。");
    }
    let mut bytes = Zeroizing::new(Vec::new());
    f.take(1048577)
        .read_to_end(&mut bytes)
        .map_err(|_| "无法读取附件。")?;
    if bytes.len() > 1048576 {
        return Err("请选择不超过 1 MiB 的普通文件。");
    }
    Ok(Attachment {
        name: name.into(),
        encoded: data_encoding::BASE64.encode(&bytes),
    })
}
// An OS dialog can outlive its originating screen. Never resolve against another session/revision.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ticket(u64, u64);
impl Ticket {
    pub(crate) fn capture(st: Store) -> Self {
        Self(st.epoch.get_untracked(), st.rev.get_untracked())
    }
    fn permits(self, current: Self, unlocked: bool) -> bool {
        unlocked && self == current
    }
    pub(crate) fn valid(self, st: Store) -> bool {
        if !self.permits(
            Self::capture(st),
            st.session.with_untracked(Option::is_some),
        ) {
            return false;
        }
        if crate::privacy::expired() {
            st.lock();
            return false;
        }
        true
    }
}
pub(crate) fn pick(st: Store, dialog: OpenDialog, done: impl FnOnce(PathBuf) + 'static) {
    let stamp = Ticket::capture(st);
    spawn(async move {
        let p = pick_paths(dialog).await;
        if !stamp.valid(st) {
            return;
        }
        match p {
            Ok(Some(mut paths)) => {
                if let Some(p) = paths.pop() {
                    done(p)
                }
            }
            Err(_) => st.say("无法打开文件选择器。"),
            _ => {}
        }
    });
}
pub(crate) fn save(st: Store, name: String, done: impl FnOnce(PathBuf) + 'static) {
    let stamp = Ticket::capture(st);
    spawn(async move {
        let p = pick_save_path(SaveDialog::new().file_name(name)).await;
        if !stamp.valid(st) {
            return;
        }
        match p {
            Ok(Some(p)) => done(p),
            Err(_) => st.say("无法打开保存面板。"),
            _ => {}
        }
    });
}
pub(crate) fn confirm(st: Store, text: &'static str, done: impl FnOnce() + 'static) {
    let stamp = Ticket::capture(st);
    let answer = nsh_base::alert_dialog()
        .title(tr(text))
        .cancel("cancel", tr("取消"))
        .destructive("yes", tr("确认"))
        .show();
    spawn(async move {
        if answer
            .await
            .is_ok_and(|a| a.action.as_deref() == Some("yes"))
            && stamp.valid(st)
        {
            done()
        }
    });
}
#[test]
fn pending_dialog_cannot_authorize_locked_reopened_or_mutated_session() {
    let before = Ticket(1, 0);
    assert!(before.permits(before, true));
    assert!(!before.permits(before, false));
    assert!(!before.permits(Ticket(2, 0), true));
    assert!(!before.permits(Ticket(1, 1), true));
}
pub(crate) fn edit_item(st: Store, id: u64, f: impl FnOnce(&mut Entry) -> Result<()>) -> bool {
    st.mutate(|r| {
        let mut e = r
            .get(id)
            .filter(|e| e.active())
            .cloned()
            .ok_or("请先恢复条目。")?;
        f(&mut e)?;
        r.put(e)
    })
}
pub fn entry_tools(st: Store, e: &Entry) -> View {
    let id = e.id;
    let mut area = view().gap_2();
    if !e.history.is_empty() {
        let show = signal(false);
        let history = e.history.clone();
        area = area
            .child(action("密码历史", false, move || {
                show.set(!show.get_untracked())
            }))
            .child(when(
                move || show.get(),
                move || {
                    let mut v = view().gap_1();
                    for old in &history {
                        let pw = old.value.clone();
                        let date = chrono::DateTime::from_timestamp(old.replaced, 0)
                            .map(|d| {
                                d.with_timezone(&chrono::Local)
                                    .format("%Y-%m-%d %H:%M")
                                    .to_string()
                            })
                            .unwrap_or_default();
                        v = v.child(
                            row()
                                .child(label(date, 13., MUTED))
                                .child(label("••••••", 14., INK))
                                .child(action("复制旧密码", false, move || st.copy(&pw))),
                        );
                    }
                    v
                },
            ));
    }
    area = area.child(action("添加附件", false, move || {
        pick(st, OpenDialog::files(), move |path| {
            edit_item(st, id, |e| {
                if e.attachments.len() >= 4 {
                    return Err("每个条目最多 4 个附件。");
                }
                e.attachments.push(attachment(&path)?);
                Ok(())
            });
        })
    }));
    for (i, a) in e.attachments.iter().enumerate() {
        let name = a.name.clone();
        let title = name.clone();
        area = area.child(
            row()
                .child(label(title, 13., INK).flex_1().number_of_lines(1))
                .child(action("另存明文附件", false, move || {
                    save(st, name.clone(), move |path| {
                        if let Some(e) = st.entry(id).filter(|e| e.active())
                            && let Some(a) = e.attachments.get(i)
                        {
                            let result = data_encoding::BASE64
                                .decode(a.encoded.as_bytes())
                                .map(Zeroizing::new)
                                .map_err(|_| "附件无效。")
                                .and_then(|data| crate::vault::write(&path, &data, true));
                            st.say(result.err().unwrap_or("明文附件已保存。"));
                        }
                    })
                }))
                .child(action("移除附件", false, move || {
                    confirm(st, "从保管库移除此附件？", move || {
                        edit_item(st, id, |e| {
                            if i >= e.attachments.len() {
                                return Err("附件无效。");
                            }
                            e.attachments.remove(i);
                            Ok(())
                        });
                    })
                })),
        );
    }
    area
}
pub fn tag_menu(st: Store, mode: Signal<Inspector>, name: &str, event: &ContextMenuEvent) {
    let items = ["重命名标签", "合并标签", "删除标签"]
        .into_iter()
        .enumerate()
        .map(|(op, label)| {
            let tag = name.to_owned();
            MenuItem::new(tr(label))
                .disabled(mode.get_untracked() != Inspector::Detail)
                .on_select(move || {
                    if mode.get_untracked() == Inspector::Detail {
                        st.tag_target.set(tag.clone());
                        mode.set(Inspector::ManageTag(op as u8));
                    }
                })
        })
        .collect();
    drop(popup_menu_at(items, event.page_position));
}
pub fn tag_panel(st: Store, mode: Signal<Inspector>, op: u8) -> View {
    let source = st.tag_target.get_untracked();
    let target = signal(String::new());
    let mut panel = view()
        .gap_3()
        .p_5()
        .child(title(
            ["重命名标签", "合并标签", "删除标签"][op as usize],
            23.,
        ))
        .child(label(source.clone(), 15., INK));
    if op != 2 {
        panel = panel.child(field("目标标签名称", target, false));
        if op == 1 {
            let mut v = row().flex_wrap();
            for (t, _) in st.read(|s| s.data.tag_counts()) {
                if t != source {
                    v = v.child(action(t.clone(), false, move || target.set(t.clone())));
                }
            }
            panel = panel.child(scroll().max_h(px(150.)).child(v));
        }
    } else {
        panel = panel.child(label("仅移除标签，不删除条目。", 14., ALERT));
    }
    panel.child(
        row()
            .child(action(
                "取消",
                false,
                escape_action(move || mode.set(Inspector::Detail)),
            ))
            .child(action("确认", true, move || {
                let t = target.get_untracked();
                let to = (op != 2).then_some(t.trim());
                if st.mutate(|r| r.change_tag(&source, to, op == 1)) {
                    if st.filter.get_untracked() == Filter::Tag(source.clone()) {
                        st.pick(to.map_or(Filter::All, |v| Filter::Tag(v.to_owned())));
                    }
                    mode.set(Inspector::Detail);
                }
            })),
    )
}
pub fn share_panel(st: Store, mode: Signal<Inspector>, id: u64) -> View {
    let pass = signal(String::new());
    let confirm = signal(String::new());
    let export = move || {
        if let Err(m) = crate::vault::check_new(&pass.get_untracked(), &confirm.get_untracked()) {
            st.say(m);
            return;
        }
        save(st, "Shared-item.upshare".into(), move |path| {
            if mode.get_untracked() == Inspector::Share(id)
                && st.change(|s| {
                    s.export_share(id, &path, &pass.get_untracked(), &confirm.get_untracked())
                })
            {
                mode.set(Inspector::Detail);
                st.say("加密分享已保存。");
            }
        });
    };
    let controls = row()
        .child(action(
            "取消",
            false,
            escape_action(move || mode.set(Inspector::Detail)),
        ))
        .child(action("保存分享文件", true, export));
    view().p_5().gap_3().child(title("加密分享",22.)).child(label(st.entry(id).map(|e|e.title.clone()).unwrap_or_default(),15.,INK))
        .child(label("包含当前字段、验证码种子和附件，不含历史密码。请通过另一渠道告知口令；发出后无法撤回。",14.,MUTED))
        .child(field("分享口令（至少 12 字符）",pass,true)).child(field("重复分享口令",confirm,true)).child(controls)
}
pub fn settings(st: Store) -> View {
    let password = signal(String::new());
    view()
        .gap_3()
        .child(card().child(title("导入回退", 17.)).child(dynamic(move || {
            st.rev.get();
            if !st.read(|s| s.has_import_backup()) {
                return label("暂无导入前快照。", 13., MUTED).into_element();
            }
            action("恢复到上次导入前", false, move || {
                confirm(
                    st,
                    "回退整个保管库？当前状态将另存加密备份。",
                    move || {
                        if st.change(|s| s.undo_import()) {
                            st.say("已恢复导入前状态。");
                        }
                    },
                )
            })
            .into_element()
        })))
        .child(
            card()
                .child(title("同步文件夹", 17.))
                .child(label(
                    "选择专用云盘文件夹交换加密快照。两端同时修改时停止，不覆盖。",
                    14.,
                    MUTED,
                ))
                .child(action("选择文件夹并同步", false, move || {
                    pick(st, OpenDialog::folders(), move |dir| {
                        let mut msg = "";
                        if st.change(|s| {
                            msg = s.sync_folder(&dir)?;
                            Ok(())
                        }) {
                            st.say(msg);
                        }
                    })
                })),
        )
        .child(
            card()
                .child(title("接收加密分享", 17.))
                .child(label("解密后另存为新条目，不覆盖同名条目。", 14., MUTED))
                .child(field("分享口令", password, true))
                .child(action("选择分享文件", false, move || {
                    pick(
                        st,
                        OpenDialog::files().filter(FileFilter::new("Upass share", ["upshare"])),
                        move |path| {
                            if st.change(|s| s.import_share(&path, &password.get_untracked())) {
                                password.set(String::new());
                                st.say("分享条目已导入。");
                            }
                        },
                    )
                })),
        )
}
