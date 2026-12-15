use super::*;

pub(super) fn form(st: Store, selected: Signal<Option<String>>, name: String) -> View {
    let password = signal(String::new());
    let busy = signal(false);
    let err = signal(String::new());
    let display = crate::library::display_name(&name).to_owned();
    let heading = format!("{} · {}", tr("删除本机保管库"), display);
    let back = escape_action(move || selected.set(None));
    let submit = move || {
        if busy.get_untracked() {
            return;
        }
        let pass = Zeroizing::new(password.get_untracked());
        if pass.is_empty() {
            err.set("请输入主密码。".into());
            return;
        }
        let Ok(root) = st.root.get_untracked() else {
            err.set("无法读写保管库。".into());
            return;
        };
        let name = name.clone();
        let epoch = st.epoch.get_untracked();
        #[cfg(target_os = "macos")]
        let generation = crate::privacy::lock_generation();
        busy.set(true);
        err.set(String::new());
        dismiss_keyboard();
        let answer = nsh_base::alert_dialog()
            .title(format!("{} · {}", tr("确认永久删除本机库？"), display))
            .cancel("cancel", tr("取消"))
            .destructive("delete", tr("永久删除"))
            .show();
        spawn(async move {
            let current = || {
                busy.try_get() == Some(true)
                    && st.choosing_vault.get_untracked()
                    && selected.get_untracked().as_ref() == Some(&name)
                    && st.epoch.get_untracked() == epoch
                    && st.session.with_untracked(Option::is_none)
                    && lifecycle() != nsh_core::platform::Lifecycle::Background
            };
            if !answer
                .await
                .is_ok_and(|a| a.action.as_deref() == Some("delete"))
                || !current()
            {
                busy.try_set(false);
                return;
            }
            let target = name.clone();
            let result =
                blocking(move || vault::removal::Removal::verify(root, target, &pass)).await;
            if !current() {
                busy.try_set(false);
                return;
            }
            #[cfg(target_os = "macos")]
            if generation != crate::privacy::lock_generation() {
                busy.set(false);
                return;
            }
            match result
                .map_err(|_| "无法读写保管库。")
                .and_then(|r| r)
                .and_then(|r| r.commit())
            {
                Ok(()) => {
                    password.set(String::new());
                    selected.set(None);
                    if st.vault_name.get_untracked() == name {
                        st.vault_name.set(crate::library::PERSONAL.to_owned());
                    }
                    st.set_pref(|p| {
                        if p.last_vault == name {
                            p.last_vault.clear()
                        }
                        p.vault_aliases.remove(&name);
                    });
                    st.say("已删除本机保管库文件。服务器和其他设备未更改。");
                }
                Err(e) => {
                    busy.set(false);
                    err.set(e.into());
                }
            }
        });
    };
    view().w_full().max_w(px(430.)).gap_3().child(title(heading,24.))
        .child(label("永久删除此设备上的库文件、库目录内的自动备份、同步配对和信任记录。不会删除服务器、其他设备或外部备份。此操作不可撤销。",14.,ALERT))
        .child(named("主密码",master_field("输入主密码",password,false,|| {})))
        .child(label(move || tr(&err.get()).to_owned(),13.,ALERT))
        .child(action("删除本机保管库…",false,submit).disabled(Prop::bind(move || busy.get())))
        .child(action("取消",false,back))
}
