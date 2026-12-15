use crate::{
    state::Store,
    ui::*,
    vault::{self, Session},
};
use nsh_core::{
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};
use std::path::PathBuf;
use zeroize::Zeroizing;

mod removal;
fn choose(
    st: Store,
    choosing: Signal<bool>,
    restore: Signal<Option<PathBuf>>,
    deleting: Signal<Option<String>>,
) -> View {
    let root = st.root.get_untracked();
    let name = signal(String::new());
    let err = signal(String::new());
    let select = move |n: String| {
        restore.set(None);
        st.say("");
        st.vault_name.set(n);
        choosing.set(false);
    };
    let mut v = view()
        .w_full()
        .max_w(px(430.))
        .gap_3()
        .child(over("LIBRARY   /   本机目录"))
        .child(title("选择保管库", 27.))
        .child(label(
            "每个库使用独立的主密码。库名用于查找，不会加密。",
            14.,
            MUTED,
        ));
    if let Ok(r) = &root {
        for n in crate::library::names(r) {
            let t = crate::library::display_name(&n).to_owned();
            let target = n.clone();
            let exists = crate::library::path(r, &n).is_ok_and(|p| vault::exists(&p));
            let mut line = row().child(action(t, false, move || select(n.clone())).flex_1());
            if exists {
                let hint = format!(
                    "{} · {}",
                    tr("删除本机保管库"),
                    crate::library::display_name(&target)
                );
                line = line.child(
                    action("删除…", false, move || {
                        st.say("");
                        deleting.set(Some(target.clone()));
                    })
                    .accessibility_label(hint),
                );
            }
            v = v.child(line);
        }
    }
    v.child(label(move || tr(&st.message.get()).to_owned(), 13., GREEN))
        .child(named("新保管库名称", field("例如：工作资料", name, false)))
        .child(label(move || tr(&err.get()).to_owned(), 12., ALERT))
        .child(
            row()
                .child(action("新建独立库", true, move || {
                    let n = name.get_untracked();
                    let n = n.trim();
                    let r = root
                        .as_ref()
                        .map_err(|e| *e)
                        .and_then(|r| crate::library::path(r, n));
                    match r {
                        Ok(p) if !vault::exists(&p) && n != crate::library::PERSONAL => {
                            select(n.to_owned())
                        }
                        Ok(_) => err.set("名称已存在，请选择已有保管库。".into()),
                        Err(m) => err.set(m.into()),
                    }
                }))
                .child(action(
                    "返回",
                    false,
                    escape_action(move || choosing.set(false)),
                )),
        )
}
#[cfg(target_os = "macos")]
#[derive(Debug, PartialEq, Eq)]
enum AutoUnlock {
    Wait,
    SensorUnavailable,
    Skip,
    Prompt,
}
#[cfg(target_os = "macos")]
fn auto_unlock(
    active: bool,
    recently_used: bool,
    already_attempted: bool,
    entering_password: bool,
    sensor_available: impl FnOnce() -> bool,
) -> AutoUnlock {
    if already_attempted || entering_password {
        AutoUnlock::Skip
    } else if !active || !recently_used {
        AutoUnlock::Wait
    } else if !sensor_available() {
        AutoUnlock::SensorUnavailable
    } else {
        AutoUnlock::Prompt
    }
}
#[cfg(all(test, target_os = "macos"))]
#[test]
fn auto_touch_id_waits_for_foreground_and_does_not_repeat_or_interrupt_password() {
    use AutoUnlock::*;
    let no_probe = || panic!("don't probe before the foreground is ready or after cancellation");
    assert_eq!(auto_unlock(false, true, false, false, no_probe), Wait);
    assert_eq!(auto_unlock(true, false, false, false, no_probe), Wait);
    assert_eq!(auto_unlock(true, true, true, false, no_probe), Skip);
    assert_eq!(auto_unlock(true, true, false, true, no_probe), Skip);
    assert_eq!(
        auto_unlock(true, true, false, false, || false),
        SensorUnavailable
    );
    assert_eq!(auto_unlock(true, true, false, false, || true), Prompt);
}
pub fn gate(st: Store) -> impl IntoElement {
    let choosing = st.choosing_vault;
    let deleting = signal(None::<String>);
    let server = signal(false);
    let restore = signal(None::<PathBuf>);
    let cover = view()
        .w(px(332.))
        .h_full()
        .bg(RAIL)
        .p_8()
        .justify_between()
        .child(
            row()
                .child(mark(36.))
                .child(label("Upass", 24., CREAM).font_weight(FontWeight::BOLD)),
        )
        .child(
            view()
                .gap_4()
                .child(illustration(include_str!("../assets/dial.svg"), 268., 214.))
                .child(label("私人保管库", 32., CREAM).font_weight(FontWeight::BOLD))
                .child(label("你的密码，只留在你的设备上。", 14., MINT)),
        )
        .child(
            row()
                .justify_between()
                .child(label("LOCAL EDITION   01", 11., BRASS).letter_spacing(px(1.4)))
                .child(action("保管库设置", false, move || {
                    st.page.set(crate::state::Page::Settings)
                })),
        );
    let form = dynamic(move || {
        if server.get() {
            return crate::hosted_sync::restore(st, server);
        }
        if choosing.get() {
            if let Some(n) = deleting.get() {
                return removal::form(st, deleting, n);
            }
            return choose(st, choosing, restore, deleting);
        }
        let vault_name = st.vault_name.get();
        let dir = st
            .root
            .get_untracked()
            .and_then(|r| crate::library::path(&r, &vault_name));
        let exists = dir.as_ref().is_ok_and(|d| vault::exists(d));
        let file = restore.get();
        let is_restore = file.is_some();
        let new = !exists && !is_restore;
        let pass = signal(String::new());
        let confirm = signal(String::new());
        let err = signal(String::new());
        let bio_dir = dir
            .as_ref()
            .ok()
            // On Mac and Android capability can be temporarily false as the lock screen
            // mounts. Enrollment determines the UI; check availability at request time.
            .filter(|d| {
                exists
                    && !is_restore
                    && vault::enrolled(d)
                    && (cfg!(any(target_os = "macos", target_os = "android"))
                        || crate::biometry::available())
            })
            .cloned();
        #[cfg(target_os = "android")]
        let auto_bio = bio_dir
            .as_ref()
            .is_some_and(|p| vault::prefers_biometric(p));
        #[cfg(not(target_os = "android"))]
        let auto_bio = false;
        let unlocking = signal(false);
        let submit = move || {
            if unlocking.get_untracked() {
                return;
            }
            if exists && !is_restore {
                let Ok(path) = dir.clone() else {
                    err.set("无法读写保管库。".into());
                    return;
                };
                let password = Zeroizing::new(pass.get_untracked());
                if password.is_empty() {
                    err.set("请输入主密码。".into());
                    return;
                }
                let epoch = st.epoch.get_untracked();
                #[cfg(target_os = "macos")]
                let generation = crate::privacy::lock_generation();
                unlocking.set(true);
                err.set(String::new());
                spawn(async move {
                    let result = blocking(move || Session::unlock(&path, &password)).await;
                    if !unlocking.try_set(false)
                        || epoch != st.epoch.get_untracked()
                        || st.session.with_untracked(Option::is_some)
                        || lifecycle() == nsh_core::platform::Lifecycle::Background
                    {
                        return;
                    }
                    #[cfg(target_os = "macos")]
                    if generation != crate::privacy::lock_generation() {
                        return;
                    }
                    match result {
                        Ok(Ok(s)) => {
                            pass.set(String::new());
                            st.begin(s);
                        }
                        Ok(Err(e)) => err.set(e.into()),
                        Err(_) => err.set("无法读写保管库。".into()),
                    }
                });
                return;
            }
            let action = || {
                let d = dir.as_ref().map_err(|e| *e)?;
                let password = Zeroizing::new(pass.get_untracked());
                if new {
                    vault::check_new(&password, &confirm.get_untracked())?;
                    Session::create(d, &password)
                } else if let Some(p) = &file {
                    Session::restore(d, p, &password)
                } else {
                    Session::unlock(d, &password)
                }
            };
            match action() {
                Ok(s) => {
                    pass.set(String::new());
                    confirm.set(String::new());
                    st.begin(s);
                }
                Err(e) => err.set(e.into()),
            }
        };
        let submit = std::rc::Rc::new(submit);
        let enter = submit.clone();
        let enter2 = submit.clone();
        let mut f = view()
            .w_full()
            .max_w(px(430.))
            .gap_4()
            .child(over(if new {
                "01    /    SETUP"
            } else if is_restore {
                "01    /    RECOVERY"
            } else {
                "01    /    UNLOCK"
            }))
            .child(title(
                if new {
                    "创建你的保管库"
                } else if is_restore {
                    "恢复加密备份"
                } else {
                    "欢迎回来"
                },
                32.,
            ))
            .child(label(
                if new {
                    "设置一个只有你知道的主密码。无需注册，也没有找回密码的后门。"
                } else if is_restore {
                    "输入创建备份时的主密码。验证成功后才会写入本机。"
                } else if cfg!(target_os = "macos") && bio_dir.is_some() {
                    "将手指放在触控 ID 上解锁，也可以输入主密码。"
                } else {
                    "输入主密码，解锁这台设备上的私人保管库。"
                },
                14.,
                MUTED,
            ))
            .child(named(
                "主密码",
                master_field(
                    if new {
                        "至少 12 个字符"
                    } else {
                        "输入主密码"
                    },
                    pass,
                    !auto_bio,
                    move || enter(),
                ),
            ));
        #[cfg(debug_assertions)]
        if std::env::var_os("UPASS_QA_ROOT").is_some() {
            f = f.child(label("隔离测试目录", 12., MUTED));
        }
        if new {
            f = f.child(named(
                "确认主密码",
                master_field("再次输入主密码", confirm, false, move || enter2()),
            ));
        }
        f = f
            .child(when(
                move || !err.get().is_empty(),
                move || label(move || tr(&err.get()).to_owned(), 13., ALERT),
            ))
            .child(action(
                move || {
                    tr(if unlocking.get() {
                        "正在解锁…"
                    } else if new {
                        "创建保管库"
                    } else if is_restore {
                        "验证并恢复"
                    } else {
                        "解锁保管库"
                    })
                },
                true,
                move || submit(),
            ))
            .child(
                row()
                    .child(action("体验演示库", false, move || {
                        st.begin(Session::demo_localized(english()))
                    }))
                    .child(if is_restore {
                        action("返回创建", false, escape_action(move || restore.set(None)))
                            .into_element()
                    } else if new {
                        action("从备份恢复", false, move || {
                            spawn(async move {
                                match pick_paths(OpenDialog::files().filter(FileFilter::new(
                                    if english() {
                                        "Upass encrypted backup"
                                    } else {
                                        "Upass 加密备份"
                                    },
                                    ["upass"],
                                )))
                                .await
                                {
                                    Ok(Some(mut v)) => {
                                        if let Some(p) = v.pop() {
                                            restore.try_set(Some(p));
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(_) => {
                                        err.try_set("无法打开文件选择器。".into());
                                    }
                                }
                            });
                        })
                        .into_element()
                    } else {
                        view().into_element()
                    }),
            );
        f = f.child(action(
            if cfg!(target_os = "android") {
                "扫码配对或从同步服务器恢复…"
            } else {
                "从同步服务器恢复…"
            },
            false,
            move || server.set(true),
        ));
        if let Some(path) = bio_dir {
            #[cfg(target_os = "android")]
            let pref_path = path.clone();
            let busy = signal(false);
            let name = vault_name.clone();
            let start = std::rc::Rc::new(move |_manual: bool| {
                if busy.get_untracked() || unlocking.get_untracked() {
                    return;
                }
                #[cfg(target_os = "macos")]
                if _manual && !crate::biometry::available() {
                    err.set("触控 ID 暂不可用，请稍后重试或输入主密码。".into());
                    return;
                }
                #[cfg(target_os = "android")]
                if !crate::biometry::available() {
                    err.set("设备未配置可用的生物验证。".into());
                    return;
                }
                busy.set(true);
                err.set(String::new());
                let path = path.clone();
                let name = name.clone();
                let epoch = st.epoch.get_untracked();
                #[cfg(target_os = "android")]
                st.bio_attempt.set(Some((epoch, name.clone())));
                #[cfg(target_os = "macos")]
                let generation = crate::privacy::lock_generation();
                #[cfg(target_os = "macos")]
                let Some(widget) = crate::biometry::embedded::Gate::start(if english() {
                    "Unlock the Upass vault"
                } else {
                    "解锁 Upass 保管库"
                }) else {
                    busy.set(false);
                    if _manual {
                        err.set("请将 Upass 解锁窗口切到前台，再试一次。".into());
                    }
                    return;
                };
                // App activation can precede the key window. Do not consume the
                // foreground attempt until AppKit actually attached the Touch ID view.
                #[cfg(target_os = "macos")]
                st.bio_attempt.set(Some((
                    epoch,
                    name.clone(),
                    crate::privacy::window_presentation(),
                )));
                spawn(async move {
                    #[cfg(target_os = "macos")]
                    let result = {
                        let id = widget.0;
                        blocking(move || {
                            vault::PendingUnlock::prepare(path, |blob| {
                                crate::biometry::embedded::unwrap(id, blob)
                            })
                        })
                        .await
                    };
                    #[cfg(target_os = "android")]
                    let result = blocking(move || vault::PendingUnlock::android(path)).await;
                    #[cfg(not(any(target_os = "macos", target_os = "android")))]
                    let result = blocking(move || Session::unlock_biometric(&path)).await;
                    // A background transition, another unlock or a disposed gate invalidates the prompt.
                    if !busy.try_set(false)
                        || epoch != st.epoch.get_untracked()
                        || st.vault_name.get_untracked() != name
                        || st.page.get_untracked() != crate::state::Page::Browse
                        || st.session.with_untracked(Option::is_some)
                        || choosing.get_untracked()
                        || restore.get_untracked().is_some()
                        || server.get_untracked()
                        || lifecycle() == nsh_core::platform::Lifecycle::Background
                    {
                        return;
                    }
                    #[cfg(target_os = "macos")]
                    if generation != crate::privacy::lock_generation()
                        || !widget.valid()
                        || unlocking.get_untracked()
                    {
                        return;
                    }
                    #[cfg(any(target_os = "macos", target_os = "android"))]
                    let result = result.map(|r| r.and_then(|pending| pending.finish()));
                    match result {
                        Ok(Ok(s)) => st.begin(s),
                        _ => err.set(crate::biometry::FAILED.into()),
                    }
                });
            });
            #[cfg(target_os = "macos")]
            {
                let start = start.clone();
                let ticket = (st.epoch.get_untracked(), vault_name.clone());
                // Owned by this form. Let it paint first, and never show system UI
                // over another application. A UI rebuild or cancelled sheet must not re-prompt.
                spawn(async move {
                    loop {
                        timer(std::time::Duration::from_millis(200)).await;
                        if st.epoch.get_untracked() != ticket.0
                            || st.vault_name.get_untracked() != ticket.1
                            || st.page.get_untracked() != crate::state::Page::Browse
                            || choosing.get_untracked()
                            || restore.get_untracked().is_some()
                            || server.get_untracked()
                            || st.session.with_untracked(Option::is_some)
                        {
                            break;
                        }
                        let presentation = crate::privacy::window_presentation();
                        match auto_unlock(
                            lifecycle() == nsh_core::platform::Lifecycle::Active,
                            crate::privacy::ready_for_touch_id(),
                            st.bio_attempt.with_untracked(|last| {
                                last.as_ref().is_some_and(|(e, n, p)| {
                                    *e == ticket.0 && n == &ticket.1 && *p == presentation
                                })
                            }),
                            unlocking.get_untracked() || !pass.with_untracked(String::is_empty),
                            crate::biometry::available,
                        ) {
                            AutoUnlock::Wait => continue,
                            AutoUnlock::SensorUnavailable => {
                                timer(std::time::Duration::from_secs(2)).await
                            }
                            AutoUnlock::Skip => timer(std::time::Duration::from_millis(600)).await,
                            AutoUnlock::Prompt => start(false),
                        }
                    }
                });
            }
            #[cfg(target_os = "android")]
            {
                let checked = signal(auto_bio);
                let start = start.clone();
                let name = vault_name.clone();
                effect(move || {
                    let epoch = st.epoch.get();
                    if lifecycle() != nsh_core::platform::Lifecycle::Active
                        || !checked.get_untracked()
                        || st.vault_name.get_untracked() != name
                        || st.page.get_untracked() != crate::state::Page::Browse
                        || choosing.get_untracked()
                        || restore.get_untracked().is_some()
                        || st.session.with_untracked(Option::is_some)
                        || !pass.get_untracked().is_empty()
                        || st.bio_attempt.with_untracked(|last| {
                            last.as_ref()
                                .is_some_and(|(e, n)| *e == epoch && n == &name)
                        })
                    {
                        return;
                    }
                    start(false);
                });
                let name = vault_name.clone();
                f = f
                    .child(
                        nsh_base::checkbox()
                            .checked(Prop::bind(move || checked.get()))
                            .accessibility_label(tr("始终优先使用生物验证"))
                            .min_h(px(48.))
                            .justify_center()
                            .on_change(move |value: &bool| {
                                if vault::prefer_biometric(&pref_path, *value).is_ok() {
                                    // Opting in affects the next lock, not the form being edited.
                                    st.bio_attempt
                                        .set(Some((st.epoch.get_untracked(), name.clone())));
                                    checked.set(*value);
                                } else {
                                    err.set("无法保存本机偏好设置。".into());
                                }
                            })
                            .child(
                                row()
                                    .child(label(
                                        move || if checked.get() { "☑" } else { "☐" },
                                        20.,
                                        GREEN,
                                    ))
                                    .child(label("始终优先使用生物验证", 15., INK)),
                            ),
                    )
                    .child(label(
                        "下次解锁时自动验证；取消后可输入主密码。",
                        13.,
                        MUTED,
                    ));
            }
            f = f.child(action("使用生物验证解锁", false, move || {
                start(true)
            }));
        }
        f.child(
            row()
                .child(
                    label(
                        if english() {
                            format!("Current: {}", crate::library::display_name(&vault_name))
                        } else {
                            format!("当前：{}", crate::library::display_name(&vault_name))
                        },
                        12.,
                        MUTED,
                    )
                    .flex_1()
                    .number_of_lines(1),
                )
                .child(action("切换或新建库", false, move || {
                    st.say("");
                    deleting.set(None);
                    choosing.set(true)
                })),
        )
        .child(label("Argon2id   /   AES-256-GCM", 11., MUTED).letter_spacing(px(0.8)))
    });
    let layout = view().flex_1().flex_row().bg(PAPER);
    let layout = if cfg!(any(target_os = "ios", target_os = "android")) {
        layout
    } else {
        layout.child(cover)
    };
    layout.child(
        scroll()
            .keyboard_taps(KeyboardTaps::Handled)
            .flex_1()
            .child(
                view()
                    .min_h(px(548.))
                    .justify_center()
                    .items_center()
                    .p_8()
                    .child(form),
            ),
    )
}
