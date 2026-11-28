use crate::{privacy, state::Store, ui::*};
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
        .default_size(size(px(500.), px(360.)))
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
    let copy = move |which: u8| {
        if privacy::expired() {
            st.lock();
            return;
        }
        let Some(id) = rows.with_untracked(|v| v.get(index.get_untracked()).map(|e| e.0)) else {
            return;
        };
        let Some(e) = st.entry(id).filter(|e| e.active()) else {
            return;
        };
        let otp;
        let value = match which {
            0 => &e.secret,
            1 => &e.account,
            _ => {
                otp = crate::otp::totp(&e.otp, chrono::Utc::now().timestamp() as u64)
                    .unwrap_or_default();
                &otp
            }
        };
        if value.is_empty() {
            st.say("此条目没有该字段。");
            return;
        }
        if privacy::copy(value) {
            st.say("已复制 · 剪贴板将在 30 秒后清除");
            close();
        } else {
            st.say("未能写入剪贴板。");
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
                let n = rows.with_untracked(Vec::len);
                if n > 0 {
                    index.set(
                        (index.get_untracked() as isize + step).rem_euclid(n as isize) as usize,
                    )
                }
            },
        );
    }
    for (key, which) in [("mod+u", 1), ("mod+t", 2)] {
        on_key_with(
            key,
            KeyOptions {
                when: When::Always,
                ..Default::default()
            },
            move |_| copy(which),
        );
    }
    let cancel = escape_action(close);
    on_key("mod+l", move |_| st.lock());
    // Give the detached window a definite viewport even on its first layout pass.
    view()
        .h(px(360.))
        .w_full()
        .bg(PAPER)
        .p_3()
        .gap_2()
        .child(
            bound_field(
                "快速搜索条目",
                false,
                move || query.get(),
                move |s| {
                    index.set(0);
                    query.set(s.into());
                },
            )
            .element_ref(&search)
            .auto_focus(true)
            .on_submit(move |_: &str| copy(0)),
        )
        .child(scroll().min_h(px(196.)).flex_1().child(dynamic(move || {
            let selected = index.get();
            let result = rows.get();
            if result.is_empty() {
                return view().p_2().child(label("没有匹配的条目", 14., MUTED));
            }
            let mut v = view();
            for (i, (_, name, sub, _)) in result.into_iter().enumerate() {
                v = v.child(action(
                    format!("{name}    {sub}"),
                    i == selected,
                    move || index.set(i),
                ));
            }
            v
        })))
        .child(label(move || tr(&st.message.get()).to_owned(), 12., MUTED))
        .child(
            row()
                .flex_wrap()
                .child(action("↵ 密码", false, move || copy(0)))
                .child(action("⌘U 账号", false, move || copy(1)))
                .child(action("⌘T 验证码", false, move || copy(2)))
                .child(action("取消", false, cancel)),
        )
}
