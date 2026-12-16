//! Manual sync and optional per-device foreground sync. The network worker owns ciphertext and a vault-scoped
//! bearer credential, never a Session. Apply responses only to the originating UI revision.
use crate::{
    model::Result,
    state::Store,
    transfer::Ticket,
    ui::*,
    vault::{
        hosted::{Head, Info, Merge, Step, Upload},
        sync_pairing::{LOAD_ERROR, Pairing, SAVE_ERROR},
    },
};
use nsh_core::prelude::*;
use std::{
    io::Read,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};
use zeroize::Zeroizing;

pub(crate) mod pair;
#[cfg(any(test, target_os = "macos"))]
use crate::vault::Session;
#[cfg(test)]
mod tests;

const NET: &str = "Sync request failed. Check the HTTPS address, token and connection.";
const BAD_URL: &str = "请输入完整的 HTTPS 保管库地址，包含 /v1/vaults/ 和 32 位库 ID。";
const INVALID_FORMAT: &str = "令牌格式不正确，请从配对信息复制完整的 64 位小写十六进制令牌。";
const INTERRUPTED: &str = "离开应用或锁定后，本次操作已中断。请重试。";
const TOO_LARGE: &str = "快照超过 16 MiB 下载上限。";
const INCOMPLETE: &str = "快照未完整接收，请检查网络后重试。";
const BAD_RESPONSE: &str = "服务器没有返回有效的快照版本，请检查是否使用了同步服务的完整地址。";
const TIMED_OUT: &str = "服务器响应超时，请检查网络后重试。";
fn check_download_status(status: u16) -> Result<()> {
    match status {
        200 | 204 => Ok(()),
        401 | 403 => Err("服务器拒绝访问，请检查同步令牌和访问权限。"),
        404 => Err("服务器未找到此保管库或令牌不匹配，请核对两者是否来自同一组配对信息。"),
        408 | 504 => Err(TIMED_OUT),
        429 => Err("请求过于频繁，请稍后重试。"),
        500..=599 => Err("同步服务暂不可用，请稍后重试或检查服务器。"),
        300..=399 => Err("服务器要求重定向。为保护令牌，请直接填写最终的 HTTPS 同步地址。"),
        _ => Err(BAD_RESPONSE),
    }
}
fn report(st: Store, info: Info, upload: bool) {
    let d = info.delta;
    let modified = info
        .modified
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "—".into());
    let summary = if english() {
        format!(
            "{} v{} · {} items · {} added, {} updated, {} deleted\nVersion time: {modified}",
            if upload { "Uploaded" } else { "Synced" },
            info.rev,
            d.total,
            d.added,
            d.changed,
            d.deleted
        )
    } else {
        format!(
            "{} v{} · 共 {} 条 · 新增 {} · 修改 {} · 删除 {}\n版本时间：{modified}",
            if upload { "已上传" } else { "已同步" },
            info.rev,
            d.total,
            d.added,
            d.changed,
            d.deleted
        )
    };
    st.sync_status.set("上次同步成功".into());
    st.sync_summary.set(summary);
}
struct Remote {
    agent: ureq::Agent,
    endpoint: String,
    token: Zeroizing<String>,
}
impl Remote {
    fn new(endpoint: String, token: String) -> Result<Self> {
        let raw = Zeroizing::new(token);
        let token = Zeroizing::new(raw.trim().to_owned());
        let u = url::Url::parse(endpoint.trim()).map_err(|_| BAD_URL)?;
        let id = u.path().strip_prefix("/v1/vaults/").ok_or(BAD_URL)?;
        let hex = |s: &str| {
            s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if u.scheme() != "https"
            || !u.has_host()
            || !u.username().is_empty()
            || u.password().is_some()
            || u.query().is_some()
            || u.fragment().is_some()
            || id.len() != 32
            || !hex(id)
        {
            return Err(BAD_URL);
        }
        if token.len() != 64 || !hex(&token) {
            return Err(INVALID_FORMAT);
        }
        Ok(Self {
            agent: Self::agent(ureq::tls::TlsConfig::builder(), Self::tailnet(&u)),
            endpoint: u.into(),
            token,
        })
    }
    fn into_pairing(self) -> Pairing {
        Pairing {
            automatic: false,
            endpoint: self.endpoint,
            token: self.token,
        }
    }
    fn tailnet(url: &url::Url) -> bool {
        match url.host() {
            Some(url::Host::Domain(name)) => name.trim_end_matches('.').ends_with(".ts.net"),
            Some(url::Host::Ipv4(ip)) => matches!(ip.octets(), [100, 64..=127, _, _]),
            _ => false,
        }
    }
    fn agent(tls: ureq::tls::TlsConfigBuilder, direct: bool) -> ureq::Agent {
        #[cfg(feature = "pq-sync")]
        let tls = {
            use rustls::crypto::aws_lc_rs;
            let mut provider = aws_lc_rs::default_provider();
            provider.kx_groups = vec![aws_lc_rs::kx_group::X25519MLKEM768];
            provider.cipher_suites.retain(|s| s.tls13().is_some());
            #[cfg(feature = "pq-signatures")]
            {
                use webpki::aws_lc_rs::ML_DSA_65;
                static ALGORITHMS: rustls::crypto::WebPkiSupportedAlgorithms =
                    rustls::crypto::WebPkiSupportedAlgorithms {
                        all: &[ML_DSA_65],
                        mapping: &[(rustls::SignatureScheme::ML_DSA_65, &[ML_DSA_65])],
                    };
                provider.signature_verification_algorithms = ALGORITHMS;
            }
            tls.unversioned_rustls_crypto_provider(provider.into())
        };
        // Environment proxies may ignore macOS Tailscale bypass rules.
        let builder = ureq::Agent::config_builder();
        let builder = if direct { builder.proxy(None) } else { builder };
        builder
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(45)))
            .tls_config(tls.build())
            .build()
            .into()
    }
    fn get(&self) -> Result<Head> {
        self.get_reporting(|_, _| {})
    }
    fn get_reporting(&self, report: impl FnMut(usize, Option<u64>)) -> Result<Head> {
        self.get_if_changed(None, report)?.ok_or(BAD_RESPONSE)
    }
    fn get_if_changed(
        &self,
        clean: Option<u64>,
        report: impl FnMut(usize, Option<u64>),
    ) -> Result<Option<Head>> {
        let mut req = self
            .agent
            .get(&self.endpoint)
            .header("Authorization", format!("Bearer {}", *self.token));
        if let Some(rev) = clean {
            req = req.header("If-None-Match", format!("\"{rev}\""));
        }
        let mut res = req.call().map_err(|e| match e {
            ureq::Error::Tls(_) | ureq::Error::Rustls(_) => {
                "无法建立安全连接。请检查服务器证书和设备时间。"
            }
            ureq::Error::Timeout(_) => TIMED_OUT,
            ureq::Error::HostNotFound => "无法解析服务器域名，请检查网址和设备的 DNS 或私网连接。",
            ureq::Error::TooManyRedirects => {
                "服务器要求重定向。为保护令牌，请直接填写最终的 HTTPS 同步地址。"
            }
            ureq::Error::ConnectionFailed | ureq::Error::Io(_) => {
                "无法连接同步服务器。请检查地址、网络和私网连接。"
            }
            _ => NET,
        })?;
        if res.status().as_u16() == 304 {
            let actual = revision(res.headers().get("ETag").and_then(|h| h.to_str().ok()))?;
            return if clean == Some(actual) {
                if res.headers().contains_key("x-upass-needs-count") {
                    return self.get().map(Some);
                }
                Ok(None)
            } else {
                Err(BAD_RESPONSE)
            };
        }
        check_download_status(res.status().as_u16())?;
        let rev = revision(res.headers().get("ETag").and_then(|h| h.to_str().ok()))?;
        match (res.status().as_u16(), rev) {
            (204, 0) => Ok(Some(Head {
                rev,
                info: Info::default(),
                bytes: vec![],
            })),
            (200, 1..) => {
                let total = res.body().content_length();
                let bytes = read_snapshot(res.body_mut().as_reader(), total, report)?;
                if !crate::vault::has_vault_header(&bytes) {
                    return Err("无法识别保管库格式，文件未被更改。");
                }
                let info = Info {
                    rev,
                    modified: res
                        .headers()
                        .get("x-upass-modified")
                        .and_then(|v| v.to_str().ok()?.parse().ok()),
                    needs_count: res.headers().contains_key("x-upass-needs-count"),
                    ..Default::default()
                };
                Ok(Some(Head { rev, info, bytes }))
            }
            _ => Err(BAD_RESPONSE),
        }
    }
    fn backfill(&self, info: Info) -> Result<()> {
        let res = self
            .agent
            .post(&self.endpoint)
            .header("Authorization", format!("Bearer {}", *self.token))
            .header("X-Upass-Revision", info.rev.to_string())
            .header("X-Upass-Items", info.delta.total.to_string())
            .send_empty()
            .map_err(|_| NET)?;
        if res.status().as_u16() != 204
            || revision(res.headers().get("ETag").and_then(|h| h.to_str().ok()))? != info.rev
        {
            return Err(BAD_RESPONSE);
        }
        Ok(())
    }
    async fn finish_count(self, st: Store, info: Info) {
        if !info.needs_count {
            return;
        }
        let ticket = Ticket::capture(st);
        let ok = matches!(blocking(move || self.backfill(info)).await, Ok(Ok(())));
        if ticket.valid(st) && !ok {
            st.say(if english() {
                "Vault synced, but the server count was not updated. Retry with write access."
            } else {
                "保管库已同步，但记录数补报失败。请用有写入权限的设备重试。"
            });
        }
    }
    fn push(&self, parent: u64, upload: Upload) -> Result<Head> {
        let Upload { bytes, delta } = upload;
        let res = self
            .agent
            .put(&self.endpoint)
            .header("X-Upass-Items", delta.total.to_string())
            .header("Authorization", format!("Bearer {}", *self.token))
            .header("If-Match", format!("\"{parent}\""))
            .content_type("application/octet-stream")
            .send(bytes.as_slice())
            .map_err(|_| NET)?;
        if res.status().as_u16() == 403 {
            return Err("此令牌无发布权限；本机更改已保留。");
        }
        if res.status().as_u16() == 409 {
            return Err("Server changed during sync. Sync again to review; your edits were kept.");
        }
        let rev = revision(res.headers().get("ETag").and_then(|h| h.to_str().ok()))?;
        if res.status().as_u16() != 204 || Some(rev) != parent.checked_add(1) {
            return Err(NET);
        }
        let info = Info {
            rev,
            modified: res
                .headers()
                .get("x-upass-modified")
                .and_then(|v| v.to_str().ok()?.parse().ok()),
            delta,
            needs_count: false,
        };
        Ok(Head { rev, info, bytes })
    }
}
const MAX_SNAPSHOT: usize = 16 * 1024 * 1024;
fn read_snapshot(
    mut reader: impl Read,
    total: Option<u64>,
    mut report: impl FnMut(usize, Option<u64>),
) -> Result<Vec<u8>> {
    if total.is_some_and(|n| n > MAX_SNAPSHOT as u64) {
        return Err(TOO_LARGE);
    }
    let mut bytes = Vec::with_capacity(total.unwrap_or(0) as usize);
    let mut chunk = [0; 32 * 1024];
    report(0, total);
    loop {
        let n = match reader.read(&mut chunk) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => return Err(TIMED_OUT),
            Err(_) => return Err(INCOMPLETE),
        };
        if n == 0 {
            break;
        }
        if bytes.len() + n > MAX_SNAPSHOT {
            return Err(TOO_LARGE);
        }
        bytes.extend_from_slice(&chunk[..n]);
        report(bytes.len(), total);
    }
    if total.is_some_and(|n| n != bytes.len() as u64) {
        return Err(INCOMPLETE);
    }
    Ok(bytes)
}

