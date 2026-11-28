use crate::{
    onepux::{self, Batch},
    state::Store,
    transfer::{confirm, pick, save},
    ui::*,
};
use nsh_core::{
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};
use std::rc::Rc;
pub fn tools(st: Store) -> View {
    let preview = signal_with(None::<Rc<Vec<Batch>>>, SignalEquals::Never);
    let at = signal(0usize);
    let page = signal(0usize);
    let choose = move || {
        pick(
            st,
            OpenDialog::files().filter(FileFilter::new("1Password", ["1pux"])),
            move |path| match onepux::load(&path) {
                Ok(b) => {
                    at.try_set(0);
                    page.try_set(0);
                    preview.try_set(Some(Rc::new(b)));
                    st.say("");
                }
                Err(m) => {
                    preview.try_set(None);
                    st.say(m);
                }
            },
        )
    };
    let review = dynamic(move || {
        let Some(batches) = preview.get() else {
            return view();
        };
        let idx = at.get();
        let b = &batches[idx];
        st.rev.get();
        let [ok, partial, existing, blocked] = st.read(|s| b.counts(&s.data));
        let mut choices = row().flex_wrap();
        for (i, v) in batches.iter().enumerate() {
            choices = choices.child(action(v.name.clone(), idx == i, move || {
                page.set(0);
                at.set(i)
            }));
        }
        let summary = if english() {
            format!(
                "{} source · {ok} supported · {partial} partial · {existing} existing · {blocked} blocked",
                b.rows.len()
            )
        } else {
            format!(
                "来源 {} 项 · 可迁 {ok} · 有差异 {partial} · 已存在 {existing} · 无法迁入 {blocked}",
                b.rows.len()
            )
        };
        let mut rows = view().gap_1();
        let start = page.get() * 20;
        for r in b.rows.iter().skip(start).take(20) {
            let status = st.read(|s| r.status(&s.data));
            let status = tr(["可迁入", "有差异", "已存在，跳过", "无法迁入"][status]);
            rows = rows.child(label(
                format!(
                    "{status} · {} {}",
                    r.title,
                    r.issues
                        .iter()
                        .map(|s| tr(s))
                        .collect::<Vec<_>>()
                        .join("；")
                ),
                13.,
                ALERT,
            ));
        }
        if start > 0 {
            rows = rows.child(action("上一页", false, move || page.update(|n| *n -= 1)));
        }
        if start + 20 < b.rows.len() {
            rows = rows.child(action("下一页", false, move || page.update(|n| *n += 1)));
        }
        let version = st.rev.get_untracked();
        let epoch = st.epoch.get_untracked();
        let mut buttons = row().child(action("取消导入", false, move || preview.set(None)));
        if ok + partial > 0 {
            buttons = buttons.child(action("将所选源库导入当前库", true, move || {
                if crate::privacy::expired() {
                    st.lock();
                    return;
                }
                if st.epoch.get_untracked() != epoch || st.rev.get_untracked() != version {
                    return;
                }
                if st.change(|s| s.import_transaction(|r| batches[idx].apply(r))) {
                    preview.set(None);
                    st.say("导入完成，可在设置中回退。");
                }
            }));
        }
        view()
            .gap_2()
            .child(choices)
            .child(label(summary, 14., INK))
            .child(rows)
            .child(buttons)
    });
    let backup = card()
        .child(title("自动轮换备份", 17.))
        .child(label(
            "保留最近七个有变更的 UTC 日期。默认在本机；防止设备丢失请另选独立磁盘。",
            14.,
            MUTED,
        ))
        .child(dynamic(move || {
            st.rev.get();
            let stamp = st
                .read(|s| Some(s.latest_backup()))
                .and_then(|r| r.ok())
                .flatten()
                .unwrap_or_else(|| "—".into());
            let folder = st
                .read(|s| s.backup_location().ok())
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            label(format!("{}: {stamp}\n{folder}", tr("最近备份")), 13., MUTED)
        }))
        .child(
            row()
                .child(action("选择备份目录", false, move || {
                    pick(st, OpenDialog::folders(), move |p| {
                        st.change(|s| s.choose_backup_location(&p));
                    })
                }))
                .child(action("立即备份", false, move || {
                    if st.change(|s| s.rotate_backups()) {
                        st.say("加密备份已保存。");
                    }
                })),
        );
    let export = move || {
        confirm(
            st,
            "导出整个库的明文 JSON？包含密码、验证码种子、附件和历史记录。",
            move || {
                save(st, "Upass-UNENCRYPTED.json".into(), move |path| {
                    if st.change(|s| s.export_json(&path)) {
                        st.say("明文文件已写入，请妥善处置。");
                    }
                })
            },
        )
    };
    view().gap_3().child(card().child(title("从 1Password 迁移",17.)).child(label("1PUX 是明文。一次选择一个源库；不会覆盖已有条目。请核对差异并单独检查 Passkey。",14.,MUTED)).child(action("选择 .1pux 并对账",false,choose)).child(review)).child(backup).child(card().child(title("可移植导出",17.)).child(label("JSON 可由其他工具读取，不受主密码保护。不是加密备份。",14.,ALERT)).child(action("导出明文 JSON",false,export)))
}
