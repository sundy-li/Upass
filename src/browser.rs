use crate::{
    model::{Entry, Kind, website},
    state::{Filter, Inspector, Page, Store},
    ui::*,
};
use chrono::{Local, TimeZone, Utc};
use nsh_core::prelude::*;
use std::time::Duration;

pub fn browse(st: Store) -> impl IntoElement {
    let mode = st.inspector;
    mode.set(Inspector::Detail);
    const MOBILE: bool = cfg!(any(target_os = "ios", target_os = "android"));
    // On a phone only one of the three desktop panes occupies the viewport.
    let pane = signal(1u8); // filters, list, detail
    if MOBILE {
        effect(move || {
            if mode.get() != Inspector::Detail {
                pane.set(2);
            }
        });
    }
    provide_context(mode);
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
    crate::entry_menu::shortcuts(st, mode, move || current.get_untracked());
    let search = element_ref();
    on_key("mod+f", move |_| search.focus());
    #[cfg(not(target_os = "macos"))]
    on_key("mod+n", move |_| new_entry());
    let open_settings = move || {
        navigate(mode, move || {
            st.say("");
            st.page.set(Page::Settings)
        })
    };
    on_key("mod+,", move |_| open_settings());
    let demo = st.read(|s| s.is_demo());
    let open_exchange = move || {
        navigate(mode, move || {
            st.say("");
            st.page.set(Page::Import);
        })
    };
    const DESKTOP: bool = cfg!(target_os = "macos");
    const INDEX_W: f32 = if DESKTOP { 272. } else { 245. };
    let scope_name = move || match st.filter.get() {
        Filter::Tag(name) => name,
        f => tr(f.label()).to_owned(),
    };
    let list_ref = element_ref();
    let position = computed(move || {
        current
            .get()
            .and_then(|id| ids.with(|v| v.iter().position(|&i| i == id)))
    });
    let step = move |delta: isize| {
        if mode.get_untracked() != Inspector::Detail {
            return;
        }
        let Some(i) = position
            .get_untracked()
            .and_then(|p| p.checked_add_signed(delta))
        else {
            return;
        };
        if let Some(id) = ids.with_untracked(|v| v.get(i).copied()) {
            st.selected.set(Some(id));
            st.say("");
            list_ref.scroll_to_index(i as u32, percentage(0.5), px(0.), false);
        }
    };
    #[cfg(not(target_os = "android"))]
    let toolbar = row()
        .h(px(54.))
        .flex_none()
        .bg(CARD)
        .border_b_1()
        .border_color(LINE)
        .pr_3()
        .when(DESKTOP, |v| {
            v.child(
                row()
                    .flex_1()
                    .px_3()
                    .child(mark(17.))
                    .child(
                        label(
                            if demo {
                                tr("演示库").to_owned()
                            } else {
                                crate::library::display_name(&st.vault_name.get_untracked())
                                    .to_owned()
                            },
                            13.,
                            MUTED,
                        )
                        .number_of_lines(1),
                    )
                    .child(label("/", 13., MUTED))
                    .child(title(scope_name, 14.).number_of_lines(1)),
            )
        })
        .when(!DESKTOP, |v| {
            v.child(
                row()
                    .when(!MOBILE, |v| v.w(px(INDEX_W)))
                    .when(MOBILE, |v| v.flex_1())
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
        })
        .child(icon_action("新建条目", "plus", false, false, new_entry))
        .child(dynamic(move || {
            let id = current.get();
            let disabled = mode.get() != Inspector::Detail
                || id.is_none()
                || matches!(st.filter.get(), Filter::Trash | Filter::Archive);
            icon_action("编辑", "edit", false, disabled, move || {
                if !disabled && let Some(id) = id {
                    st.say("");
                    mode.set(Inspector::Edit(Some(id)));
                }
            })
        }))
        .when(!DESKTOP, |v| v.child(view().flex_1()))
        .child(icon_action(
            if demo { "退出演示" } else { "立即锁定" },
            "lock",
            false,
            false,
            move || st.lock(),
        ))
        .when(!demo && !cfg!(target_os = "macos"), |v| {
            v.child(icon_action(
                "导入 / 导出",
                "exchange",
                false,
                false,
                open_exchange,
            ))
        })
        .child(icon_action(
            "保管库设置",
            "settings",
            false,
            false,
            open_settings,
        ));
    let vault = if demo {
        tr("演示库").to_owned()
    } else {
        crate::library::display_name(&st.vault_name.get_untracked()).to_owned()
    };
    let rail = view()
        .w(px(180.))
        .h_full()
        .flex_none()
        .bg(sidebar_tint(0.25))
        .border_r_1()
        .border_color(LINE)
        .child(
            row()
                .h(px(36.))
                .px_3()
                .when(!DESKTOP, |v| v.child(mark(18.)))
                .child(
                    label(
                        if DESKTOP {
                            tr("保管库视图").to_owned()
                        } else {
                            vault
                        },
                        12.,
                        MUTED,
                    )
                    .number_of_lines(1)
                    .flex_1(),
                ),
        );
    let pick_filter = move |f: Filter| {
        navigate(mode, move || {
            mode.set(Inspector::Detail);
            st.pick(f);
            pane.set(1);
        })
    };
    let filter_row = move |f: Filter| {
        let icon = match f {
            Filter::All => "all",
            Filter::Star => "star",
            Filter::Recent => "recent",
            Filter::Automation => "terminal",
            Filter::Type(k) => kind_icon(k),
            Filter::Risk => "audit",
            Filter::Archive => "archive",
            Filter::Trash => "trash",
            Filter::Tag(_) => "tag",
        };
        let dest = f.clone();
        let key = f.clone();
        let selected = computed(move || st.filter.get() == key);
        let kind = if let Filter::Type(k) = f {
            Some(k)
        } else {
            None
        };
        nav(
            f.label(),
            icon,
            false,
            move || {
                kind.filter(|_| selected.get()).map(|k| {
                    st.rev.get();
                    st.read(|s| {
                        s.data
                            .entries
                            .iter()
                            .filter(|e| e.kind == k && e.active())
                            .count()
                    })
                })
            },
            move || selected.get(),
            move || pick_filter(dest.clone()),
        )
    };
    let mut sections = view()
        .pb_2()
        .child(filter_row(Filter::All))
        .child(filter_row(Filter::Star))
        .child(filter_row(Filter::Recent))
        .child(filter_row(Filter::Automation))
        .child(sidebar_heading("分类"));
    for kind in Kind::OFFERED {
        sections = sections.child(filter_row(Filter::Type(kind)));
    }
    let tags = dynamic(move || {
        st.rev.get();
        let counts = st.read(|s| s.data.tag_counts());
        if counts.is_empty() {
            return view().pl(px(22.)).child(label("暂无标签", 12., MUTED));
        }
        let mut rows = view();
        for (name, n) in counts {
            let dest = Filter::Tag(name.clone());
            let key = dest.clone();
            let selected = computed(move || st.filter.get() == key);
            let tag = name.clone();
            rows = rows.child(
                view()
                    .on_context_menu(move |e: &ContextMenuEvent| {
                        crate::transfer::tag_menu(st, mode, &tag, e)
                    })
                    .child(nav(
                        &name,
                        "tag",
                        true,
                        move || Some(n),
                        move || selected.get(),
                        move || pick_filter(dest.clone()),
                    )),
            );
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
        .child(sidebar_heading("标签").child(icon_action("新建标签", "plus", true, false, add_tag)))
        .child(tags)
        .child(sidebar_heading("审计"))
        .child(filter_row(Filter::Risk))
        .child(sidebar_heading("其他"))
        .child(filter_row(Filter::Archive))
        .child(filter_row(Filter::Trash));
    let rail = rail.child(scroll().flex_1().child(sections));
    let rail = if demo {
        rail
    } else {
        rail.child(action(
            move || {
                if st.sync_work.get() {
                    return tr("Syncing…").to_owned();
                }
                let status = st.sync_status.get();
                tr(if status.is_empty() {
                    "保管库同步"
                } else {
                    &status
                })
                .to_owned()
            },
            false,
            move || {
                navigate(mode, move || {
                    #[cfg(target_os = "macos")]
                    st.page.set(Page::Tool(crate::file_menu::Tool::Sync));
                    #[cfg(not(target_os = "macos"))]
                    st.page.set(Page::Settings);
                })
            },
        ))
    };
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
                    st.read(|s| {
                        s.data
                            .get(i)
                            .map(|e| (e.title.clone(), e.kind, e.favorite, e.subtitle()))
                    })
                })
            });
            view()
                .on_context_menu(move |event: &ContextMenuEvent| {
                    if let Some(target) = id.get_untracked() {
                        crate::entry_menu::show(st, mode, target, event);
                    }
                })
                .child(item_button(
                    move || current.get() == id.get(),
                    move || {
                        let dest = id.get_untracked();
                        navigate(mode, move || {
                            st.selected.set(dest);
                            if let Some(id) = dest {
                                st.used(id);
                            }
                            pane.set(2);
                            mode.set(Inspector::Detail);
                            st.say("");
                        });
                    },
                    row()
                        .child(dynamic(move || {
                            badge(
                                meta.get().map(|x| x.1).unwrap_or_default(),
                                if DESKTOP { 29. } else { 34. },
                            )
                        }))
                        .child(
                            view()
                                .flex_1()
                                .gap_1()
                                .child(
                                    label(
                                        move || meta.get().map(|x| x.0).unwrap_or_default(),
                                        if DESKTOP { 14. } else { 16. },
                                        INK,
                                    )
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .number_of_lines(1),
                                )
                                .child(
                                    label(
                                        move || meta.get().map(|x| x.3).unwrap_or_default(),
                                        13.,
                                        MUTED,
                                    )
                                    .number_of_lines(1),
                                ),
                        )
                        .child(when(
                            move || meta.get().is_some_and(|x| x.2),
                            move || glyph("star-on", 13., false),
                        )),
                ))
        },
    )
    .element_ref(&list_ref)
    .keys(move || ids.get())
    .estimated_item_size(px(if DESKTOP { 50. } else { 64. }))
    .flex_1();
    let index = view()
        .test_id("entry-list")
        .w(px(INDEX_W))
        .bg(CARD)
        .border_r_1()
        .border_color(LINE)
        .p_3()
        .gap_2()
        .child(
            row()
                .justify_between()
                .child(title(scope_name, 21.).flex_1().number_of_lines(1))
                .child(label(
                    move || format!("{:02}", ids.with(|v| v.len())),
                    15.,
                    MUTED,
                )),
        )
        .when(DESKTOP || cfg!(target_os = "android"), |v| {
            v.child(
                row()
                    .gap_1()
                    .child(
                        field("搜索名称、账号、标签", st.query, false)
                            .placeholder(tr("搜索当前列表"))
                            .h(px(if DESKTOP { 32. } else { 48. }))
                            .flex_1()
                            .element_ref(&search),
                    )
                    .child(when(
                        move || !st.query.get().is_empty(),
                        move || {
                            icon_action("清除搜索", "close", false, false, move || {
                                st.query.set(String::new())
                            })
                        },
                    )),
            )
            .child(when(
                move || !DESKTOP && ids.with(Vec::is_empty),
                move || {
                    view()
                        .gap_2()
                        .p_3()
                        .child(title(
                            move || {
                                tr(if st.query.get().is_empty() {
                                    "暂无条目"
                                } else {
                                    "没有匹配的条目"
                                })
                                .to_owned()
                            },
                            17.,
                        ))
                        .child(label(
                            move || {
                                tr(if st.query.get().is_empty() {
                                    "切换分类或添加条目。"
                                } else {
                                    "试试名称、标签或用户名中的其他关键词。"
                                })
                                .to_owned()
                            },
                            14.,
                            MUTED,
                        ))
                },
            ))
        })
        .child(when(
            move || st.filter.get() == Filter::Risk,
            move || {
                dynamic(move || {
                    let mut bar = row().flex_wrap();
                    for (code, name) in [(0, "全部"), (1, "重复"), (2, "弱密码"), (3, "缺失")]
                    {
                        bar = bar.child(action(name, st.audit.get() == code, move || {
                            st.audit.set(code)
                        }));
                    }
                    bar
                })
            },
        ))
        .child(list);
    let inspector = dynamic(move || {
        match mode.get() {
            Inspector::ManageTag(op) => {
                return crate::transfer::tag_panel(st, mode, op).into_element();
            }
            Inspector::Share(id) => {
                return crate::transfer::share_panel(st, mode, id).into_element();
            }
            Inspector::NewTag => return tag_editor(st, mode).into_element(),
            Inspector::AddTags(id) => {
                return crate::entry_menu::tags_panel(st, mode, id).into_element();
            }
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
                        Filter::Archive => ("没有归档的条目", "右键条目并选择「归档」。"),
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
    #[cfg(target_os = "android")]
    {
        // The parent already excludes system bars and cutouts. Keep all panes mounted:
        // rotating a device or resizing a split window must not discard an open draft.
        let columns = signal(1u8);
        let show_menu = signal(false);
        let back = move || {
            navigate(mode, move || {
                mode.set(Inspector::Detail);
                pane.set(1);
                st.say("");
            })
        };
        let can_back = move || {
            mode.get() != Inspector::Detail
                || (columns.get() < 3 && pane.get() == 0)
                || (columns.get() == 1 && pane.get() == 2)
        };
        on_back_press(move || {
            if show_menu.get_untracked() {
                show_menu.set(false);
                return true;
            }
            if can_back() {
                back();
                true
            } else {
                false
            }
        });
        let toolbar = row()
            .h(px(60.))
            .flex_none()
            .px_3()
            .bg(PAPER)
            .child(dynamic(move || {
                if can_back() {
                    icon_action("返回条目", "back", false, false, back).into_element()
                } else {
                    mark(28.).into_element()
                }
            }))
            .child(
                title(
                    move || {
                        if demo {
                            tr("演示库").to_owned()
                        } else {
                            crate::library::display_name(&st.vault_name.get()).to_owned()
                        }
                    },
                    19.,
                )
                .flex_1()
                .number_of_lines(1),
            )
            .child(dynamic(move || {
                let id = current.get();
                if mode.get() != Inspector::Detail {
                    return view().into_element();
                }
                if columns.get() == 1 && pane.get() == 2 {
                    return icon_action(
                        "编辑条目",
                        "edit",
                        false,
                        id.is_none() || matches!(st.filter.get(), Filter::Trash | Filter::Archive),
                        move || {
                            if let Some(i) = id {
                                st.say("");
                                mode.set(Inspector::Edit(Some(i)));
                            }
                        },
                    )
                    .into_element();
                }
                icon_action("新建条目", "plus", false, false, new_entry).into_element()
            }))
            .when(!demo, |v| {
                v.child(icon_action("菜单", "more", false, false, move || {
                    show_menu.update(|v| *v = !*v)
                }))
            })
            .child(when(
                move || columns.get() == 3,
                move || icon_action("保管库设置", "settings", false, false, open_settings),
            ))
            .child(icon_action(
                if demo { "退出演示" } else { "立即锁定" },
                "lock",
                false,
                false,
                move || st.lock(),
            ));
        let mut tabs = row()
            .gap_1()
            .px_2()
            .bg(CARD)
            .border_t_1()
            .border_color(LINE)
            .flex_none();
        for (n, name, icon) in [
            (0, "全部", "all"),
            (1, "收藏夹", "star"),
            (2, "分类", "tag"),
            (3, "保管库设置", "settings"),
        ] {
            let selected = move || match n {
                0 => pane.get() != 0 && st.filter.get() == Filter::All,
                1 => pane.get() != 0 && st.filter.get() == Filter::Star,
                2 => pane.get() == 0 || !matches!(st.filter.get(), Filter::All | Filter::Star),
                _ => false,
            };
            tabs = tabs.child(
                nsh_base::button()
                    .h(px(54.))
                    .flex_1()
                    .justify_center()
                    .items_center()
                    .gap_1()
                    .selected(Prop::bind(selected))
                    .accessibility_label(tr(name))
                    .style_when(selected, |s| s.bg(WASH).rounded(px(10.)))
                    .on_press(move || match n {
                        0 => pick_filter(Filter::All),
                        1 => pick_filter(Filter::Star),
                        2 => navigate(mode, move || {
                            mode.set(Inspector::Detail);
                            pane.set(0);
                        }),
                        _ => open_settings(),
                    })
                    .child(glyph(icon, 17., false))
                    .child(label(name, 12., INK)),
            );
        }
        let single = move || columns.get() == 1;
        view()
            .flex_1()
            .on_layout(move |b: &Bounds<Points>| {
                let w = b.size.width.0;
                let next = if w >= 900. {
                    3
                } else if w >= 640. {
                    2
                } else {
                    1
                };
                if next != columns.get_untracked() {
                    columns.set(next);
                }
            })
            .child(toolbar)
            .child(when(
                move || show_menu.get(),
                move || {
                    row()
                        .bg(CARD)
                        .px_3()
                        .py_2()
                        .child(action("导入 / 导出", false, move || {
                            show_menu.set(false);
                            open_exchange();
                        }))
                        .child(action("保管库设置", false, move || {
                            show_menu.set(false);
                            open_settings();
                        }))
                },
            ))
            .child(
                view()
                    .flex_row()
                    .flex_1()
                    .child(
                        rail.style_when(single, |s| s.w_full()).style_when(
                            move || columns.get() < 3 && pane.get() != 0,
                            |s| s.hidden(),
                        ),
                    )
                    .child(
                        index
                            .flex_none()
                            .style_when(single, |s| s.w_full())
                            .style_when(
                                move || match columns.get() {
                                    1 => pane.get() != 1,
                                    2 => pane.get() == 0,
                                    _ => false,
                                },
                                |s| s.hidden(),
                            ),
                    )
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.))
                            .bg(PAPER)
                            .style_when(move || single() && pane.get() != 2, |s| s.hidden())
                            .child(when(
                                move || {
                                    columns.get() >= 2
                                        && mode.get() == Inspector::Detail
                                        && current.get().is_some()
                                        && !matches!(
                                            st.filter.get(),
                                            Filter::Trash | Filter::Archive
                                        )
                                },
                                move || {
                                    row().justify_end().px_3().child(icon_action(
                                        "编辑条目",
                                        "edit",
                                        false,
                                        false,
                                        move || {
                                            if let Some(id) = current.get_untracked() {
                                                st.say("");
                                                mode.set(Inspector::Edit(Some(id)));
                                            }
                                        },
                                    ))
                                },
                            ))
                            .child(inspector),
                    ),
            )
            .child(tabs.style_when(
                move || {
                    columns.get() == 3
                        || mode.get() != Inspector::Detail
                        || (single() && pane.get() == 2)
                },
                |s| s.hidden(),
            ))
    }
    #[cfg(not(target_os = "android"))]
    {
        if MOBILE {
            let mut tabs = row();
            for (n, name) in [(0, "分类"), (1, "条目"), (2, "详情")] {
                tabs = tabs.child(action(name, false, move || {
                    if pane.get_untracked() != n {
                        navigate(mode, move || {
                            mode.set(Inspector::Detail);
                            pane.set(n);
                        });
                    }
                }));
            }
            return view()
                .flex_1()
                .child(toolbar)
                .child(tabs)
                .child(
                    rail.w_full()
                        .flex_1()
                        .style_when(move || pane.get() != 0, |s| s.hidden()),
                )
                .child(
                    index
                        .w_full()
                        .flex_1()
                        .style_when(move || pane.get() != 1, |s| s.hidden()),
                )
                .child(
                    view()
                        .flex_1()
                        .style_when(move || pane.get() != 2, |s| s.hidden())
                        .child(inspector),
                );
        }
        view().flex_1().flex_row().child(rail).child(
            view().flex_1().child(toolbar).child(
                view().flex_row().flex_1().child(index).child(
                    view()
                        .flex_1()
                        .min_w(px(0.))
                        .bg(PAPER)
                        .when(DESKTOP, |v| {
                            v.child(dynamic(move || {
                                let pos = position.get();
                                let n = ids.with(Vec::len);
                                let editing = mode.get() != Inspector::Detail;
                                if !editing {
                                    // AppKit retains arrow keys in text fields. In the index,
                                    // both buttons and arrow keys traverse the same visible IDs.
                                    on_key("up", move |_| step(-1));
                                    on_key("down", move |_| step(1));
                                }
                                row()
                                    .px_3()
                                    .h(px(40.))
                                    .bg(CARD)
                                    .border_b_1()
                                    .border_color(LINE)
                                    .child(over("条目详情").flex_1())
                                    .child(label(
                                        format!("{} / {n}", pos.map_or(0, |p| p + 1)),
                                        12.,
                                        MUTED,
                                    ))
                                    .child(icon_action(
                                        "上一条",
                                        "previous",
                                        false,
                                        editing || pos.unwrap_or(0) == 0,
                                        move || step(-1),
                                    ))
                                    .child(icon_action(
                                        "下一条",
                                        "next",
                                        false,
                                        editing || pos.is_none_or(|p| p + 1 >= n),
                                        move || step(1),
                                    ))
                            }))
                        })
                        .child(inspector),
                ),
            ),
        )
    }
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
pub(crate) fn navigate(mode: Signal<Inspector>, next: impl FnOnce() + 'static) {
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
/// All field types share the same label, value and trailing copy columns.
fn detail_field(
    name: &str,
    value: impl IntoElement,
    accessories: View,
    copy: impl Fn() + 'static,
) -> View {
    let copy_name = if english() {
        format!("Copy {name}")
    } else {
        format!("复制{name}")
    };
    if cfg!(target_os = "android") {
        return row()
            .py_2()
            .border_b_1()
            .border_color(LINE)
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_1()
                    .child(label(name.to_owned(), 13., MUTED))
                    .child(value),
            )
            .child(
                accessories
                    .flex_none()
                    .child(named_icon_action(copy_name, "copy", false, false, copy)),
            );
    }
    row()
        .gap_3()
        .min_h(px(48.))
        .py_2()
        .child(
            label(name.to_owned(), 14., MUTED)
                .w(px(if english() { 88. } else { 76. }))
                .flex_none()
                .text_right(),
        )
        .child(view().flex_1().min_w(px(0.)).child(value))
        .child(
            accessories
                .flex_none()
                .child(named_icon_action(copy_name, "copy", false, false, copy)),
        )
}
fn protected_value(shown: Signal<bool>, value: String) -> impl IntoElement {
    label(
        move || {
            if shown.get() {
                value.clone()
            } else {
                "•••• ••••".into()
            }
        },
        15.,
        INK,
    )
}
fn detail(st: Store, e: Entry) -> impl IntoElement {
    let id = e.id;
    let kind = e.kind;
    let reveal = signal(false);
    let purge = signal(false);
    let show_notes = signal(false);
    let mut actions = row();
    if e.archived && !e.trashed {
        actions = actions.child(action("取消归档", true, move || {
            st.mutate(|r| {
                let e = r
                    .entries
                    .iter_mut()
                    .find(|e| e.id == id)
                    .ok_or("找不到条目。")?;
                e.archived = false;
                Ok(())
            });
        }));
    } else if !e.trashed {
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
    if !e.active() {
        content = content.child(label(
            if e.trashed {
                "回收站 · 请先恢复再使用"
            } else {
                "已归档 · 请先恢复再使用"
            },
            14.,
            ALERT,
        ));
        for (name, value) in [
            (kind.account(), e.account.as_str()),
            (kind.extra(), e.extra.as_str()),
            ("标签", e.tags.as_str()),
        ] {
            if !value.is_empty() {
                content = content.child(row().child(label(name, 13., MUTED)).child(label(
                    value.to_owned(),
                    14.,
                    INK,
                )));
            }
        }
        if !e.secret.is_empty() {
            content = content.child(row().child(label(kind.secret(), 13., MUTED)).child(label(
                "••••••",
                14.,
                INK,
            )));
        }
        for f in &e.custom {
            content = content.child(row().child(label(f.name.clone(), 13., MUTED)).child(label(
                "••••••",
                14.,
                INK,
            )));
        }
    } else {
        let mut rows = Vec::new();
        if kind != Kind::Note {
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
                if matches!(kind, Kind::Login | Kind::Email)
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
                let display = if private {
                    protected_value(reveal, val).into_element()
                } else {
                    label(val, 15., INK).into_element()
                };
                rows.push(detail_field(tr(name), display, buttons, move || {
                    st.copy(&val2)
                }));
            }
        }
        if let Ok(otp) = crate::otp::Otp::parse(&e.otp) {
            let period = otp.period;
            let seed = std::rc::Rc::new(otp);
            let now = signal(Utc::now().timestamp() as u64);
            set_interval(Duration::from_secs(1), move || {
                now.set(Utc::now().timestamp() as u64)
            });
            let seed2 = seed.clone();
            let code = view()
                .gap_1()
                .child(
                    label(move || seed.code(now.get()), 21., GREEN)
                        .letter_spacing(px(2.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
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
                ));
            rows.push(detail_field(
                if english() {
                    "one-time code"
                } else {
                    "验证码"
                },
                code,
                row(),
                move || st.copy(&seed2.code(Utc::now().timestamp() as u64)),
            ));
        }
        for custom in &e.custom {
            let shown = signal(false);
            let copy = custom.value.clone();
            rows.push(detail_field(
                &custom.name,
                protected_value(shown, custom.value.clone()),
                row().child(reveal_action(shown, "查看字段", "收起字段")),
                move || st.copy(&copy),
            ));
        }
        if !e.notes.is_empty() {
            let copy = e.notes.clone();
            rows.push(detail_field(
                tr("备注"),
                protected_value(show_notes, e.notes.clone()),
                row().child(reveal_action(show_notes, "查看备注", "收起备注")),
                move || st.copy(&copy),
            ));
        }
        if !e.tags.is_empty() {
            let copy = e.tags.clone();
            rows.push(detail_field(
                tr("标签"),
                label(e.tags.clone(), 14., GREEN),
                row(),
                move || st.copy(&copy),
            ));
        }
        if !rows.is_empty() {
            let mut sheet = view()
                .bg(CARD)
                .border_1()
                .border_color(LINE)
                .rounded(px(12.))
                .px_3();
            for (i, field) in rows.into_iter().enumerate() {
                if i > 0 {
                    sheet = sheet.child(view().h(px(1.)).bg(LINE));
                }
                sheet = sheet.child(field);
            }
            content = content.child(sheet);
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
        #[cfg(target_os = "macos")]
        if kind == Kind::SshKey {
            content = content.child(crate::ssh::agent_tools(st, &e));
        }
        if kind == Kind::Server {
            content = content.child(crate::ssh::connection_details(st, &e.extra, &e.account));
        }
        content = content.child(crate::transfer::entry_tools(st, &e));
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
    } else if e.active() {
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