#[derive(Clone, Copy, PartialEq)]
enum Download {
    Connecting,
    Receiving(usize, Option<u64>),
}
impl Download {
    fn description(self) -> String {
        let size = |n: u64| {
            if n < 1024 {
                format!("{n} B")
            } else {
                format!("{:.1} KiB", n as f64 / 1024.)
            }
        };
        match self {
            Self::Connecting => tr("正在连接服务器…").into(),
            Self::Receiving(n, Some(total)) if total > 0 => format!(
                "{} {} / {}（{}%）",
                tr("已下载"),
                size(n as u64),
                size(total),
                self.percent().unwrap()
            ),
            Self::Receiving(n, _) => format!("{} {}", tr("已下载"), size(n as u64)),
        }
    }
    fn percent(self) -> Option<u64> {
        match self {
            Self::Receiving(n, Some(total)) if total > 0 => Some(100 * n as u64 / total),
            _ => None,
        }
    }
}
fn download_meter(latest: Arc<Mutex<Download>>) -> View {
    let state = signal(*latest.lock().unwrap());
    // Only sample while this meter is mounted. Completion never waits for a timer tick.
    set_interval(Duration::from_millis(100), move || {
        state.set(*latest.lock().unwrap())
    });
    view()
        .gap_1()
        .child(
            nsh_base::progress()
                .accessibility_label(tr("下载加密快照"))
                .indeterminate(Prop::bind(move || state.get().percent().is_none()))
                .value(Prop::bind(move || {
                    state.get().percent().unwrap_or(0) as f32
                }))
                .indicator_class(Prop::bind(move || {
                    state.get().percent().is_none().then(|| {
                        SharedString::from(if reduce_motion() {
                            "w-1/4"
                        } else {
                            "w-1/4 animate-pulse"
                        })
                    })
                }))
                .track_style(|s| s.h(px(5.)).w_full().bg(LINE).rounded(px(3.)))
                .indicator_style(|s| s.h_full().bg(GREEN).rounded(px(3.))),
        )
        .child(label(move || state.get().description(), 13., MUTED))
}
fn revision(header: Option<&str>) -> Result<u64> {
    header
        .and_then(|s| s.strip_prefix('"')?.strip_suffix('"')?.parse().ok())
        .ok_or(BAD_RESPONSE)
}

