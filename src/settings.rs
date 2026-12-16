use crate::{
    migration::{self, Import},
    state::{Page, Store},
    ui::*,
};
#[cfg(not(target_os = "android"))]
use nsh_core::file_dialog::{FileFilter, OpenDialog, SaveDialog};
use nsh_core::prelude::*;
use std::rc::Rc;
fn choices<T: Copy + Eq + 'static>(
    st: Store,
    name: &'static str,
    value: T,
    options: &[(&'static str, T)],
    set: fn(&mut crate::preferences::Prefs, T),
) -> View {
    let mut controls = row();
    for &(caption, v) in options {
        let active = v == value;
        let text = if active {
            format!("✓ {}", tr(caption))
        } else {
            tr(caption).to_owned()
        };
        controls = controls.child(action(text, active, move || st.set_pref(|p| set(p, v))));
    }
    row()
        .py_2()
        .justify_between()
        .child(label(name, 14., INK))
        .child(controls)
}
fn appearance(st: Store) -> View {
    use crate::preferences::{Dark, Language, Light, Mode};
    let p = st.prefs.get_untracked();
    let line = || view().h(px(1.)).bg(LINE);
    card()
        .child(title("界面设置", 19.))
        .child(label("这些设置应用于这台设备上的所有保管库。", 13., MUTED))
        .child(line())
        .child(choices(
            st,
            "外观模式",
            p.mode,
            &[
                ("跟随系统", Mode::System),
                ("浅色", Mode::Light),
                ("深色", Mode::Dark),
            ],
            |p, v| p.mode = v,
        ))
        .child(line())
        .child(dynamic(move || {
            if p.mode == Mode::Dark || (p.mode == Mode::System && dark()) {
                choices(
                    st,
                    "深色主题",
                    p.dark,
                    &[
                        ("Upass", Dark::Upass),
                        ("Dracula", Dark::Dracula),
                        ("Nord", Dark::Nord),
                    ],
                    |p, v| p.dark = v,
                )
            } else {
                choices(
                    st,
                    "浅色主题",
                    p.light,
                    &[
                        ("Upass", Light::Upass),
                        ("GitHub Light", Light::GitHub),
                        ("Solarized Light", Light::Solarized),
                    ],
                    |p, v| p.light = v,
                )
            }
        }))
        .child(line())
        .child(
            choices(
                st,
                "软件语言",
                p.language,
                &[
                    ("跟随系统", Language::System),
                    ("简体中文", Language::Chinese),
                    ("English", Language::English),
                ],
                |p, v| p.language = v,
            )
            .test_id("language-options"),
        )
}
#[cfg(not(target_os = "macos"))]
fn shortcut_settings(_: Store) -> View {
    view()
}
#[cfg(target_os = "macos")]
fn shortcut_settings(st: Store) -> View {
    use crate::hotkey::Hotkey;
    let h = st.prefs.get_untracked().hotkey;
    use crate::recorder::{Capture, Recorder};
    let invalid = signal(false);
    cleanup(move || st.recording_hotkey.set(false));
    effect(move || {
        if !st.recording_hotkey.get() {
            return;
        }
        let recorder = Recorder::new();
        set_interval(
            std::time::Duration::from_millis(40),
            move || match recorder.poll() {
                Capture::Waiting => {}
                Capture::Invalid => invalid.set(true),
                Capture::Cancel => st.recording_hotkey.set(false),
                Capture::Done(k) => {
                    st.recording_hotkey.set(false);
                    st.set_pref(|p| p.hotkey = k);
                }
            },
        );
    });
    let mut presets = row().flex_wrap();
    for k in [Hotkey::DEFAULT, Hotkey::SHIFT_CMD_SPACE, Hotkey::Off] {
        let name = k.label();
        let selected = k == h;
        presets = presets.child(action(
            if selected {
                format!("✓ {name}")
            } else {
                name
            },
            selected,
            move || {
                st.recording_hotkey.set(false);
                invalid.set(false);
                st.set_pref(|p| p.hotkey = k);
            },
        ));
    }
    card()
        .child(title("快速取用快捷键", 17.))
        .child(presets)
        .child(label(
            "录制时按住至少两个修饰键，再按字母、数字或空格。Esc 取消。",
            13.,
            MUTED,
        ))
        .child(row().child(action(
            move || {
                tr(if st.recording_hotkey.get() {
                    "取消录制"
                } else {
                    "录制快捷键"
                })
            },
            false,
            move || {
                invalid.set(false);
                st.recording_hotkey.update(|v| *v = !*v);
            },
        )))
        .child(label(
            move || {
                if st.recording_hotkey.get() {
                    tr(if invalid.get() {
                        "组合无效，请重新按键。"
                    } else {
                        "请按下新的组合键…"
                    })
                    .into()
                } else if st.hotkey_failed.get() {
                    tr("无法注册此快捷键，可能已被占用。请更换组合。").into()
                } else {
                    format!("{}：{}", tr("当前设置"), h.label())
                }
            },
            13.,
            MUTED,
        ))
}
pub fn locked_settings(st: Store) -> impl IntoElement {
    scroll().flex_1().bg(PAPER).child(
        view().items_center().p_6().child(
            view()
                .w_full()
                .max_w(px(650.))
                .gap_4()
                .child(
                    row()
                        .justify_between()
                        .child(over("PREFERENCES   /   本机"))
                        .child(action(
                            "返回",
                            false,
                            escape_action(move || {
                                st.say("");
                                st.page.set(Page::Browse)
                            }),
                        )),
                )
                .child(appearance(st))
                .child(shortcut_settings(st))
                .child(label(move || tr(&st.message.get()).to_owned(), 13., ALERT)),
        ),
    )
}
pub(crate) fn importer(st: Store) -> View {
    use migration::Policy;
    let preview = signal_with(None::<Rc<Import>>, SignalEquals::Never);
    let policy = signal(Policy::Merge);
    let overrides = signal(std::collections::HashMap::<u64, Policy>::new());
    let version = signal(0u64);
    #[cfg(target_os = "android")]
    let pick = move || {
        crate::portability::android_import(st, 1, move |bytes| {
            if let Some(result) = st.read(|s| Some(migration::parse(bytes, &s.data))) {
                match result {
                    Ok(i) => {
                        version.try_set(st.rev.get_untracked());
                        overrides.try_set(Default::default());
                        policy.try_set(Policy::Merge);
                        preview.try_set(Some(Rc::new(i)));
                        st.say("");
                    }
                    Err(m) => st.say(m),
                }
            }
        })
    };
    #[cfg(not(target_os = "android"))]
    let pick = move || {
        let epoch = st.epoch.get_untracked();
        spawn(async move {
            let paths =
                pick_paths(OpenDialog::files().filter(FileFilter::new("Enpass JSON", ["json"])))
                    .await;
            if st.epoch.get_untracked() != epoch {
                return;
            }
            match paths {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.first() {
                        match st.read(|s| Some(migration::load(path, &s.data))) {
                            Some(Ok(i)) => {
                                version.try_set(st.rev.get_untracked());
                                overrides.try_set(Default::default());
                                policy.try_set(Policy::Merge);
                                preview.try_set(Some(Rc::new(i)));
                                st.say("");
                            }
                            Some(Err(m)) => st.say(m),
                            None => {}
                        }
                    }
                }
                Ok(None) => {}
                Err(_) => st.say("无法打开文件选择器。"),
            }
        });
    };
    let footer = dynamic(move || match preview.get() {
        None => row().child(action("选择 JSON 并预览", false, pick)),
        Some(p) => {
            let count = p.len();
            let summary = if english() {
                format!(
                    "{count} to import · {} duplicates and {} trashed items skipped",
                    p.duplicates, p.trash
                )
            } else {
                format!(
                    "待导入 {} 项 · 跳过 {} 项重复和 {} 项废弃条目",
                    count, p.duplicates, p.trash
                )
            };
            let n = p.conflicts;
            let a = p.ambiguous;
            let t = p.labels.len();
            let selected = policy.get();
            let detail = if english() {
                format!(
                    "{n} title conflicts · {t} new catalog tags · {a} ambiguous matches kept separately"
                )
            } else {
                format!("同名 {n} 项 · 新增独立标签 {t} 个 · 匹配不唯一 {a} 项（另存）")
            };
            let mut info = view()
                .gap_2()
                .child(label(summary, 14., GREEN))
                .child(label(detail, 13., MUTED));
            if n > 0 {
                let mut buttons = row().flex_wrap();
                for (v, text) in [
                    (Policy::Merge, "合并"),
                    (Policy::Replace, "覆盖"),
                    (Policy::Separate, "另存"),
                ] {
                    let text = if selected == v {
                        format!("✓ {}", tr(text))
                    } else {
                        tr(text).to_owned()
                    };
                    buttons = buttons.child(action(text, selected == v, move || {
                        overrides.set(Default::default());
                        policy.set(v)
                    }));
                }
                info = info.child(buttons).child(label(
                    match selected {
                        Policy::Merge => {
                            "补全空字段，合并标签与备注。冲突值存为保密字段；不同类型另存。"
                        }
                        Policy::Replace => "用导入条目替换同名条目的全部字段和标签。建议先备份。",
                        Policy::Separate => "保留原条目，导入为独立条目。",
                    },
                    14.,
                    if selected == Policy::Replace {
                        ALERT
                    } else {
                        MUTED
                    },
                ));
            }
            if n > 0 {
                let choices = overrides.get();
                let mut rows = view().gap_2();
                for (id, title, accounts, fields) in st.read(|s| p.conflicts_for(&s.data)) {
                    let effective = *choices.get(&id).unwrap_or(&selected);
                    let mut options = row();
                    for (opt, name) in [
                        (Policy::Merge, "合并"),
                        (Policy::Replace, "覆盖"),
                        (Policy::Separate, "另存"),
                    ] {
                        options = options.child(action(name, effective == opt, move || {
                            overrides.update(|m| {
                                m.insert(id, opt);
                            })
                        }));
                    }
                    rows = rows
                        .child(label(title, 14., INK))
                        .child(label(accounts, 13., MUTED))
                        .child(label(
                            fields.into_iter().map(tr).collect::<Vec<_>>().join(" · "),
                            12.,
                            MUTED,
                        ))
                        .child(options);
                }
                info = info.child(scroll().max_h(px(220.)).child(rows));
            }
            let mut actions = row().child(action("取消导入", false, move || preview.set(None)));
            if count > 0 || t > 0 {
                actions = actions.child(action(
                    if n > 0
                        && (selected == Policy::Replace
                            || overrides.with(|m| m.values().any(|v| *v == Policy::Replace)))
                    {
                        "确认覆盖并导入"
                    } else {
                        "确认导入"
                    },
                    true,
                    move || {
                        if version.get_untracked() != st.rev.get_untracked() {
                            preview.set(None);
                            st.say("保管库已变化，请重新预览导入。");
                            return;
                        }
                        if st.change(|s| {
                            s.import_transaction(|r| {
                                p.apply_choices(r, selected, &overrides.get_untracked())
                            })
                        }) {
                            preview.set(None);
                            st.say(&if english() {
                                format!("Imported {count} items.")
                            } else {
                                format!("已导入 {count} 个条目。")
                            });
                        }
                    },
                ));
            }
            info.child(label(
                "标签随条目导入，嵌套文件夹转为路径标签。附件和历史记录不导入。",
                12.,
                MUTED,
            ))
            .child(actions)
        }
    });
    card().child(title("从 Enpass 迁移",17.)).child(label("支持 Enpass 6 明文 JSON。请在可信的本机目录中导出，导入后自行处理明文文件。Upass 不会更改原文件。",14.,MUTED)).child(footer)
}
#[cfg(not(target_os = "android"))]
pub(crate) fn backup(st: Store) {
    let epoch = st.epoch.get_untracked();
    spawn(async move {
        let name = format!(
            "Upass-{}.upass",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        match pick_save_path(SaveDialog::new().file_name(name)).await {
            Ok(Some(path)) => {
                if epoch == st.epoch.get_untracked() && st.change(|s| s.backup(&path)) {
                    st.say("加密备份已保存。");
                }
            }
            Ok(None) => {}
            Err(_) => st.say("无法打开保存面板。"),
        }
    });
}
fn lock_settings(st: Store) -> View {
    use crate::preferences::AutoLock;
    let policy = st.prefs.get_untracked().auto_lock;
    let minutes = signal(match policy {
        AutoLock::Minutes(n) => n.to_string(),
        AutoLock::UntilQuit => "5".into(),
    });
    let save = move || match minutes
        .get_untracked()
        .trim()
        .parse::<std::num::NonZeroU32>()
    {
        Ok(n) => st.set_pref(|p| p.auto_lock = AutoLock::Minutes(n)),
        Err(_) => st.say("请输入大于零的整数分钟。"),
    };
    let never = policy == AutoLock::UntilQuit;
    view().gap_2().child(title("自动锁库", 15.))
        .child(label(match policy {
            AutoLock::UntilQuit => tr("当前：直到退出都不自动锁库").to_owned(),
            AutoLock::Minutes(n) if english() => format!("Current timeout: {n} min"),
            AutoLock::Minutes(n) => format!("当前时限：{n} 分钟"),
        },14.,GREEN))
        .child(row().flex_wrap().child(label("时限（分钟）",14.,INK)).child(field("锁库分钟数",minutes,false).w(px(110.)).on_submit(move |_: &str| save())).child(action("应用时限", false, save)))
        .child(label("不自动锁库时，即使休眠、锁屏或切入后台，保管库也会保持解锁。仍可手动锁定；退出后须重新验证。",13.,MUTED))
        .child(row().child(action("直到退出都不锁库",never,move || st.set_pref(|p| p.auto_lock = AutoLock::UntilQuit))))
}
pub fn settings(st: Store) -> impl IntoElement {
    let demo = st.read(|s| s.is_demo());
    let count = st.read(|s| s.data.entries.iter().filter(|e| !e.trashed).count());
    let info = if demo {
        card().child(title("临时演示库", 19.)).child(label(
            "演示数据只在内存中，退出后修改即丢弃。",
            14.,
            MUTED,
        ))
    } else {
        let path = st
            .root
            .get_untracked()
            .and_then(|r| crate::library::path(&r, &st.vault_name.get_untracked()))
            .ok()
            .map(|p| p.join("personal.upass"));
        let key = st.vault_name.get_untracked();
        let alias = signal(
            st.prefs
                .get_untracked()
                .vault_aliases
                .get(&key)
                .cloned()
                .unwrap_or_default(),
        );
        let save_alias = move || {
            let key = st.vault_name.get_untracked();
            let next = alias.get_untracked().trim().to_owned();
            if !next.is_empty() {
                if let Err(e) = crate::library::validate(&next) {
                    st.say(e);
                    return;
                }
                let Ok(root) = st.root.get_untracked() else {
                    return;
                };
                if crate::library::names(&root)
                    .iter()
                    .any(|n| n != &key && (n == &next || crate::library::display_name(n) == next))
                {
                    st.say(if english() {
                        "Vault name already in use."
                    } else {
                        "本机已有同名保管库。"
                    });
                    return;
                }
            }
            st.set_pref(|p| {
                if next.is_empty() || next == key {
                    p.vault_aliases.remove(&key);
                } else {
                    p.vault_aliases.insert(key.clone(), next.clone());
                }
            });
            if st
                .prefs
                .get_untracked()
                .vault_aliases
                .get(&key)
                .map_or(next.is_empty() || next == key, |v| v == &next)
            {
                st.say(if english() {
                    "Local name saved."
                } else {
                    "本机显示名已保存。"
                });
            }
        };
        card()
            .child(title(crate::library::display_name(&key), 19.))
            .child(label(
                if english() {
                    format!("Local display name only · Original: {key} · Clear to reset")
                } else {
                    format!("仅本机显示 · 原库名：{key} · 留空恢复原名")
                },
                13.,
                MUTED,
            ))
            .child(
                row()
                    .child(
                        field(
                            if english() {
                                "Local display name"
                            } else {
                                "本机显示名"
                            },
                            alias,
                            false,
                        )
                        .flex_1()
                        .on_submit(move |_: &str| save_alias()),
                    )
                    .child(action(
                        if english() {
                            "Save name"
                        } else {
                            "保存名称"
                        },
                        false,
                        save_alias,
                    )),
            )
            .child(
                row()
                    .when(cfg!(target_os = "macos"), |v| {
                        v.child(action("在访达中显示文件", false, move || {
                            if let Some(path) = path.clone() {
                                spawn(async move {
                                    if reveal_path(path).await.is_err() {
                                        st.say("访达未能打开保管库目录。");
                                    }
                                });
                            }
                        }))
                    })
                    .child(action("更改主密码", false, move || {
                        st.say("");
                        st.page.set(Page::Rekey)
                    })),
            )
    };
    let info = info.child(label(
        format!(
            "{count} {}  ·  Argon2id  /  AES-256-GCM",
            if english() { "items" } else { "个条目" }
        ),
        13.,
        GREEN,
    ));
    let version = st.read(|s| s.format_version());
    let info = if version == 0 {
        info
    } else {
        let params = if version == 3 {
            "256 MiB × 4"
        } else {
            "64 MiB × 3"
        };
        let transport = if cfg!(feature = "pq-signatures") {
            "TLS 1.3 · X25519MLKEM768 · ML-DSA-65"
        } else if cfg!(feature = "pq-sync") {
            "TLS 1.3 · X25519MLKEM768"
        } else {
            "HTTPS · TLS"
        };
        let mut details = info
            .child(title("保管库安全", 17.))
            .child(label(
                format!("v{version} · Argon2id {params} · AES-256-GCM"),
                14.,
                INK,
            ))
            .child(label(
                if version == 3 {
                    "每次保存使用独立数据密钥"
                } else {
                    "旧格式：保存不会自动升级至 v3"
                },
                13.,
                MUTED,
            ))
            .child(label(
                format!("{}: {transport}", tr("同步策略（非连接实测）")),
                13.,
                MUTED,
            ));
        if version < 3 {
            details = details.child(label(
                "升级前请备份，并确认所有设备都能打开 v3。",
                13.,
                ALERT,
            ));
            #[cfg(all(target_os = "macos", feature = "vault-v3"))]
            {
                details = details.child(action("升级保管库加密", false, move || {
                    st.say("");
                    st.page.set(Page::Tool(crate::file_menu::Tool::Upgrade));
                }));
            }
        }
        details
    };
    let mut security = card()
        .child(title("隐私与锁定", 17.))
        .child(label(
            if cfg!(target_os = "macos") {
                "定时模式按在 Upass 内的闲置时间锁库；休眠或锁屏也会锁库。锁定会丢弃未保存的草稿。"
            } else {
                "定时模式按解锁后的时长锁库；切入后台也会锁库。"
            },
            14.,
            MUTED,
        ))
        .child(lock_settings(st))
        .child(label(
            tr("最近使用只保留本次解锁期间的 20 条记录，锁库即清空。"),
            13.,
            MUTED,
        ))
        .child(dynamic(move || {
            let disabled = st.prefs.get().disable_recent;
            row()
                .flex_wrap()
                .child(action(
                    if disabled {
                        "启用最近使用"
                    } else {
                        "关闭最近使用"
                    },
                    false,
                    move || {
                        st.set_pref(|p| p.disable_recent = !disabled);
                        st.recent.set(Vec::new());
                    },
                ))
                .child(action("清空最近使用", false, move || {
                    st.recent.set(Vec::new())
                }))
        }))
        .child(label(move || tr(&st.message.get()).to_owned(), 13., ALERT))
        .child(label(
            if cfg!(target_os = "macos") {
                "使用复制按钮时，内容 30 秒后清除，不会清除随后复制的其他内容。"
            } else {
                "此平台暂未启用安全剪贴板。"
            },
            14.,
            MUTED,
        ));
    if !demo && cfg!(any(target_vendor = "apple", target_os = "android")) {
        let enabled = signal(
            st.root
                .get_untracked()
                .ok()
                .and_then(|r| crate::library::path(&r, &st.vault_name.get_untracked()).ok())
                .is_some_and(|dir| crate::vault::enrolled(&dir)),
        );
        security = security.child(dynamic(move || {
            if enabled.get() {
                return view().child(action("停用生物验证", false, move || {
                    if st.change(|s| s.disable_biometry()) {
                        enabled.set(false);
                        st.say("");
                    }
                }));
            }
            if !crate::biometry::available() {
                return view().child(label("设备未配置可用的生物验证。", 13., MUTED));
            }
            let confirm = signal(String::new());
            view()
                .gap_2()
                .child(named("主密码", field("输入主密码", confirm, true)))
                .child(action("启用本库生物验证", false, move || {
                    let pass = zeroize::Zeroizing::new(confirm.get_untracked());
                    confirm.set(String::new());
                    if st.change(|s| s.enable_biometry(&pass)) {
                        enabled.set(true);
                        st.say("");
                    }
                }))
        }));
    }
    let mut pane = view()
        .w_full()
        .max_w(px(650.))
        .gap_4()
        .child(
            row()
                .justify_between()
                .child(over("PREFERENCES   /   本机"))
                .child(action(
                    "返回条目",
                    true,
                    escape_action(move || {
                        st.say("");
                        st.page.set(Page::Browse)
                    }),
                )),
        )
        .child(title("保管库设置", 28.))
        .child(appearance(st))
        .child(shortcut_settings(st))
        .child(info)
        .child(security);
    #[cfg(target_os = "macos")]
    if !demo {
        let email = signal(st.prefs.get_untracked().ssh_public_email);
        pane = pane.child(
            card()
                .child(title("SSH Agent", 17.))
                .child(named(
                    "公钥导出邮箱（本机所有保管库）",
                    field("name@example.com", email, false),
                ))
                .child(label(
                    "复制或另存公钥时作为行末备注；留空则不添加。",
                    13.,
                    MUTED,
                ))
                .child(action("保存公钥邮箱", false, move || {
                    let text = email.get_untracked();
                    if let Some(s) = crate::preferences::ssh_email(&text) {
                        st.set_pref(|p| p.ssh_public_email = s.into());
                        if st.prefs.with_untracked(|p| p.ssh_public_email == s) {
                            st.say("公钥邮箱设置已保存。");
                        }
                    } else {
                        st.say("请输入单个有效邮箱，或留空。");
                    }
                }))
                .child(label(
                    "锁库会停止 SSH 签名。受信任连接的规则在下次解锁后恢复。",
                    14.,
                    MUTED,
                ))
                .child(dynamic(move || {
                    let enabled = st.prefs.get().ssh_agent;
                    action(
                        if enabled {
                            "关闭 SSH Agent 并撤销授权"
                        } else {
                            "启用 SSH Agent"
                        },
                        !enabled,
                        move || {
                            st.set_pref(|p| p.ssh_agent = !enabled);
                            st.refresh_agent();
                            if enabled && let Some(Err(e)) = st.read(|s| Some(s.clear_ssh_trust()))
                            {
                                st.say(e);
                            }
                        },
                    )
                }))
                .child(dynamic(move || {
                    use crate::preferences::SshSigning::*;
                    let direct = st.prefs.get().ssh_signing == TouchIdDirect;
                    action(
                        if direct {
                            "☑ Touch ID 验证成功后直接签名"
                        } else {
                            "☐ Touch ID 验证成功后直接签名"
                        },
                        false,
                        move || {
                            st.set_pref(|p| {
                                p.ssh_signing = if direct { Manual } else { TouchIdDirect }
                            });
                        },
                    )
                }))
                .child(label(
                    "仅适用于已启用 Touch ID 的库。关闭后，先点允许再验证。",
                    13.,
                    MUTED,
                ))
                .child(action(
                    "撤销本库所有受信任的 SSH 连接",
                    false,
                    move || match st.read(|s| Some(s.clear_ssh_trust())) {
                        Some(Ok(())) => {
                            st.refresh_agent();
                            st.say("本库 SSH 信任规则已撤销。");
                        }
                        Some(Err(e)) => st.say(e),
                        None => (),
                    },
                ))
                .child(action("复制 IdentityAgent 配置行", false, move || {
                    st.copy("    IdentityAgent ~/.upass-ssh/sign.sock")
                })),
        );
    }
    #[cfg(not(target_os = "macos"))]
    if !demo {
        pane = pane
            .when(!cfg!(any(target_os = "ios", target_os = "android")), |v| {
                v.child(extension_settings(st))
            })
            .child(crate::portability::rotation(st))
            .child(crate::hosted_sync::tools(st))
            .child(crate::transfer::import_recovery(st))
            .child(crate::transfer::folder_sync(st))
            .child(crate::transfer::receive_share(st));
    }
    scroll()
        .flex_1()
        .bg(PAPER)
        .child(view().p_6().items_center().child(pane))
}
pub(crate) fn extension_settings(st: Store) -> View {
    card()
        .child(title("Chrome 扩展", 17.))
        .child(label(
            "临时配对在锁库时结束。信任浏览器仅对本机此库有效，解锁后自动重连；只把配对码粘贴到扩展。",
            14.,
            MUTED,
        ))
        .child(dynamic(move || {
            st.rev.get();
            if let Some(b)=st.bridge.get() {
                let trusted=b.is_trusted();
                row()
                    .when(!trusted, |r| r.child(action("复制配对码", true, move || {
                        st.bridge.with_untracked(|b| {
                            if let Some(b) = b && !b.is_trusted() {
                                st.copy(&b.code());
                            }
                        });
                    })))
                    .child(action(if trusted {"撤销浏览器信任"} else {"断开扩展"}, false, move || {
                        if trusted && !st.change(|s|s.forget_browser()) {return;}
                        st.bridge.set(None);
                        crate::privacy::clear();
                    }))
            } else {
                row().child(action("信任此浏览器…", false, move || {
                    crate::transfer::confirm(st,"信任浏览器在每次解锁此库后访问已授权站点？",move || {
                        match crate::extension::Bridge::start() {
                            Ok(b)=>st.bridge.set(Some(Rc::new(b.enrollment()))),
                            Err(_)=>st.say("无法启动本机连接，请检查端口 47631 是否被占用。"),
                        }
                    });
                })).when(st.read(|s|s.trusted_browser().is_ok_and(|k|k.is_some())), |r|r.child(action("撤销浏览器信任",false,move || {st.change(|s|s.forget_browser());}))).child(action("启用本次配对", false, move || {
                    match crate::extension::Bridge::start() {
                        Ok(b) => st.bridge.set(Some(Rc::new(b))),
                        Err(_) => st.say("无法启动本机连接，请检查端口 47631 是否被占用。"),
                    }
                }))
            }
        }))
}
pub fn rekey(st: Store) -> impl IntoElement {
    let old = signal(String::new());
    let new = signal(String::new());
    let confirm = signal(String::new());
    let change = move || {
        if st.change(|s| {
            s.rekey(
                &old.get_untracked(),
                &new.get_untracked(),
                &confirm.get_untracked(),
            )
        }) {
            st.bridge.set(None);
            st.lock();
        }
    };
    let back = escape_action(move || {
        st.say("");
        st.page.set(Page::Settings)
    });
    on_key("mod+,", move |_| back());
    let buttons =
        row()
            .child(action("返回", false, back))
            .child(action("更改并锁定", true, change));
    let form = view()
        .w_full()
        .max_w(px(520.))
        .gap_4()
        .child(over("SECURITY   /   主密码"))
        .child(title("更改主密码", 28.))
        .child(label(
            "只更新本机保管库，不会更新此前的加密备份。完成后请使用新主密码重新解锁。",
            14.,
            MUTED,
        ))
        .child(named("当前主密码", field("当前主密码", old, true)))
        .child(named("新主密码", field("至少 12 个字符", new, true)))
        .child(named("确认新密码", field("再次输入新密码", confirm, true)))
        .child(buttons);
    scroll()
        .flex_1()
        .bg(PAPER)
        .child(view().items_center().p_6().child(form))
}
