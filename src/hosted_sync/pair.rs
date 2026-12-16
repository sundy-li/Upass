use super::*;
#[cfg(target_os = "macos")]
mod mac;
use data_encoding::{BASE64URL_NOPAD as B64, HEXLOWER};
#[cfg(target_os = "macos")]
pub(crate) use mac::devices;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
const FAIL: &str = "配对失败。请检查服务器版本、所有者权限、邀请码有效期及六位确认码。";
const PREFIX: &str = "upass-pair:v1:";
fn api(r: &Remote, op: &str, data: Value) -> Result<Value> {
    let mut res = r
        .agent
        .post(format!("{}/pair/{op}", r.endpoint))
        .header("Authorization", format!("Bearer {}", r.token.as_str()))
        .content_type("application/json")
        .send(data.to_string().as_bytes())
        .map_err(|_| NET)?;
    if res.status().as_u16() != 200 {
        return Err(FAIL);
    }
    let bytes = Zeroizing::new(
        res.body_mut()
            .with_config()
            .limit(128 * 1024)
            .read_to_vec()
            .map_err(|_| NET)?,
    );
    serde_json::from_slice(&bytes).map_err(|_| FAIL)
}
#[cfg(target_os = "macos")]
fn owner(s: &Session) -> Result<Remote> {
    let p = s
        .load_pairing()?
        .ok_or("请先用所有者令牌将本库同步到服务器。")?;
    Remote::new(p.endpoint, p.token.to_string())
}
#[cfg(any(test, target_os = "macos"))]
fn create(r: &Remote, role: &str) -> Result<(String, qrcode::QrCode)> {
    let v = api(r, "create", json!({"role":role}))?;
    let invite = v["invite"].as_str().ok_or(FAIL)?;
    Remote::new(r.endpoint.clone(), invite.into())?;
    let text = link(&r.endpoint, invite, role);
    Ok((invite.into(), qrcode::QrCode::new(text).map_err(|_| FAIL)?))
}
#[cfg(any(target_os = "macos", test))]
pub(super) fn link(url: &str, invite: &str, role: &str) -> String {
    format!("{url}#invite={invite}&role={role}")
}
const INCOMPLETE_LINK: &str = "请粘贴完整同步链接，包括 # 后的连接信息。";
pub(super) fn direct(text: &str) -> Result<Remote> {
    let text = text.trim();
    if text.is_empty() {
        return Err(BAD_URL);
    }
    let (url, key) = text.split_once("#token=").ok_or(INCOMPLETE_LINK)?;
    Remote::new(url.into(), key.into())
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Invite {
    url: String,
    invite: String,
    role: String,
}
fn parse(text: &str) -> Result<Invite> {
    if text.len() > 2048 {
        return Err(FAIL);
    }
    let mut i: Invite = if let Some((url, fragment)) = text.trim().split_once("#invite=") {
        let (invite, role) = fragment.split_once("&role=").ok_or(FAIL)?;
        Invite {
            url: url.into(),
            invite: invite.into(),
            role: role.into(),
        }
    } else {
        let raw = Zeroizing::new(
            B64.decode(text.trim().strip_prefix(PREFIX).ok_or(FAIL)?.as_bytes())
                .map_err(|_| FAIL)?,
        );
        serde_json::from_slice(&raw).map_err(|_| FAIL)?
    };
    if !matches!(i.role.as_str(), "reader" | "editor") {
        return Err(FAIL);
    }
    i.url = Remote::new(i.url, i.invite.clone())?.endpoint;
    Ok(i)
}
fn claim(r: &Remote, role: &str, device: &str) -> Result<(String, String)> {
    use rand::RngCore;
    let mut seed = Zeroizing::new([0u8; 32]);
    rand::rngs::OsRng.fill_bytes(&mut seed[..]);
    let token = HEXLOWER.encode(seed.as_ref());
    let v = api(
        r,
        "claim",
        json!({"role":role,"device":device,"digest":HEXLOWER.encode(&Sha256::digest(token.as_bytes()))}),
    )?;
    let code = v["code"]
        .as_str()
        .filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_digit()))
        .ok_or(FAIL)?;
    Ok((token, code.to_owned()))
}
#[cfg(target_os = "macos")]
pub(crate) fn terminal(s: &Session, role: &str) -> Result<()> {
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err("Interactive terminal required.");
    }
    let r = owner(s)?;
    let (invite, qr) = create(&r, role)?;
    println!(
        "一次性配对链接（请保密）：{}",
        link(&r.endpoint, &invite, role)
    );
    let screen = qr
        .render::<qrcode::render::unicode::Dense1x2>()
        .module_dimensions(1, 1)
        .build();
    println!(
        "Upass · {} · {role} · 5 min\n\x1b[30;47m{screen}\x1b[0m",
        r.endpoint
    );
    eprintln!("输入新设备显示的六位码并回车确认，直接回车取消：");
    let mut input = String::new();
    let _ = std::io::stdin().read_line(&mut input);
    let code = input.trim();
    let result = if code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()) {
        api(&r, "approve", json!({"invite":invite,"code":code}))
    } else {
        Err(FAIL)
    };
    if result.is_err() {
        let _ = api(&r, "cancel", json!({"invite":invite}));
    }
    println!("Device ID: {}", result?["id"].as_str().ok_or(FAIL)?);
    Ok(())
}

