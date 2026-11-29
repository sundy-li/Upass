//! Optional Apple Silicon field recognition. The setup and inference screens are separate:
//! the download task never has access to the paste buffer, and inference has no network client.
mod infer;
mod pack;
use crate::{state::Store, ui::*};
pub use infer::Draft;
use nsh_core::{
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};
use std::{path::PathBuf, rc::Rc};
use zeroize::Zeroizing;
type Result<T> = std::result::Result<T, &'static str>;
type Apply = Rc<dyn Fn(Draft) -> Result<()>>;

async fn worker<T: Send + 'static>(job: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    let (tx, rx) = futures_channel::oneshot::channel();
    std::thread::Builder::new()
        .name("upass-field-model".into())
        .spawn(move || {
            let _ = tx.send(job());
        })
        .map_err(|_| "无法启动本地工作线程。")?;
    rx.await.map_err(|_| "无法启动本地工作线程。")?
}
#[derive(Clone, Copy)]
struct Panel {
    st: Store,
    epoch: u64,
    open: Signal<bool>,
    ready: Signal<bool>,
    busy: Signal<bool>,
    msg: Signal<String>,
}
impl Panel {
    fn active(self) -> bool {
        self.st.epoch.get_untracked() == self.epoch
            && self.open.try_get() == Some(true)
            && self.msg.try_get().is_some()
    }
    fn say(self, m: &str) {
        self.msg.set(tr(m).into());
    }
    fn start(self, m: &str) -> bool {
        if self.busy.get_untracked() {
            return false;
        }
        self.busy.set(true);
        self.say(m);
        true
    }
}

pub fn panel(st: Store, apply: impl Fn(Draft) -> Result<()> + 'static) -> View {
    let open = signal(false);
    let apply: Apply = Rc::new(apply);
    let toggle = action("AI 一键录入", false, move || {
        open.set(!open.get_untracked())
    });
    let body = when(
        move || open.get(),
        move || {
            let Ok(root) = st.root.get_untracked() else {
                return card().child(label("无法安装字段模型。", 13., ALERT));
            };
            let path = pack::path(&root);
            let ui = Panel {
                st,
                epoch: st.epoch.get_untracked(),
                open,
                ready: signal(pack::load(&path).is_ok()),
                busy: signal(false),
                msg: signal(String::new()),
            };
            let apply = apply.clone();
            let content = dynamic(move || {
                if ui.ready.get() {
                    input_form(ui, path.clone(), apply.clone())
                } else {
                    setup(ui, path.clone())
                }
            });
            card()
                .child(content)
                .child(label(move || ui.msg.get(), 13., MUTED))
        },
    );
    view().gap_2().child(row().child(toggle)).child(body)
}
fn input_form(ui: Panel, path: PathBuf, apply: Apply) -> View {
    let raw = signal(String::new());
    let model = path.clone();
    let analyze = Rc::new(move || {
        let source = Zeroizing::new(raw.get_untracked());
        if source.is_empty() {
            ui.say("请先粘贴一条记录。");
            return;
        }
        if !ui.start("正在本机识别…") {
            return;
        }
        let path = model.clone();
        let apply = apply.clone();
        spawn(async move {
            let result = worker(move || infer::analyze(&path, &source)).await;
            if !ui.active() {
                return;
            }
            ui.busy.set(false);
            match result.and_then(|d| apply(d)) {
                Ok(()) => {
                    raw.set(String::new());
                    ui.st.say("已填入草稿，请核对后保存。");
                    ui.open.set(false);
                }
                Err(m) => ui.say(m),
            }
        });
    });
    let on_paste = analyze.clone();
    let input = field("粘贴登录记录", raw, true)
        .multiline(true)
        .readonly(move || ui.busy.get())
        .h(px(72.))
        .paste_behavior(PasteBehavior::Report)
        .on_paste(move |p: &PasteEvent| {
            if !ui.busy.get_untracked() {
                raw.set(p.text.to_string());
                on_paste();
            }
        });
    let remove = action("移除模型", false, move || {
        if ui.busy.get_untracked() {
            return;
        }
        if std::fs::remove_file(&path).is_ok() {
            raw.set(String::new());
            ui.say("");
            ui.ready.set(false);
        } else {
            ui.say("无法移除模型。");
        }
    });
    view()
        .gap_2()
        .child(label(
            "粘贴一条记录，使用「字段名：值」。密码原样填入，核对后再保存。",
            13.,
            MUTED,
        ))
        .child(input)
        .child(
            row()
                .child(action("识别并填入草稿", true, move || analyze()))
                .child(remove),
        )
}
fn setup(ui: Panel, path: PathBuf) -> View {
    let address = signal(String::new());
    let install = Rc::new(move |source: pack::Source| {
        if !ui.start("正在获取并校验模型…") {
            return;
        }
        let path = path.clone();
        spawn(async move {
            let result = worker(move || pack::install(&path, source)).await;
            if !ui.active() {
                return;
            }
            ui.busy.set(false);
            match result {
                Ok(()) => {
                    ui.say("");
                    ui.ready.set(true);
                }
                Err(m) => ui.say(m),
            }
        });
    });
    let fetch = install.clone();
    let enable = action("获取模型并启用", true, move || {
        let url = address.get_untracked();
        let url = url.trim();
        let url = if url.is_empty() {
            option_env!("UPASS_FIELD_MODEL_URL").unwrap_or("")
        } else {
            url
        };
        if !url.is_empty() {
            fetch(pack::Source::Https(url.into()));
            return;
        }
        let adjacent = std::env::current_exe()
            .ok()
            .and_then(|p| Some(p.ancestors().nth(4)?.join(pack::FILE)));
        if let Some(file) = adjacent.filter(|p| p.is_file()) {
            fetch(pack::Source::File(file));
        } else {
            ui.say("未找到配套模型。请填写下载地址或选择模型包。");
        }
    });
    let pick = action("选择本地模型包", false, move || {
        if ui.busy.get_untracked() {
            return;
        }
        let install = install.clone();
        spawn(async move {
            let result = pick_paths(
                OpenDialog::files().filter(FileFilter::new("Upass field model", ["upmodel"])),
            )
            .await;
            if !ui.active() {
                return;
            }
            match result {
                Ok(Some(paths)) => {
                    if let Some(p) = paths.first() {
                        install(pack::Source::File(p.to_owned()));
                    }
                }
                Err(_) => ui.say("无法打开文件选择器。"),
                _ => (),
            }
        });
    });
    view()
        .gap_2()
        .child(label(
            "可选：Upass 中英文字段模型 v1（38 KiB）。仅获取模型时需要来源，识别完全离线。",
            13.,
            MUTED,
        ))
        .child(field(
            "模型包 HTTPS 地址（留空使用默认来源）",
            address,
            false,
        ))
        .child(row().child(enable).child(pick))
}
