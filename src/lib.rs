mod browser;
mod editor;
mod enpass_tags;
mod entry_menu;
#[cfg(test)]
mod exchange_tests;
mod extension;
mod gate;
mod i18n;
#[cfg(test)]
mod import_tests;
mod library;
mod migration;
mod model;
mod otp;
mod preferences;
mod privacy;
mod settings;
mod state;
#[cfg(test)]
mod tests;
mod transfer;
mod ui;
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
    effect(move || set_color_scheme(st.prefs.get().appearance()));
    privacy::start();
    set_interval(Duration::from_secs(1), move || {
        if privacy::expired() && st.session.with_untracked(Option::is_some) {
            st.lock();
        }
    });
    set_interval(Duration::from_millis(150), move || {
        if st.bridge.with_untracked(Option::is_some) {
            if privacy::expired() {
                st.lock();
            } else {
                st.bridge.with_untracked(|b| {
                    if let Some(b) = b {
                        b.poll(st);
                    }
                });
            }
        }
    });
    let workspace = move || {
        on_key("mod+l", move |_| st.lock());
        view()
            .flex_1()
            .child(dynamic(move || match st.page.get() {
                Page::Browse => browser::browse(st).into_element(),
                Page::Settings => settings::settings(st).into_element(),
                Page::Rekey => settings::rekey(st).into_element(),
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
                    .child(ui::label("⌘F 搜索     ⌘N 新建     ⌘, 设置", 11., ui::MUTED)),
            )
    };
    dynamic(move || {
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
    })
}
