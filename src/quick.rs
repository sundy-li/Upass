mod actions;
use crate::{privacy, state::Store, ui::*};
use actions::Action;
use nsh_core::{
    desktop::{WindowAttributes, WindowKind, WindowLevel},
    element::{
        KeyOptions,
        desktop::{current_window, register_global_shortcut, window},
    },
    keymap::When,
    prelude::*,
};
unsafe extern "C" {
    fn up_quick_activate();
    fn up_quick_return();
}
pub fn setup(st: Store) -> impl IntoElement {
    let main = current_window();
    let summons = signal(0u64);
    let request = move || {
        if st.recording_hotkey.get_untracked() {
            return;
        }
        unsafe { up_quick_activate() };
        if privacy::expired() {
            st.lock();
        }
        if st.session.with_untracked(Option::is_none) {
            main.show();
            main.focus();
            st.page.set(crate::state::Page::Browse);
        }
        summons.update(|n| *n = n.wrapping_add(1));
        st.quick.set(true);
    };
    // NSH disposes the previous effect's registration and pending task before rebinding.
    // A memo keeps unrelated changes (appearance/language) from releasing a working shortcut.
    let selected = computed(move || {
        if st.recording_hotkey.get() {
            crate::hotkey::Hotkey::Off
        } else {
            st.prefs.get().hotkey
        }
    });
    effect(move || {
        let h = selected.get();
        st.hotkey_failed.set(false);
        if let Some(keys) = h.binding() {
            let registration = register_global_shortcut(&keys, request.clone());
            spawn(async move {
                let ok = registration.await;
                if st.prefs.get_untracked().hotkey == h {
                    st.hotkey_failed.set(!ok);
                }
            });
        }
    });
    let mut panel_attrs = WindowAttributes::default();
    panel_attrs.activate = Some(true);
    panel_attrs.level = Some(WindowLevel::Floating);
    panel_attrs.close_on_escape = Some(false); // Escape handler also returns to the invoking app.
    panel_attrs.resizable = Some(false);
    window()
        .id("upass-quick")
        .kind(WindowKind::Dialog)
        .attributes(panel_attrs)
        .title("Upass · Quick Access")
        .default_size(size(px(560.), px(460.)))
        .open(move || st.quick.get() && st.session.with(Option::is_some))
        .on_open_change(move |e| {
            if !e.open {
                st.quick.set(false);
            }
        })
        .content(move || panel(st, summons))
}
fn panel(st: Store, summons: Signal<u64>) -> View {
    let search = element_ref();
    let win = current_window();
    // The native window initially assigns first responder to its root. Focus the field
    // after AppKit reports this panel became key, not while its subtree is mounting.
    let shown = {
        let win = win.clone();
        computed(move || win.state().is_some_and(|s| s.visible))
    };
    let focused = {
        let win = win.clone();
        computed(move || win.state().is_some_and(|s| s.focused))
    };
    effect(move || {
        summons.get();
        if shown.get() {
            win.focus();
            search.focus();
        }
    });
    effect(move || {
        if focused.get() {
            search.focus();
        }
    });
    on_key("mod+f", move |_| search.focus());
    let query = signal(String::new());
    let index = signal(0usize);
    // Pin the second level to an immutable entry ID, not the sorted result position.
    let target = signal(None::<u64>);
    let action_query = signal(String::new());
    let action_index = signal(0usize);
    let feedback = signal("");
    let choices = computed(move || {
        st.rev.get();
        let id = target.get();
        let q = action_query.get();
        st.read(|s| {
            id.and_then(|i| s.data.get(i))
                .map(|e| Action::list(e, &q))
                .unwrap_or_default()
        })
    });
    let rows = computed(move || {
        let q = query.get();
        st.rev.get();
        st.read(|s| {
            let mut result = s
                .data
                .entries
                .iter()
                .filter(|e| e.active() && e.matches(&q))
                .map(|e| (e.id, e.title.clone(), e.subtitle(), e.favorite))
                .collect::<Vec<_>>();
            result.sort_by_cached_key(|e| (!e.3, e.1.to_lowercase()));
            result.truncate(8);
            result
        })
    });
    let close = move || {
        st.quick.set(false);
        unsafe { up_quick_return() };
    };
    let selected_id = move || rows.with_untracked(|v| v.get(index.get_untracked()).map(|e| e.0));
    let open_actions = move |id| {
        target.set(Some(id));
        action_query.set(String::new());
        action_index.set(0);
        feedback.set("");
        search.focus();
    };
    let copy = move |which: Action| {
        if privacy::expired() {
            st.lock();
            return;
        }
        let Some(id) = target.get_untracked().or_else(selected_id) else {
            return;
        };
        match st.read(|s| s.data.get(id).and_then(|e| which.copy(e))) {
            Some(true) => {
                st.used(id);
                st.say("已复制 · 剪贴板将在 30 秒后清除");
                close();
            }
            Some(false) => feedback.set("未能写入剪贴板。"),
            None => feedback.set("此条目没有该字段。"),
        }
    };
    for (key, step) in [("down", 1isize), ("up", -1)] {
        on_key_with(
            key,
            KeyOptions {
                when: When::Always,
                ..Default::default()
            },
            move |_| {
                let (cursor, n) = if target.get_untracked().is_some() {
                    (action_index, choices.with_untracked(Vec::len))
                } else {
                    (index, rows.with_untracked(Vec::len))
                };
                if n > 0 {
                    cursor.set(
                        (cursor.get_untracked() as isize + step).rem_euclid(n as isize) as usize,
                    );
                }
            },
        );
    }
    for (key, which) in [("mod+u", Action::Account), ("mod+t", Action::Code)] {
        on_key_with(
            key,
            KeyOptions {
                when: When::Always,
                ..Default::default()
            },
            move |_| copy(which),
        );
    }
    let cancel = escape_action(move || {
        if target.get_untracked().is_some() {
            target.set(None);
            action_query.set(String::new());
            feedback.set("");
            search.focus();
        } else {
            close();
        }
    });
    let submit = move || {
        if target.get_untracked().is_some() {
            if let Some(a) =
                choices.with_untracked(|v| v.get(action_index.get_untracked()).map(|p| p.0))
            {
                copy(a);
            }
        } else if let Some(id) = selected_id() {
            open_actions(id);
        }
    };
    on_key("mod+l", move |_| st.lock());
    // Give the detached window a definite viewport even on its first layout pass.
    view()
        .h(px(460.))
        .w_full()
        .bg(PAPER)
        .p_3()
        .gap_2()
        .child(
            row()
                .child(mark(20.))
                .child(
                    title(
                        move || {
                            st.rev.get();
                            target
                                .get()
                                .and_then(|id| {
                                    st.read(|s| {
                                        s.data
                                            .get(id)
                                            .filter(|e| e.active())
                                            .map(|e| e.title.clone())
                                    })
                                })
                                .unwrap_or_else(|| tr("快速取用").to_owned())
                        },
                        17.,
                    )
                    .number_of_lines(1)
                    .flex_1(),
                )
                .child(label(
                    move || {
                        tr(if target.get().is_some() {
                            "条目操作"
                        } else {
                            "全部条目"
                        })
                    },
                    12.,
                    MUTED,
                )),
        )
        .child(
            bound_field(
                "快速搜索条目",
                false,
                move || {
                    if target.get().is_some() {
                        action_query.get()
                    } else {
                        query.get()
                    }
                },
                move |s| {
                    feedback.set("");
                    if target.get_untracked().is_some() {
                        action_index.set(0);
                        action_query.set(s.into());
                    } else {
                        index.set(0);
                        query.set(s.into());
                    }
                },
            )
            .placeholder(move || {
                tr(if target.get().is_some() {
                    "搜索条目操作"
                } else {
                    "快速搜索条目"
                })
            })
            .element_ref(&search)
            .auto_focus(true)
            .on_submit(move |_: &str| submit()),
        )
        .child(scroll().min_h(px(196.)).flex_1().child(dynamic(move || {
            if target.get().is_some() {
                let opts = choices.get();
                if opts.is_empty() {
                    return view().p_2().child(label("没有匹配的操作", 14., MUTED));
                }
                let mut v = view().gap_1();
                for (i, (a, name)) in opts.into_iter().enumerate() {
                    v = v.child(palette_row(name, i == action_index.get(), move || copy(a)));
                }
                return v;
            }
            let selected = index.get();
            let result = rows.get();
            if result.is_empty() {
                return view().p_2().child(label("没有匹配的条目", 14., MUTED));
            }
            let mut v = view();
            for (i, (id, name, sub, _)) in result.into_iter().enumerate() {
                v = v.child(palette_row(
                    format!("{name}    {sub}"),
                    i == selected,
                    move || {
                        index.set(i);
                        open_actions(id);
                    },
                ));
            }
            v
        })))
        .child(label(move || tr(feedback.get()), 12., ALERT))
        .child(
            row()
                .border_t_1()
                .border_color(LINE)
                .pt_2()
                .child(
                    label(
                        move || {
                            tr(if target.get().is_some() {
                                "↑ ↓ 选择　↵ 执行操作"
                            } else {
                                "↑ ↓ 选择　↵ 查看操作"
                            })
                        },
                        13.,
                        MUTED,
                    )
                    .flex_1(),
                )
                .child(action(
                    move || {
                        tr(if target.get().is_some() {
                            "Esc 返回搜索"
                        } else {
                            "取消"
                        })
                    },
                    false,
                    cancel,
                )),
        )
}

fn palette_row(name: String, selected: bool, run: impl Fn() + 'static) -> impl IntoElement {
    nsh_base::button()
        .accessibility_label(name.clone())
        .on_press(run)
        .selected(selected)
        .flex_row()
        .items_center()
        .h(px(34.))
        .px_3()
        .gap_2()
        .rounded(px(5.))
        .bg(if selected { WASH } else { PAPER })
        .hover(|s| s.bg(WASH))
        .focus_visible(|s| s.outline(px(2.)).outline_color(GREEN))
        .child(label(name, 14., INK).number_of_lines(1).flex_1())
        .child(label(if selected { "↵" } else { "" }, 13., MUTED))
}
