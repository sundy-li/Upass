use super::*;
use crate::file_menu::Tool;
use crate::state::Page;
#[derive(Clone, Copy)]
struct Panel {
    st: Store,
    busy: Signal<bool>,
    msg: Signal<String>,
    invite: Signal<String>,
    link: Signal<String>,
    svg: Signal<String>,
    code: Signal<String>,
    list: Signal<Vec<(String, String)>>,
}
impl Panel {
    fn run(self, op: &'static str, arg: String) {
        let Self {
            st,
            busy,
            msg,
            invite,
            link,
            svg,
            code,
            list,
        } = self;
        if busy.get_untracked() {
            return;
        }
        let stamp = Ticket::capture(st);
        let current =
            move || stamp.valid(st) && st.page.get_untracked() == Page::Tool(Tool::Devices);
        if !current() {
            return;
        }
        let pin = code.get_untracked().trim().to_owned();
        if op == "approve" && !(pin.len() == 6 && pin.bytes().all(|b| b.is_ascii_digit())) {
            msg.set("请输入新设备显示的六位码。".into());
            return;
        }
        let active = invite.get_untracked();
        busy.set(true);
        msg.set("正在处理…".into());
        spawn(async move {
            let outcome=async {
                if matches!(op,"create"|"approve"|"revoke") && !blocking(crate::cli_access::verify_pair).await.unwrap_or(false){return Err("操作已取消。")}
                if !current() || !busy.try_set(true){return Err(INTERRUPTED)}
                let r=st.read(|s|Some(owner(s))).ok_or(FAIL)??;
                let role=if arg=="editor"{"读写"}else{"只读"};
                let arg_for_remove=arg.clone();
                let reply=blocking(move ||match op {
                    "create"=>{let (id,qr)=create(&r,&arg)?; Ok(json!({"link":super::link(&r.endpoint,&id,&arg),"invite":id,"svg":qr.render::<qrcode::render::svg::Color>().module_dimensions(4,4).build()}))},
                    "list"=>api(&r,op,json!({})),
                    "revoke"=>api(&r,op,json!({"id":arg})),
                    "approve"=>api(&r,op,json!({"invite":active,"code":pin})),
                    "cancel"=>api(&r,op,json!({"invite":active})),_=>Err(FAIL)
                }).await.map_err(|_|NET)??;
                if !current() || !busy.try_set(false){return Err(INTERRUPTED)}
                match op {
                    "create"=>{
                        let id=reply["invite"].as_str().ok_or(FAIL)?.to_owned();
                        link.set(reply["link"].as_str().ok_or(FAIL)?.to_owned());invite.set(id.clone());svg.set(reply["svg"].as_str().ok_or(FAIL)?.into());code.set(String::new());
                        msg.set(format!("{role} · 5 分钟内有效。仅在自己的新设备上扫码。"));
                        spawn(async move {timer(Duration::from_secs(300)).await;if invite.try_get().as_ref()==Some(&id){link.set(String::new());svg.set(String::new());invite.set(String::new());msg.set("邀请已过期。".into())}});
                    },
                    "list"=>{
                        let mut devices=Vec::new();
                        for d in reply["devices"].as_array().ok_or(FAIL)? {
                            let id=d["id"].as_str().ok_or(FAIL)?;
                            let role=if d["role"]=="editor"{"读写"}else{"只读"};
                            let last=d["last_sync"].as_i64().and_then(|t|chrono::DateTime::from_timestamp(t,0)).map(|t|t.format("%Y-%m-%d %H:%M UTC").to_string()).unwrap_or_else(||"暂无记录".into());
                            devices.push((id.into(),format!("{} · {role} · {id}\n最近同步：{last}",d["device"].as_str().ok_or(FAIL)?)));
                        }
                        msg.set(format!("成员设备：{}",devices.len()));list.set(devices)
                    },
                    "revoke"=>{list.update(|l|l.retain(|(id,_)|id!=&arg_for_remove));msg.set("已撤销，已下载的内容无法收回。".into())},
                    _=>{link.set(String::new());svg.set(String::new());invite.set(String::new());code.set(String::new());msg.set(if op=="approve"{format!("配对已批准，请在新设备下载快照。设备 ID：{}",reply["id"].as_str().ok_or(FAIL)?)}else{"已取消邀请。".into()});}
                } Ok(())
            }.await;
            if busy.try_set(false)
                && let Err(e) = outcome
            {
                msg.set(e.into())
            }
        });
    }
}
pub(crate) fn devices(st: Store) -> View {
    let panel = Panel {
        st,
        busy: signal(false),
        msg: signal(String::new()),
        invite: signal(String::new()),
        link: signal(String::new()),
        svg: signal(String::new()),
        code: signal(String::new()),
        list: signal(Vec::new()),
    };
    let endpoint = st.read(|s| owner(s).map(|r| r.endpoint).unwrap_or_else(|e| e.into()));
    view()
        .gap_3()
        .child(label(endpoint, 14., MUTED))
        .child(label(
            "先同步本库，再选择权限。新邀请会替换本库之前的邀请。",
            14.,
            MUTED,
        ))
        .child(dynamic(move || {
            let image = panel.svg.get();
            if image.is_empty() {
                return row()
                    .child(action("生成只读二维码", false, move || {
                        panel.run("create", "reader".into())
                    }))
                    .child(action("生成读写二维码", false, move || {
                        panel.run("create", "editor".into())
                    }));
            }
            view()
                .gap_2()
                .child(illustration(&image, 320., 320.))
                .child(action("复制一次性配对链接", false, move || {
                    if Ticket::capture(st).valid(st) && !panel.busy.get_untracked() {
                        let ok = panel
                            .link
                            .with_untracked(|s| !s.is_empty() && crate::privacy::copy(s));
                        panel.msg.set(
                            if ok {
                                "已复制配对链接，请在新设备的同步链接栏粘贴。"
                            } else {
                                "复制失败，请重试。"
                            }
                            .into(),
                        );
                    }
                }))
                .child(field("新设备显示的六位码", panel.code, false))
                .child(
                    row()
                        .child(action("批准配对", true, move || {
                            panel.run("approve", String::new())
                        }))
                        .child(action("取消邀请", false, move || {
                            panel.run("cancel", String::new())
                        })),
                )
        }))
        .child(label(move || panel.msg.get(), 14., GREEN))
        .child(action("查看已配对设备", false, move || {
            panel.run("list", String::new())
        }))
        .child(dynamic(move || {
            let mut v = view().gap_2();
            for (id, name) in panel.list.get() {
                v = v.child(row().child(label(name, 13., INK).flex_1()).child(action(
                    "撤销设备",
                    false,
                    move || panel.run("revoke", id.clone()),
                )));
            }
            v
        }))
}