// Serialize manual and timed requests even when their initiating view is closed.
struct Work(Signal<bool>);
impl Work {
    fn start(st: Store) -> Option<Self> {
        if st.sync_work.get_untracked() {
            return None;
        }
        st.sync_work.set(true);
        Some(Self(st.sync_work))
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        self.0.try_set(false);
    }
}
fn idle_view(st: Store) -> bool {
    st.page.get_untracked() == crate::state::Page::Browse
        && st.inspector.get_untracked() == crate::state::Inspector::Detail
        && !st.quick.get_untracked()
        && lifecycle() != nsh_core::platform::Lifecycle::Background
}
pub(crate) fn automatic_tick(st: Store) {
    let stamp = Ticket::capture(st);
    if !idle_view(st) || !stamp.valid(st) || st.sync_work.get_untracked() {
        return;
    }
    let Some(mut p) = st
        .read(|s| s.load_pairing().ok().flatten())
        .filter(|p| p.automatic)
    else {
        return;
    };
    let Ok(remote) = Remote::new(p.endpoint.clone(), p.token.to_string()) else {
        return;
    };
    let clean = st.read(|s| s.clean_revision(&p.endpoint).ok().flatten());
    let Some(work) = Work::start(st) else { return };
    spawn(async move {
        let _work = work;
        let result = async {
            let (remote, head) = blocking(move || {
                let h = remote.get_if_changed(clean, |_, _| {})?;
                Ok::<_, &'static str>((remote, h))
            })
            .await
            .map_err(|_| NET)??;
            let Some(head) = head else {
                if stamp.valid(st) {
                    st.sync_status.set("上次同步成功".into());
                }
                return Ok(());
            };
            if !stamp.valid(st) || !idle_view(st) {
                return Ok(());
            }
            st.sync_status.set("同步失败 · 请重试".into());
            let mut next = None;
            if !st.change(|s| {
                next = Some(s.reconcile(&p.endpoint, head)?);
                Ok(())
            }) {
                return Ok(());
            }
            match next.unwrap() {
                Step::Done(info) => {
                    report(st, info, false);
                    st.say(&st.sync_summary.get_untracked());
                    remote.finish_count(st, info).await;
                }
                Step::Push(parent, bytes) => {
                    let stamp = Ticket::capture(st);
                    let head = blocking(move || remote.push(parent, bytes))
                        .await
                        .map_err(|_| NET)??;
                    if stamp.valid(st) && st.change(|s| s.remember(&p.endpoint, &head)) {
                        report(st, head.info, true);
                        st.say(&st.sync_summary.get_untracked());
                    }
                }
                Step::Merge(_) => {
                    st.sync_status.set("同步冲突 · 请核对".into());
                    p.automatic = false;
                    if st.change(|s| s.save_pairing(&p)) {
                        st.say("同步有分歧，自动同步已关闭。请在保管库同步中核对。");
                    }
                }
            }
            Ok::<_, &'static str>(())
        }
        .await;
        if let Err(e) = result
            && stamp.valid(st)
        {
            st.sync_status.set("同步失败 · 请重试".into());
            st.say(e)
        }
    });
}