#[cfg(any(test, target_os = "android"))]
pub(crate) fn decode(bytes: &[u8], w: usize, h: usize) -> Option<String> {
    if bytes.len() < w.checked_mul(h)? {
        return None;
    }
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| bytes[y * w + x]);
    img.detect_grids()
        .into_iter()
        .filter_map(|g| g.decode().ok().map(|v| v.1))
        .find(|s| parse(s).is_ok() || direct(s).is_ok())
}
pub(super) fn is_invite(text: &str) -> bool {
    parse(text).is_ok()
}
#[test]
fn sync_links_are_separated_before_network_use() {
    let base = format!("https://example.invalid/v1/vaults/{}", "a".repeat(32));
    let key = "b".repeat(64);
    let sync = format!("{base}#token={key}");
    let r = direct(&sync).unwrap();
    assert_eq!(r.endpoint, base);
    assert_eq!(r.token.as_str(), key);
    assert!(parse(&sync).is_err());
    assert!(direct(&link(&base, &key, "reader")).is_err());
    for bad in [
        sync.replace("https:", "http:"),
        sync.replace('#', "?"),
        format!("{sync}#token={key}"),
        base.clone(),
    ] {
        assert!(direct(&bad).is_err())
    }
    let legacy = json!({"url":base,"invite":key,"role":"reader"});
    assert!(
        parse(&format!(
            "{PREFIX}{}",
            B64.encode(legacy.to_string().as_bytes())
        ))
        .is_ok()
    );
}
#[cfg(test)]
pub(super) fn verify_pairing(r: &Remote) {
    let (invite, qr) = create(r, "reader").unwrap();
    let w = (qr.width() + 8) * 6;
    let mut pixels = vec![255; w * w];
    for y in 0..qr.width() {
        for x in 0..qr.width() {
            if qr[(x, y)] == qrcode::Color::Dark {
                for i in 0..6 {
                    let p = ((y + 4) * 6 + i) * w + (x + 4) * 6;
                    pixels[p..p + 6].fill(0);
                }
            }
        }
    }
    let text = decode(&pixels, w, w).unwrap();
    let i = parse(&text).unwrap();
    assert_eq!(i.invite, invite);
    assert_eq!(r.endpoint, i.url);
    let remote = |token| Remote {
        agent: r.agent.clone(),
        endpoint: r.endpoint.clone(),
        token: Zeroizing::new(token),
    };
    let (key, code) = claim(&remote(i.invite), &i.role, "Android").unwrap();
    let member = remote(key);
    assert!(member.get().is_err());
    let ack = api(r, "approve", json!({"invite":invite,"code":code})).unwrap();
    assert_eq!(member.get().unwrap().rev, 1);
    api(r, "revoke", json!({"id":ack["id"]})).unwrap();
    assert!(member.get().is_err());
}

