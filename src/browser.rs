use crate::{
    model::{Entry, Kind, website},
    state::{Filter, Inspector, Page, Store},
    ui::*,
};
use chrono::{Local, TimeZone, Utc};
use nsh_core::prelude::*;
use std::time::Duration;

pub fn browse(st: Store) -> impl IntoElement {
    let mode = signal(Inspector::Detail);
    let new_entry = move || {
        if mode.get_untracked() == Inspector::Edit(None) {
            return;
        }
        navigate(mode, move || {
            st.say("");
            mode.set(Inspector::Edit(None));
        });
    };
    let ids = computed(move || st.visible());
    let current = computed(move || {
        let sel = st.selected.get();
        ids.with(|v| sel.filter(|i| v.contains(i)).or_else(|| v.first().copied()))
    });
    let search = element_ref();
    on_key("mod+f", move |_| search.focus());
    on_key("mod+n", move |_| new_entry());
    let open_settings = move || {
        navigate(mode, move || {
            st.say("");
            st.page.set(Page::Settings)
        })
    };
    on_key("mod+,", move |_| open_settings());
    let demo = st.read(|s| s.is_demo());
    const INDEX_W: f32 = 245.;
    let toolbar = row()
        .h(px(54.))
        .flex_none()
        .bg(CARD)
        .border_b_1()
        .border_color(LINE)
        .pr_3()
        .child(
            row()
                .w(px(INDEX_W))
                .px_3()
                .child(
                    field("搜索名称、账号、标签", st.query, false)
                        .placeholder(if english() { "Search" } else { "搜索" })
                        .h(px(32.))
                        .pl(px(32.))
                        .flex_1()
                        .element_ref(&search),
                )
                .child(
                    view()
                        .absolute()
                        .left(px(21.))
                        .top(px(8.))
                        .pointer_events(PointerEvents::None)
                        .accessibility_elements_hidden(true)
                        .child(glyph("search", 16., false)),
                ),
        )
        .child(icon_action("新建条目", "plus", false, false, new_entry))
        .child(dynamic(move || {
            let id = current.get();
            let disabled =
                mode.get() != Inspector::Detail || id.is_none() || st.filter.get() == Filter::Trash;
            icon_action("编辑", "edit", false, disabled, move || {
                if !disabled && let Some(id) = id {
                    st.say("");
                    mode.set(Inspector::Edit(Some(id)));
                }
            })
        }))
        .child(view().flex_1())
        .child(icon_action(
            if demo { "退出演示" } else { "立即锁定" },
            "lock",
            false,
            false,
            move || st.lock(),
        ))
        .child(icon_action(
            "保管库设置",
            "settings",
            false,
            false,
            open_settings,
        ));
    let mut rail = view()
        .w(px(175.))
        .h_full()
        .bg(RAIL)
        .px_3()
        .py_4()
        .gap_1()
        .child(
            row()
                .px_2()
                .child(mark(30.))
                .child(label("Upass", 22., CREAM).font_weight(FontWeight::BOLD)),
        )
        .child(
            label(
                if demo {
                    tr("   DEMO  /  演示库").into()
                } else {
                    format!(
                        "   {}  /  {}",
                        if english() { "LOCAL" } else { "本机" },
                        st.vault_name.get_untracked()
                    )
                },
                11.,
                BRASS,
            )
            .my_3()
            .number_of_lines(1)
            .letter_spacing(px(0.5)),
        );
    let mut sections = view().gap_1();
    let pick_filter = move |f: Filter| {
        navigate(mode, move || {
            mode.set(Inspector::Detail);
            st.pick(f);
        })
    };
    for f in [
        Filter::All,
        Filter::Star,
        Filter::Type(Kind::Login),
        Filter::Type(Kind::Card),
        Filter::Type(Kind::Note),
        Filter::Risk,
        Filter::Trash,
    ] {
        if f == Filter::Type(Kind::Login) || f == Filter::Risk {
            sections = sections.child(view().h(px(1.)).bg(RAIL_SEL).my_2());
        }
        let icon = match f {
            Filter::All => "all",
            Filter::Star => "star",
            Filter::Type(k) => kind_icon(k),
            Filter::Risk => "audit",
            Filter::Trash => "trash",
            Filter::Tag(_) => "tag",
        };
        let selected = f.clone();
        let dest = f.clone();
        sections = sections.child(nav(
            f.label(),
            icon,
            None,
            move || st.filter.get() == selected,
            move || pick_filter(dest.clone()),
        ));
    }
    let tags = dynamic(move || {
        st.rev.get();
        let counts = st.read(|s| s.data.tag_counts());
        if counts.is_empty() {
            return view().px_2().child(label("暂无标签", 12., MINT));
        }
        let mut rows = view().gap_1();
        for (name, n) in counts {
            let dest = Filter::Tag(name.clone());
            let selected = dest.clone();
            rows = rows.child(nav(
                &name,
                "tag",
                Some(n),
                move || st.filter.get() == selected,
                move || pick_filter(dest.clone()),
            ));
        }
        rows
    });
    let add_tag = move || {
        if mode.get_untracked() != Inspector::NewTag {
            navigate(mode, move || {
                st.say("");
                mode.set(Inspector::NewTag);
            });
        }
    };
    sections = sections
        .child(view().h(px(1.)).bg(RAIL_SEL).my_2())
        .child(
            row()
                .justify_between()
                .px_1()
                .child(label("标签", 13., MINT))
                .child(icon_action("新建标签", "plus", true, false, add_tag)),
        )
        .child(tags);
    rail = rail.child(scroll().flex_1().child(sections));
    let list = virtual_list(
        move || ids.with(|v| v.len()),
        move |at: Position| {
            let id = computed(move || {
                let i = at.index();
                ids.with(|v| v.get(i).copied())
            });
            let meta = computed(move || {
                st.rev.get();
                id.get().and_then(|i| {
                    st.read(|s| s.data.get(i).map(|e| (e.title.clone(), e.kind, e.favorite)))
                })
            });
            item_button(
                move || current.get() == id.get(),
                move || {
                    let dest = id.get_untracked();
                    navigate(mode, move || {
                        st.selected.set(dest);
                        mode.set(Inspector::Detail);
                        st.say("");
                    });
                },
                row()
                    .child(dynamic(move || {
                        badge(meta.get().map(|x| x.1).unwrap_or_default(), 34.)
                    }))
                    .child(
                        view()
                            .flex_1()
                            .gap_1()
                            .child(
                                label(
                                    move || meta.get().map(|x| x.0).unwrap_or_default(),
                                    14.,
                                    INK,
                                )
                                .font_weight(FontWeight::SEMIBOLD)
                                .number_of_lines(1),
                            )
                            .child(label(
                                move || {
                                    meta.get()
                                        .map(|x| {
                                            format!(
                                                "{}{}",
                                                tr(x.1.label()),
                                                if x.2 { tr("  ·  已收藏") } else { "" }
                                            )
                                        })
                                        .unwrap_or_default()
                                },
                                11.,
                                MUTED,
                            )),
                    ),
            )
        },
    )
    .keys(move || ids.get())
    .estimated_item_size(px(64.))
    .flex_1();
    let index = view()
        .w(px(INDEX_W))
        .bg(CARD)
        .border_r_1()
        .border_color(LINE)
        .p_3()
        .gap_2()
        .child(
            row()
                .justify_between()
                .child(
                    title(
                        move || match st.filter.get() {
                            Filter::Tag(name) => name,
                            f => tr(f.label()).to_owned(),
                        },
                        21.,
                    )
                    .flex_1()
                    .number_of_lines(1),
                )
                .child(label(
                    move || format!("{:02}", ids.with(|v| v.len())),
                    15.,
                    MUTED,
                )),
        )
        .child(list);
    let inspector = dynamic(move || {
        match mode.get() {
            Inspector::NewTag => return tag_editor(st, mode).into_element(),
            Inspector::Edit(id) => return crate::editor::editor(st, id, mode).into_element(),
            Inspector::Detail => {}
        }
        st.rev.get();
        match current.get().and_then(|id| st.entry(id)) {
            Some(e) => detail(st, e).into_element(),
            None => {
                let q = st.query.get();
                let f = st.filter.get();
                let (heading, copy) = if !q.is_empty() {
                    ("没有匹配的条目", "试试名称、标签或用户名中的其他关键词。")
                } else {
                    match f {
                        Filter::All => ("从第一个条目开始", "添加登录信息、银行卡或一篇安全笔记。"),
                        Filter::Risk => (
                            "没有发现密码提醒",
                            "这里会列出缺失、少于 12 位或重复使用的登录密码。",
                        ),
                        Filter::Trash => ("回收站为空", "移入回收站的条目可以在这里恢复。"),
                        Filter::Tag(_) => {
                            ("此标签还没有条目", "点「新建条目」，当前标签会自动填入。")
                        }
                        Filter::Star => {
                            ("收藏夹为空", "在条目详情中点「收藏」，就能从这里快速找到。")
                        }
                        _ => ("这个分类还没有条目", "新建条目时可以选择相应的类别。"),
                    }
                };
                view()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .p_6()
                    .child(mark(64.))
                    .child(title(heading, 23.))
                    .child(label(copy, 14., MUTED))
                    .into_element()
            }
        }
    });
    view().flex_1().flex_row().child(rail).child(
        view().flex_1().child(toolbar).child(
            view()
                .flex_row()
                .flex_1()
                .child(index)
                .child(view().flex_1().bg(PAPER).child(inspector)),
        ),
    )
}
fn reveal_action(shown: Signal<bool>, show: &'static str, hide: &'static str) -> impl IntoElement {
    dynamic(move || {
        let open = shown.get();
        icon_action(
            if open { hide } else { show },
            if open { "eye-off" } else { "eye" },
            false,
            false,
            move || shown.set(!open),
        )
    })
}
fn tag_editor(st: Store, mode: Signal<Inspector>) -> View {
    let name = signal(String::new());
    let save = move || {
        let t = name.get_untracked().trim().to_owned();
        if st.mutate(|r| r.create_tag(&t)) {
            st.pick(Filter::Tag(t));
            mode.set(Inspector::Detail);
            st.say("标签已创建。");
        }
    };
    let back = escape_action(move || {
        st.say("");
        mode.set(Inspector::Detail);
    });
    view()
        .flex_1()
        .p_5()
        .gap_4()
        .child(over("TAGS   /   标签"))
        .child(title("新建标签", 24.))
        .child(named(
            "标签名称",
            field("输入标签名称", name, false)
                .auto_focus(true)
                .on_submit(move |_: &str| save()),
        ))
        .child(
            row()
                .child(action("返回", false, back))
                .child(action("创建标签", true, save)),
        )
}
/// Navigation from either persistent column must not silently destroy a draft.
fn navigate(mode: Signal<Inspector>, next: impl FnOnce() + 'static) {
    if mode.get_untracked() == Inspector::Detail {
        next();
        return;
    }
    let answer = nsh_base::alert_dialog()
        .title(tr("放弃当前草稿？"))
        .cancel("stay", tr("继续编辑"))
        .destructive("discard", tr("放弃并切换"))
        .show();
    spawn(async move {
        if answer
            .await
            .is_ok_and(|a| a.action.as_deref() == Some("discard"))
        {
            next();
        }
    });
}
fn detail(st: Store, e: Entry) -> impl IntoElement {
    let id = e.id;
    let kind = e.kind;
    let reveal = signal(false);
    let purge = signal(false);
    let show_notes = signal(false);
    let mut actions = row();
    if !e.trashed {
        actions = actions.child(icon_action(
            if e.favorite { "取消收藏" } else { "收藏" },
            if e.favorite { "star-on" } else { "star" },
            false,
            false,
            move || {
                st.mutate(|r| {
                    let o = r
                        .entries
                        .iter_mut()
                        .find(|o| o.id == id)
                        .ok_or("找不到条目。");
                    let o = o?;
                    o.favorite = !o.favorite;
                    Ok(())
                });
            },
        ));
    } else {
        actions = actions.child(action("恢复条目", true, move || {
            if st.mutate(|r| {
                r.entries
                    .iter_mut()
                    .find(|o| o.id == id)
                    .ok_or("找不到条目。")?
                    .trashed = false;
                Ok(())
            }) {
                st.say("条目已恢复。");
            }
        }));
    }
    let mut content = view().gap_4().p_6().child(
        row()
            .gap_3()
            .child(badge(kind, 50.))
            .child(
                view()
                    .flex_1()
                    .gap_1()
                    .child(label(kind.label(), 12., MUTED))
                    .child(title(e.title.clone(), 25.).number_of_lines(2)),
            )
            .child(actions),
    );
    if kind != Kind::Note {
        let mut fields = card();
        for (name, value, private) in [
            (kind.account(), &e.account, false),
            (kind.secret(), &e.secret, true),
            (kind.extra(), &e.extra, false),
        ] {
            if value.is_empty() {
                continue;
            }
            let val = value.clone();
            let val2 = value.clone();
            let mut buttons = row();
            if kind == Kind::Login
                && name == kind.extra()
                && let Some(url) = website(value)
            {
                buttons = buttons.child(icon_action(
                    "打开网站",
                    "external",
                    false,
                    false,
                    move || {
                        let answer = open_url(url.clone());
                        spawn(async move {
                            if !answer.await {
                                st.say("系统未能打开此网站。");
                            }
                        });
                    },
                ));
            }
            if private {
                buttons = buttons.child(reveal_action(reveal, "显示", "隐藏"));
            }
            buttons = buttons.child(icon_action("复制", "copy", false, false, move || {
                st.copy(&val2)
            }));
            fields = fields.child(
                row()
                    .justify_between()
                    .child(
                        view()
                            .flex_1()
                            .gap_1()
                            .child(label(name, 12., MUTED))
                            .child(
                                label(
                                    move || {
                                        if private && !reveal.get() {
                                            "•••• •••• ••••".into()
                                        } else {
                                            val.clone()
                                        }
                                    },
                                    15.,
                                    INK,
                                )
                                .number_of_lines(3),
                            ),
                    )
                    .child(buttons),
            );
        }
        content = content.child(fields);
    }
    if let Ok(otp) = crate::otp::Otp::parse(&e.otp) {
        let period = otp.period;
        let seed = std::rc::Rc::new(otp);
        let now = signal(Utc::now().timestamp() as u64);
        set_interval(Duration::from_secs(1), move || {
            now.set(Utc::now().timestamp() as u64)
        });
        let seed2 = seed.clone();
        content = content.child(
            card()
                .child(
                    row()
                        .justify_between()
                        .child(label("动态验证码", 12., MUTED))
                        .child(label(
                            move || {
                                let s = period - now.get() % period;
                                if english() {
                                    format!("Refreshes in {s}s")
                                } else {
                                    format!("{s} 秒后刷新")
                                }
                            },
                            12.,
                            MUTED,
                        )),
                )
                .child(
                    row()
                        .justify_between()
                        .child(
                            label(move || seed.code(now.get()), 23., GREEN)
                                .letter_spacing(px(2.))
                                .font_weight(FontWeight::BOLD),
                        )
                        .child(icon_action(
                            "复制验证码",
                            "copy",
                            false,
                            false,
                            move || st.copy(&seed2.code(Utc::now().timestamp() as u64)),
                        )),
                ),
        );
    }
    if !e.custom.is_empty() {
        let mut section = card().child(label("自定义保密字段", 12., MUTED));
        for custom in &e.custom {
            let shown = signal(false);
            let v = custom.value.clone();
            let copy = v.clone();
            section = section.child(
                row()
                    .justify_between()
                    .child(
                        view()
                            .flex_1()
                            .gap_1()
                            .child(label(custom.name.clone(), 12., MUTED))
                            .child(label(
                                move || {
                                    if shown.get() {
                                        v.clone()
                                    } else {
                                        "•••• ••••".into()
                                    }
                                },
                                14.,
                                INK,
                            )),
                    )
                    .child(icon_action(
                        "复制字段",
                        "copy",
                        false,
                        false,
                        move || st.copy(&copy),
                    ))
                    .child(reveal_action(shown, "查看字段", "收起字段")),
            );
        }
        content = content.child(section);
    }
    if !e.notes.is_empty() {
        let n = e.notes.clone();
        content = content.child(
            card()
                .child(
                    row()
                        .justify_between()
                        .child(label("备注", 12., MUTED))
                        .child(reveal_action(show_notes, "查看备注", "收起备注")),
                )
                .child(label(
                    move || {
                        if show_notes.get() {
                            n.clone()
                        } else {
                            "•••• •••• ••••".into()
                        }
                    },
                    14.,
                    INK,
                )),
        );
    }
    if !e.tags.is_empty() {
        content = content.child(label(format!("{}    {}", tr("标签"), e.tags), 13., GREEN));
    }
    if let Some(r) = st.read(|s| s.data.risk(&e)) {
        content = content.child(label(
            format!(
                "{}   /   {}",
                if english() {
                    "Password warning"
                } else {
                    "密码提醒"
                },
                tr(r)
            ),
            13.,
            ALERT,
        ));
    }
    let date = Local
        .timestamp_opt(e.updated, 0)
        .single()
        .map(|d| d.format("%Y-%m-%d  %H:%M").to_string())
        .unwrap_or_default();
    content = content.child(label(
        format!(
            "{}    {date}",
            if english() { "Updated" } else { "最后编辑" }
        ),
        12.,
        MUTED,
    ));
    if e.trashed {
        content = content.child(
            when(
                move || purge.get(),
                move || {
                    card()
                        .child(label("永久删除后无法从此库恢复。", 14., ALERT))
                        .child(
                            row()
                                .child(action("确认永久删除", false, move || {
                                    if st.mutate(|r| {
                                        r.entries.retain(|o| o.id != id);
                                        Ok(())
                                    }) {
                                        st.say("条目已永久删除。");
                                    }
                                }))
                                .child(action("取消", false, move || purge.set(false))),
                        )
                },
            )
            .otherwise(move || row().child(action("永久删除", false, move || purge.set(true)))),
        );
    } else {
        content = content.child(row().child(action("移入回收站", false, move || {
            if st.mutate(|r| {
                r.entries
                    .iter_mut()
                    .find(|o| o.id == id)
                    .ok_or("找不到条目。")?
                    .trashed = true;
                Ok(())
            }) {
                st.say("已移入回收站，可随时恢复。");
            }
        })));
    }
    scroll().flex_1().child(content)
}