pub(crate) fn tools(st: Store) -> View {
    let loaded = st.read(|s| Some(s.load_pairing())).unwrap_or(Ok(None));
    let load_failed = signal(loaded.is_err());
    let saved = signal_with(loaded.ok().flatten().map(Rc::new), SignalEquals::Never);
    let url = signal(String::new());
    let paired = signal_with(None::<Rc<Pairing>>, SignalEquals::Never);
    let busy = signal(false);
    type Review = (Ticket, String, Rc<Merge>);
    let pending = signal_with(None::<Review>, SignalEquals::Never);
    let review = dynamic(move || {
        let Some((stamp, endpoint, plan)) = pending.get() else {
            return view();
        };
        let rows = plan.descriptions(english());
        let choices = signal(vec![None::<bool>; rows.len()]);
        let mut panel = view().gap_2().child(label("Both devices changed. Independent edits will be combined. Choose one complete entry for each conflict; values stay on this device.",14.,ALERT));
        for (i, text) in rows.into_iter().enumerate() {
            panel = panel.child(label(text, 13., INK)).child(
                row()
                    .child(action(
                        move || {
                            if choices.with(|v| v[i] == Some(false)) {
                                tr("✓ Local")
                            } else {
                                tr("Local")
                            }
                        },
                        false,
                        move || choices.update(|v| v[i] = Some(false)),
                    ))
                    .child(action(
                        move || {
                            if choices.with(|v| v[i] == Some(true)) {
                                tr("✓ Server")
                            } else {
                                tr("Server")
                            }
                        },
                        false,
                        move || choices.update(|v| v[i] = Some(true)),
                    )),
            );
        }
        panel
            .child(action("Apply merge locally", true, move || {
                if !stamp.valid(st) {
                    pending.try_set(None);
                    return;
                }
                let Some(picks) = choices
                    .get_untracked()
                    .into_iter()
                    .collect::<Option<Vec<_>>>()
                else {
                    st.say("Choose a side for every conflict.");
                    return;
                };
                if st.change(|s| s.apply_merge(&endpoint, &plan, &picks)) {
                    pending.set(None);
                    st.say("Merge saved locally. Review your vault, then sync again to publish.");
                }
            }))
            .child(action("Cancel merge", false, move || pending.set(None)))
    });
    let run = move || {
        if busy.get_untracked() {
            return;
        }
        let stamp = Ticket::capture(st);
        if !stamp.valid(st) {
            return;
        }
        let previous = saved.get_untracked();
        let connection = match previous.clone().or_else(|| paired.get_untracked()) {
            Some(p) => Remote::new(p.endpoint.clone(), p.token.to_string()),
            None => url.with_untracked(|s| pair::direct(s)),
        };
        let remote = match connection {
            Ok(r) => r,
            Err(e) => {
                st.say(e);
                return;
            }
        };
        let Some(work) = Work::start(st) else {
            st.say("正在同步，请稍后重试。");
            return;
        };
        pending.set(None);
        busy.set(true);
        spawn(async move {
            let _work = work;
            let result = blocking(move || {
                let h = remote.get()?;
                Ok::<_, &'static str>((remote, h))
            })
            .await;
            if !busy.try_set(false) || !stamp.valid(st) {
                return;
            }
            st.sync_status.set("同步失败 · 请重试".into());
            let (remote, head) = match result {
                Ok(Ok(v)) => v,
                Ok(Err(e)) => {
                    st.say(e);
                    return;
                }
                Err(_) => {
                    st.say(NET);
                    return;
                }
            };
            let mut step = None;
            if !st.change(|s| {
                step = Some(s.reconcile(&remote.endpoint, head)?);
                Ok(())
            }) {
                return;
            }
            let had_pairing = previous.is_some();
            let remember_connection = move |connection: Pairing| {
                if had_pairing {
                    return Ok(());
                }
                st.read(|s| Some(s.save_pairing(&connection)))
                    .unwrap_or(Err(SAVE_ERROR))?;
                #[cfg(target_os = "macos")]
                let _ = crate::local_names::remember(
                    &connection.endpoint,
                    &st.vault_name.get_untracked(),
                );
                saved.set(Some(Rc::new(connection)));
                url.set(String::new());
                paired.set(None);
                load_failed.set(false);
                Ok(())
            };
            match step.unwrap() {
                Step::Done(info) => {
                    report(st, info, false);
                    let pair = Pairing {
                        endpoint: remote.endpoint.clone(),
                        token: remote.token.clone(),
                        automatic: false,
                    };
                    st.say(
                        remember_connection(pair)
                            .err()
                            .unwrap_or("Vault is up to date."),
                    );
                    remote.finish_count(st, info).await;
                }
                Step::Merge(plan) => {
                    st.sync_status.set("同步冲突 · 请核对".into());
                    if let Some(p) = previous.as_ref().filter(|p| p.automatic) {
                        let mut paused = (**p).clone();
                        paused.automatic = false;
                        if !st.change(|s| s.save_pairing(&paused)) {
                            return;
                        }
                        saved.set(Some(Rc::new(paused)));
                    }
                    pending.set(Some((
                        Ticket::capture(st),
                        remote.endpoint.clone(),
                        Rc::from(plan),
                    )));
                    if let Err(e) = remember_connection(remote.into_pairing()) {
                        st.say(e);
                    }
                }
                Step::Push(parent, bytes) => {
                    let stamp = Ticket::capture(st);
                    busy.set(true);
                    let result = blocking(move || {
                        let head = remote.push(parent, bytes)?;
                        Ok::<_, &'static str>((remote.into_pairing(), head))
                    })
                    .await;
                    if !busy.try_set(false) || !stamp.valid(st) {
                        return;
                    }
                    match result {
                        Ok(Ok((connection, head))) => {
                            if st.change(|s| s.remember(&connection.endpoint, &head)) {
                                report(st, head.info, true);
                                st.say(
                                    remember_connection(connection)
                                        .err()
                                        .unwrap_or("Encrypted snapshot uploaded."),
                                );
                            }
                        }
                        Ok(Err(e)) => st.say(e),
                        Err(_) => st.say(NET),
                    }
                }
            }
        });
    };
    let pairing = dynamic(move || match saved.get() {
        None => view()
            .gap_2()
            .child(label(
                if load_failed.get() {
                    LOAD_ERROR
                } else {
                    "粘贴完整同步链接，成功后将在本机加密保存。"
                },
                14.,
                MUTED,
            ))
            .child(pair::join(st, None, url, paired, busy, st.message)),
        Some(p) => view()
            .gap_2()
            .child(named(
                "Saved on this device",
                label(p.endpoint.clone(), 14., INK),
            ))
            .child(action(
                if p.automatic {
                    "关闭自动同步"
                } else {
                    "启用自动同步（浏览时每分钟）"
                },
                false,
                move || {
                    if st.sync_work.get_untracked()
                        || pending.with_untracked(Option::is_some)
                        || !Ticket::capture(st).valid(st)
                    {
                        return;
                    }
                    let mut next = (*p).clone();
                    next.automatic = !next.automatic;
                    if st.change(|s| s.save_pairing(&next)) {
                        saved.set(Some(Rc::new(next)))
                    }
                },
            ))
            .child(action("Forget connection", false, move || {
                if st.sync_work.get_untracked()
                    || busy.get_untracked()
                    || !Ticket::capture(st).valid(st)
                {
                    return;
                }
                if st.change(|s| s.forget_pairing()) {
                    st.sync_summary.set(String::new());
                    st.sync_status.set(String::new());
                    pending.set(None);
                    url.set(String::new());
                    paired.set(None);
                    saved.set(None);
                    st.say("Connection forgotten on this device.");
                }
            })),
    });
    card()
        .child(title("Encrypted server sync", 17.))
        .child(pairing)
        .child(
            action(
                move || tr(if busy.get() { "Syncing…" } else { "Sync now" }),
                true,
                run,
            )
            .disabled(Prop::bind(move || {
                busy.get() || url.with(|s| pair::is_invite(s))
            })),
        )
        .child(when(
            move || {
                !st.sync_work.get()
                    && st.sync_status.get() == "上次同步成功"
                    && !st.sync_summary.get().is_empty()
            },
            move || label(move || st.sync_summary.get(), 14., GREEN),
        ))
        .child(review)
}