pub(super) fn join(
    st: Store,
    shown: Option<Signal<bool>>,
    raw: Signal<String>,
    paired: Signal<Option<Rc<Pairing>>>,
    busy: Signal<bool>,
    err: Signal<String>,
) -> View {
    let msg = signal(String::new());
    let device = signal(
        if cfg!(target_os = "android") {
            "Android"
        } else {
            "Upass"
        }
        .to_owned(),
    );
    let valid = move |epoch| {
        shown.is_none_or(|s| s.get_untracked())
            && st.epoch.get_untracked() == epoch
            && st.session.with_untracked(Option::is_none) == shown.is_some()
            && lifecycle() != nsh_core::platform::Lifecycle::Background
    };
    let join = move || {
        if busy.get_untracked() {
            return;
        }
        let Ok(i) = parse(&raw.get_untracked()) else {
            err.set(FAIL.into());
            return;
        };
        let Ok(r) = Remote::new(i.url.clone(), i.invite) else {
            return;
        };
        let epoch = st.epoch.get_untracked();
        let name = device.get_untracked();
        busy.set(true);
        err.set(String::new());
        msg.set(String::new());
        spawn(async move {
            let result = blocking(move || claim(&r, &i.role, &name))
                .await
                .map_err(|_| NET)
                .and_then(|v| v);
            if !busy.try_set(false) || !valid(epoch) {
                return;
            }
            match result {
                Err(e) => err.set(e.into()),
                Ok((key, code)) => {
                    raw.set(String::new());
                    paired.set(Some(Rc::new(Pairing {
                        endpoint: i.url,
                        token: Zeroizing::new(key),
                        automatic: false,
                    })));
                    msg.set(format!(
                        "确认码：{code}。请在发起端输入此码，批准后再继续。"
                    ));
                }
            }
        });
    };
    view()
        .child(when(
            move || paired.get().is_none(),
            move || {
                let panel = view().gap_2().child(named(
                    "同步链接",
                    field("https://sync.example/v1/vaults/…", raw, true),
                ));
                #[cfg(target_os = "android")]
                let panel = panel.child(action("扫描配对二维码", true, move || {
                    if busy.get_untracked() {
                        return;
                    }
                    let epoch = st.epoch.get_untracked();
                    busy.set(true);
                    err.set(String::new());
                    spawn(async move {
                        let result = blocking(crate::biometry::scan_pair)
                            .await
                            .map_err(|_| FAIL)
                            .and_then(|v| v);
                        if !busy.try_set(false) || !valid(epoch) {
                            return;
                        }
                        match result {
                            Ok(s) => raw.set(s),
                            Err(e) => err.set(e.into()),
                        }
                    });
                }));
                panel.child(dynamic(move || {
                    let Ok(i) = parse(&raw.get()) else {
                        return match direct(&raw.get()) {
                            Ok(r) => view().child(label(r.endpoint, 13., MUTED)),
                            Err(_) => view(),
                        };
                    };
                    view()
                        .gap_2()
                        .child(label(
                            format!(
                                "{} · {}",
                                i.url,
                                if i.role == "reader" {
                                    "只读"
                                } else {
                                    "读写"
                                }
                            ),
                            13.,
                            MUTED,
                        ))
                        .child(field("设备名称", device, false))
                        .child(action("确认服务器并申请配对", false, join))
                }))
            },
        ))
        .child(when(
            move || !msg.get().is_empty(),
            move || {
                view()
                    .gap_2()
                    .child(label(move || msg.get(), 15., GREEN))
                    .child(action("放弃本次申请", false, move || {
                        if !busy.get_untracked() {
                            paired.set(None);
                            msg.set(String::new());
                            err.set(String::new());
                        }
                    }))
            },
        ))
}
