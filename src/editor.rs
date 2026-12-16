use crate::{
    model::{CustomField, Entry, Kind, generate},
    state::{Filter, Inspector, Store},
    ui::*,
};
use nsh_core::prelude::*;
pub fn editor(st: Store, id: Option<u64>, mode: Signal<Inspector>) -> impl IntoElement {
    let f = st.filter.get_untracked();
    let e = id.and_then(|i| st.entry(i)).unwrap_or_else(|| {
        let mut entry = Entry::blank(if let Filter::Type(k) = f {
            k
        } else {
            Kind::Login
        });
        if let Filter::Tag(ref tag) = f {
            entry.tags = tag.clone();
        }
        entry
    });
    let key = e.id;
    let k = signal(e.kind);
    let name = signal(e.title.clone());
    let user = signal(e.account.clone());
    let pass = signal(e.secret.clone());
    let site = signal(e.extra.clone());
    let otp = signal(e.otp.clone());
    let notes = signal(e.notes.clone());
    let tags = signal(e.tags.clone());
    let fields = signal(e.custom.iter().cloned().enumerate().collect::<Vec<_>>());
    let warning = signal(String::new());
    let access = signal(e.automation.clone());
    let original_kind = e.kind;
    let initial_names = signal(e.custom.iter().map(|x| x.name.clone()).collect::<Vec<_>>());
    let expanded = signal(!e.automation.is_empty());
    let save = std::rc::Rc::new(move || {
        let mut d = e.clone();
        d.kind = k.get_untracked();
        d.title = name.get_untracked();
        d.tags = crate::model::join_tags(&tags.get_untracked());
        d.notes = notes.get_untracked();
        d.custom = fields.with_untracked(|v| v.iter().map(|(_, f)| f.clone()).collect());
        if !matches!(d.kind, Kind::Note | Kind::SshKey) {
            d.secret = pass.get_untracked();
            d.account = user.get_untracked();
            d.extra = site.get_untracked();
        }
        if d.kind.credentials() {
            d.otp = otp.get_untracked();
        }
        d.automation = access.get_untracked();
        if d.kind != original_kind {
            d.automation.clear();
        }
        let originals = initial_names.get_untracked();
        let retained = fields.with_untracked(|rows| {
            rows.iter()
                .filter(|(i, f)| originals.get(*i) == Some(&f.name))
                .map(|(_, f)| format!("custom/{}", f.name))
                .collect::<Vec<_>>()
        });
        d.automation
            .retain(|key, _| !key.starts_with("custom/") || retained.contains(key));
        let allowed = d
            .automation
            .keys()
            .filter(|key| d.automation_access(key) != crate::model::Access::Private)
            .cloned()
            .collect::<Vec<_>>();
        d.automation.retain(|key, _| allowed.contains(key));
        if let Err(m) = d.validate() {
            st.say(m);
            warning.set(tr(m).into());
            return;
        }
        if st.mutate(move |r| r.put(d)) {
            // Stay in the current category/search if the saved entry belongs there.
            if !st.visible().contains(&key) {
                st.query.set(String::new());
                if !st.visible().contains(&key) {
                    st.filter.set(Filter::All);
                }
            }
            st.selected.set(Some(key));
            mode.set(Inspector::Detail);
            st.say("条目已保存。");
        }
    });
    let shortcut = save.clone();
    on_key("mod+s", move |_| shortcut());
    let header = row()
        .justify_between()
        .child(
            view()
                .gap_1()
                .child(over("WORKSPACE   /   编辑台"))
                .child(title(
                    if id.is_some() {
                        "编辑条目"
                    } else {
                        "新建条目"
                    },
                    26.,
                )),
        )
        .child(
            row()
                .child(action(
                    "放弃修改",
                    false,
                    escape_action(move || {
                        st.say("");
                        mode.set(Inspector::Detail)
                    }),
                ))
                .child(action("保存条目", true, move || save())),
        );
    let mut types = row().flex_wrap().child(label("条目类型", 13., MUTED));
    if id.is_none() {
        for typ in Kind::OFFERED {
            types = types.child(dynamic(move || {
                action(typ.label(), k.get() == typ, move || k.set(typ))
            }));
        }
    } else {
        types = types.child(label(k.get_untracked().label(), 14., GREEN));
    }
    let details = dynamic(move || {
        let kind = k.get();
        if kind == Kind::SshKey {
            return view().child(label(
                "保存条目后，可在详情中导入或生成 Ed25519 密钥。不要将私钥粘贴到备注或附件。",
                14.,
                MUTED,
            ));
        }
        if kind == Kind::Note {
            return view();
        }
        view()
            .gap_3()
            .child(field_row(kind.account(), field("账号或姓名", user, false)))
            .child(field_row(kind.secret(), field("保密字段", pass, true)))
            .child(field_row(
                kind.extra(),
                field(
                    if matches!(kind, Kind::Login | Kind::Card) {
                        "网址或有效期"
                    } else {
                        kind.extra()
                    },
                    site,
                    false,
                ),
            ))
    });
    #[cfg(all(feature = "local-ai", target_os = "macos", target_arch = "aarch64"))]
    let paste_panel = if id.is_none() {
        crate::field_ai::panel(st, move |mut draft| {
            // Never replace manual edits (including edits made while MLX was working).
            if [name, user, pass, site, otp, notes]
                .iter()
                .any(|s| s.with_untracked(|v| !v.is_empty()))
                || fields.with_untracked(|v| !v.is_empty())
            {
                return Err("请在空白的新条目中使用 AI 录入。");
            }
            k.set(Kind::Login);
            for (slot, value) in [
                (name, &mut draft.title),
                (user, &mut draft.user),
                (pass, &mut draft.pass),
                (site, &mut draft.site),
                (otp, &mut draft.otp),
                (notes, &mut draft.notes),
            ] {
                slot.set(std::mem::take(value));
            }
            fields.set(
                std::mem::take(&mut draft.custom)
                    .into_iter()
                    .enumerate()
                    .collect(),
            );
            Ok(())
        })
    } else {
        view()
    };
    #[cfg(not(all(feature = "local-ai", target_os = "macos", target_arch = "aarch64")))]
    let paste_panel = view();
    let form = view()
        .w_full()
        .max_w(px(690.))
        .gap_3()
        .child(
            row()
                .child(dynamic(move || badge(k.get(), 39.)))
                .child(field("条目名称", name, false).auto_focus(true).flex_1()),
        )
        .child(paste_panel)
        .child(types)
        .child(details)
        .child(when(
            move || k.get().credentials(),
            move || {
                view().gap_3().child(generator(st, pass)).child(named(
                    "动态验证码（选填，Base32 或 otpauth 链接）",
                    field("TOTP 密钥", otp, true),
                ))
            },
        ))
        .child(custom_fields(st, fields))
        .child(action("自动化访问权限",false,move||expanded.update(|v| *v = !*v)))
        .child(when(move||expanded.get(),move||dynamic(move||{
            use crate::model::Access;
            let mut panel=view().gap_2().child(label(tr("默认仅个人。CI 允许本机 CLI 和新签发的服务授权；仅代理不允许直接读取。"),13.,MUTED)).child(label(tr("修改权限不会撤回已签发的快照，请在服务端单独撤销。"),13.,ALERT));
            if k.get()!=original_kind || !(k.get().credentials()||k.get()==Kind::Note){return panel.child(label(tr("此类别不支持自动化，或需先保存类别更改。"),13.,MUTED))}
            let mut keys=Vec::new();
            if k.get().credentials(){keys.extend(["username".to_string(),"password".to_string()]);}
            let rows=fields.get();let originals=initial_names.get_untracked();
            for (i,f) in &rows{if originals.get(*i)==Some(&f.name) && !f.name.trim().is_empty() && rows.iter().filter(|(_,v)|v.name==f.name).count()==1{keys.push(format!("custom/{}",f.name))}}
            if keys.is_empty()||rows.len()>keys.iter().filter(|s|s.starts_with("custom/")).count(){panel=panel.child(label(tr("新增或改名的自定义字段请先保存，再重新编辑并授权。"),13.,MUTED));}
            let policy=access.get();
            for key in keys {let current=policy.get(&key).copied().unwrap_or_default();let mut choices=row().flex_wrap();
                for choice in [Access::Private,Access::Local,Access::Shareable,Access::ProxyOnly]{let key=key.clone();choices=choices.child(action(choice.label(),choice==current,move||access.update(|rules|{if choice==Access::Private{rules.remove(&key);}else{rules.insert(key.clone(),choice);}})));}
                panel=panel.child(label(key,14.,INK)).child(choices);
            }panel
        })))
        .child(field_row("标签", field("例如：工作, 个人", tags, false)))
        .child(named(
            "备注",
            field("写下需要保管的内容", notes, false)
                .multiline(true)
                .h(px(86.)),
        ))
        .child(label(move || warning.get(), 13., ALERT));
    view()
        .flex_1()
        .bg(PAPER)
        .child(
            view()
                .bg(CARD)
                .border_b_1()
                .border_color(LINE)
                .px_6()
                .py_3()
                .child(header),
        )
        .child(
            scroll()
                .flex_1()
                .child(view().items_center().p_5().child(form)),
        )
}
fn field_row(title: &'static str, input: Input) -> View {
    row()
        .child(label(title, 13., MUTED).w(px(if english() { 112. } else { 70. })))
        .child(input.flex_1())
}
fn custom_fields(st: Store, fields: Signal<Vec<(usize, CustomField)>>) -> View {
    let seq = signal(fields.with_untracked(Vec::len));
    let rows = each(
        move || fields.get(),
        |r| r.0,
        move |item, _| {
            let id = item.get_untracked().0;
            let control = move |secret: bool| {
                bound_field(
                    if secret {
                        "字段内容"
                    } else {
                        "字段名称"
                    },
                    secret,
                    move || {
                        item.with(|(_, f)| {
                            if secret {
                                f.value.clone()
                            } else {
                                f.name.clone()
                            }
                        })
                    },
                    move |text| {
                        fields.update(|rows| {
                            if let Some((_, f)) = rows.iter_mut().find(|(i, _)| *i == id) {
                                if secret {
                                    f.value = text.into();
                                } else {
                                    f.name = text.into();
                                }
                            }
                        })
                    },
                )
                .flex_1()
            };
            row()
                .child(control(false))
                .child(control(true))
                .child(action("移除字段", false, move || {
                    fields.update(|v| v.retain(|(i, _)| *i != id))
                }))
        },
    );
    view()
        .gap_2()
        .child(
            row()
                .justify_between()
                .child(label("自定义保密字段", 12., MUTED))
                .child(action("添加字段", false, move || {
                    if fields.with_untracked(Vec::len) >= 64 {
                        st.say("最多 64 个自定义字段。");
                        return;
                    }
                    let id = seq.get_untracked().max(
                        fields.with_untracked(|v| v.iter().map(|(i, _)| i + 1).max().unwrap_or(0)),
                    );
                    seq.set(id + 1);
                    fields.update(|v| v.push((id, CustomField::default())));
                })),
        )
        .child(rows)
}
fn generator(st: Store, pass: Signal<String>) -> View {
    let shown = signal(false);
    let len = signal(24usize);
    let symbols = signal(true);
    let tools = move || {
        row()
            .child(action(
                move || {
                    if english() {
                        format!("Length: {}", len.get())
                    } else {
                        format!("长度：{} 位", len.get())
                    }
                },
                false,
                move || {
                    len.set(match len.get_untracked() {
                        16 => 24,
                        24 => 32,
                        _ => 16,
                    })
                },
            ))
            .child(action(
                move || {
                    tr(if symbols.get() {
                        "符号：开"
                    } else {
                        "符号：关"
                    })
                },
                false,
                move || symbols.set(!symbols.get_untracked()),
            ))
            .child(action("生成并填入", true, move || {
                pass.set(generate(len.get_untracked(), symbols.get_untracked()));
                st.say("已生成密码，保存后生效。");
            }))
    };
    view()
        .gap_2()
        .child(row().child(action("密码生成器", false, move || {
            shown.set(!shown.get_untracked())
        })))
        .child(when(
            move || shown.get(),
            move || {
                card()
                    .child(label("生成后替换当前草稿中的密码。", 13., MUTED))
                    .child(tools())
            },
        ))
}