/// Bootstrap without a file picker on phones. Never write over an existing vault.
pub(crate) fn restore(st: Store, shown: Signal<bool>) -> View {
    let err = signal(String::new());
    let snapshot = signal_with(None::<Rc<(Pairing, Head)>>, SignalEquals::Never);
    // Capture the lock generation per button press, not when entering the wizard:
    // copying pairing details from another app can advance the generation before the first tap.
    let current = move |epoch| {
        shown.get_untracked()
            && st.epoch.get_untracked() == epoch
            && st.session.with_untracked(Option::is_none)
            && lifecycle() != nsh_core::platform::Lifecycle::Background
    };
    let url = signal(String::new());
    let busy = signal(false);
    let paired = signal_with(None::<Rc<Pairing>>, SignalEquals::Never);
    let meter = signal_with(None::<Arc<Mutex<Download>>>, SignalEquals::Never);
    let stopped_at = signal(None::<Download>);
    let connect = move || {
        if busy.get_untracked() {
            return;
        }
        dismiss_keyboard();
        stopped_at.set(None);
        let epoch = st.epoch.get_untracked();
        let target = match paired.get_untracked() {
            Some(p) => Remote::new(p.endpoint.clone(), p.token.to_string()),
            None => url.with_untracked(|s| pair::direct(s)),
        };
        let remote = match target {
            Ok(r) => r,
            Err(e) => {
                err.set(e.into());
                return;
            }
        };
        busy.set(true);
        err.set(String::new());
        let latest = Arc::new(Mutex::new(Download::Connecting));
        meter.set(Some(latest.clone()));
        spawn(async move {
            let result = blocking(move || {
                let head = remote.get_reporting(|bytes, total| {
                    *latest.lock().unwrap() = Download::Receiving(bytes, total)
                })?;
                if head.rev == 0 {
                    return Err("The server slot is empty.");
                }
                Ok((remote.into_pairing(), head))
            })
            .await;
            if !busy.try_set(false) {
                return;
            }
            let last = meter.get_untracked().map(|s| *s.lock().unwrap());
            meter.set(None);
            stopped_at.set(last.filter(|p| matches!(p, Download::Receiving(..))));
            if !current(epoch) {
                err.set(INTERRUPTED.into());
                return;
            }
            match result.map_err(|_| NET).and_then(|r| r) {
                Ok(pair) => {
                    url.set(String::new());
                    paired.set(None);
                    snapshot.set(Some(Rc::new(pair)));
                }
                Err(e) => err.set(e.into()),
            }
        });
    };
    view()
        .w_full()
        .max_w(px(430.))
        .gap_3()
        .child(title("从同步服务器恢复…", 24.))
        .child(dynamic(move || {
            let Some(pair) = snapshot.get() else {
                return view()
                    .gap_3()
                    .child(label(
                        "1 / 2  连接服务器并下载加密快照。此步骤不会打开保管库。",
                        14.,
                        MUTED,
                    ))
                    .child(pair::join(st, Some(shown), url, paired, busy, err))
                    .child(when(
                        move || !err.get().is_empty(),
                        move || {
                            view()
                                .gap_1()
                                .child(title("下载失败", 17.))
                                .child(label(move || tr(&err.get()).to_owned(), 14., ALERT))
                                .child(when(
                                    move || stopped_at.get().is_some(),
                                    move || {
                                        label(
                                            move || {
                                                stopped_at
                                                    .get()
                                                    .map(Download::description)
                                                    .unwrap_or_default()
                                            },
                                            13.,
                                            MUTED,
                                        )
                                    },
                                ))
                        },
                    ))
                    .child(
                        action(
                            move || {
                                tr(if busy.get() {
                                    "正在下载…"
                                } else if !err.get().is_empty() {
                                    "重试下载"
                                } else {
                                    "下载加密快照"
                                })
                            },
                            true,
                            connect,
                        )
                        .disabled(Prop::bind(move || {
                            busy.get() || url.with(|s| pair::is_invite(s))
                        }))
                        .style_with(move |s| if busy.get() { s.opacity(0.55) } else { s }),
                    )
                    .child(dynamic(move || {
                        meter.get().map(download_meter).unwrap_or_else(view)
                    }));
            };
            let pass = signal(String::new());
            let default_name = st.vault_name.get_untracked();
            let name = signal(
                if st.root.with_untracked(|r| {
                    r.as_ref()
                        .ok()
                        .and_then(|r| crate::library::path(r, &default_name).ok())
                        .is_some_and(|p| !crate::vault::exists(&p))
                }) {
                    default_name
                } else {
                    String::new()
                },
            );
            let count = pair.1.bytes.len();
            let completed = Download::Receiving(count, Some(count as u64));
            let submit = Rc::new(move || {
                if busy.get_untracked() {
                    return;
                }
                let password = Zeroizing::new(pass.get_untracked());
                if password.is_empty() {
                    err.set("请输入原保管库的主密码。".into());
                    return;
                }
                let local = name.get_untracked().trim().to_owned();
                let path = match st
                    .root
                    .get_untracked()
                    .and_then(|r| crate::library::path(&r, &local))
                {
                    Ok(d) if !crate::vault::exists(&d) => d,
                    Ok(_) => {
                        err.set("此名称已有保管库，请换一个本地名称。".into());
                        return;
                    }
                    Err(e) => {
                        err.set(e.into());
                        return;
                    }
                };
                dismiss_keyboard();
                let epoch = st.epoch.get_untracked();
                busy.set(true);
                err.set(String::new());
                let pair = pair.clone();
                let bytes = pair.1.bytes.clone();
                spawn(async move {
                    let verified =
                        blocking(move || crate::vault::VerifiedSnapshot::verify(bytes, &password))
                            .await;
                    if !busy.try_set(false) {
                        return;
                    }
                    if !current(epoch) {
                        err.set(INTERRUPTED.into());
                        return;
                    }
                    match verified
                        .map_err(|_| NET)
                        .and_then(|r| r)
                        .and_then(|v| v.install(&path))
                    {
                        Ok(s) => {
                            let saved = s
                                .remember(&pair.0.endpoint, &pair.1)
                                .and_then(|()| s.save_pairing(&pair.0));
                            pass.set(String::new());
                            st.vault_name.set(local);
                            st.begin(s);
                            if let Err(e) = saved {
                                st.say(e);
                            }
                        }
                        Err(e) => err.set(e.into()),
                    }
                });
            });
            let enter = submit.clone();
            view()
                .gap_3()
                .child(title("快照下载成功", 19.))
                .child(label(move || completed.description(), 14., GREEN))
                .child(label(
                    "2 / 2  快照已下载。使用原库主密码在本机解密，不会覆盖已有库。",
                    14.,
                    MUTED,
                ))
                .child(named("新保管库名称", field("例如：工作资料", name, false)))
                .child(named(
                    "原库主密码",
                    master_field("输入主密码", pass, false, move || enter()),
                ))
                .child(action(
                    move || {
                        tr(if busy.get() {
                            "正在解锁…"
                        } else {
                            "验证并恢复"
                        })
                    },
                    true,
                    move || submit(),
                ))
                .child(when(
                    move || !err.get().is_empty(),
                    move || label(move || tr(&err.get()).to_owned(), 14., ALERT),
                ))
        }))
        .child(action(
            "返回",
            false,
            escape_action(move || shown.set(false)),
        ))
}
