#[cfg(any(target_os = "android", test))]
mod android_fill;
mod biometry;
mod browser;
#[cfg(target_os = "macos")]
pub mod cli_access;
mod editor;
mod enpass_tags;
mod entry_menu;
#[cfg(test)]
mod exchange_tests;
mod extension;
#[cfg(all(feature = "local-ai", target_os = "macos", target_arch = "aarch64"))]
mod field_ai;
#[cfg(target_os = "macos")]
mod file_menu;
mod gate;
mod hosted_sync;
mod hotkey;
mod i18n;
#[cfg(test)]
mod import_tests;
#[cfg(target_os = "macos")]
mod key_agent;
mod library;
#[cfg(target_os = "macos")]
#[path = "../server/src/names.rs"]
mod local_names;
mod migration;
mod model;
mod onepux;
mod otp;
mod portability;
mod preferences;
#[cfg(target_os = "macos")]
mod privacy;
#[cfg(not(target_os = "macos"))]
#[path = "privacy_portable.rs"]
mod privacy;
mod private_fs;
#[cfg(target_os = "macos")]
mod quick;
#[cfg(target_os = "macos")]
mod recorder;
mod settings;
mod ssh;
#[cfg(target_os = "macos")]
mod ssh_socket;
mod state;
#[cfg(test)]
mod tests;
mod transfer;
mod ui;
#[cfg(target_os = "macos")]
mod updates;
mod vault;
use nsh_core::prelude::*;
use state::{Page, Store};
use std::time::Duration;
#[native_module("upass/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}
/// Upass 的原生 macOS 保管库窗口。
#[component]
pub fn App() -> impl IntoElement {
    let st = Store::new();
    provide_context(st.prefs);
    effect(move || {
        let prefs = st.prefs.get();
        privacy::set_lock_seconds(prefs.auto_lock.seconds());
        set_color_scheme(prefs.appearance());
    });
    privacy::start();
    #[cfg(target_os = "macos")]
    file_menu::setup(st);
    set_interval(Duration::from_secs(1), move || {
        if privacy::expired() && st.session.with_untracked(Option::is_some) {
            st.lock();
        }
    });
    let main_window = nsh_core::element::desktop::current_window();
    set_interval(Duration::from_millis(150), move || {
        if st.bridge.with_untracked(Option::is_some) {
            if st.session.with_untracked(Option::is_some) && privacy::expired() {
                st.lock();
            } else {
                st.bridge.with_untracked(|b| {
                    if let Some(b) = b {
                        b.poll(st, || {
                            main_window.show();
                            main_window.focus();
                        });
                    }
                });
            }
        }
    });
    set_interval(Duration::from_secs(60), move || {
        hosted_sync::automatic_tick(st);
        if let Some(Err(m)) = st.read(|s| Some(s.rotate_backups())) {
            st.say(m);
        }
    });
    #[cfg(target_os = "macos")]
    set_interval(Duration::from_millis(50), move || {
        if let Some(agent) = st.agent.get_untracked() {
            if privacy::expired() {
                st.lock();
                return;
            }
            agent.poll(st);
        }
    });
    #[cfg(target_os = "macos")]
    let quick = quick::setup(st);
    #[cfg(not(target_os = "macos"))]
    let quick = {
        effect(move || {
            if lifecycle() == nsh_core::platform::Lifecycle::Background
                && st.prefs.with_untracked(|p| p.auto_lock.seconds() != 0)
            {
                st.lock();
            }
        });
        view()
    };
    let workspace = move || {
        on_key("mod+l", move |_| st.lock());
        view()
            .flex_1()
            .child(dynamic(move || {
                #[cfg(target_os = "macos")]
                if let Some(p) = st.agent_prompt.get() {
                    return ssh::agent_prompt(st, p).into_element();
                }
                match st.page.get() {
                    Page::Browse => browser::browse(st).into_element(),
                    Page::Settings => settings::settings(st).into_element(),
                    page @ (Page::Import | Page::Export) => {
                        portability::exchange(st, page == Page::Export).into_element()
                    }
                    Page::Rekey => settings::rekey(st).into_element(),
                    #[cfg(target_os = "macos")]
                    Page::Tool(tool) => file_menu::tool_page(st, tool).into_element(),
                }
            }))
            .child(
                ui::row()
                    .h(px(28.))
                    .px_3()
                    .bg(ui::CARD)
                    .border_t_1()
                    .border_color(ui::LINE)
                    .justify_between()
                    .child(ui::label(
                        move || {
                            let msg = st.message.get();
                            if msg.is_empty() {
                                if st.read(|s| s.is_demo()) {
                                    ui::tr("演示模式 · 不写入磁盘").to_owned()
                                } else {
                                    ui::tr("本机保管库 · 加密存储").to_owned()
                                }
                            } else {
                                ui::tr(&msg).to_owned()
                            }
                        },
                        12.,
                        ui::GREEN,
                    ))
                    .child(when(
                        || cfg!(target_os = "macos"),
                        move || {
                            ui::action(
                                move || {
                                    if st.hotkey_failed.get() {
                                        ui::tr("快速取用（快捷键不可用）").to_owned()
                                    } else {
                                        let h = st.prefs.get().hotkey;
                                        if h == hotkey::Hotkey::Off {
                                            ui::tr("快速取用").into()
                                        } else {
                                            format!("{} {}", ui::tr("快速取用"), h.label())
                                        }
                                    }
                                },
                                false,
                                move || st.quick.set(true),
                            )
                        },
                    )),
            )
    };
    let root = view().flex_1();
    // Android draws edge to edge. Inset the common shell once, including the locked pages.
    #[cfg(target_os = "android")]
    let root = root.bg(ui::PAPER).p_safe_area();
    root.child(quick).child(dynamic(move || {
        // Rebuild presentation on explicit preference changes, never on a system color change.
        st.prefs.get();
        view().flex_1().bg(ui::PAPER).child(
            when(move || st.session.with(Option::is_some), workspace).otherwise(move || {
                dynamic(move || {
                    if st.page.get() == Page::Settings {
                        settings::locked_settings(st).into_element()
                    } else {
                        on_key("mod+,", move |_| st.page.set(Page::Settings));
                        gate::gate(st).into_element()
                    }
                })
            }),
        )
    }))
}
