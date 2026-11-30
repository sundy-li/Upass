//! Explicit user-initiated sync. The network worker owns ciphertext and a vault-scoped
//! bearer credential, never a Session. Apply responses only to the originating UI revision.
use crate::{
    model::Result,
    state::Store,
    transfer::Ticket,
    ui::*,
    vault::{
        Session,
        hosted::{Head, Merge, Step},
    },
};
use nsh_core::prelude::*;
use std::{path::PathBuf, rc::Rc, time::Duration};
use zeroize::Zeroizing;

#[cfg(test)]
mod tests;

const NET: &str = "Sync request failed. Check the HTTPS address, token and connection.";
struct Remote {
    agent: ureq::Agent,
    endpoint: String,
    token: Zeroizing<String>,
}
impl Remote {
    fn new(endpoint: String, token: String) -> Result<Self> {
        let token = Zeroizing::new(token);
        let u = url::Url::parse(endpoint.trim()).map_err(|_| NET)?;
        let id = u.path().strip_prefix("/v1/vaults/").ok_or(NET)?;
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
            || token.len() != 64
            || !hex(&token)
        {
            return Err(NET);
        }
        Ok(Self {
            agent: Self::agent(ureq::tls::TlsConfig::default()),
            endpoint: u.into(),
            token,
        })
    }
    fn agent(tls: ureq::tls::TlsConfig) -> ureq::Agent {
        ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(45)))
            .tls_config(tls)
            .build()
            .into()
    }
    fn get(&self) -> Result<Head> {
        let mut res = self
            .agent
            .get(&self.endpoint)
            .header("Authorization", format!("Bearer {}", *self.token))
            .call()
            .map_err(|_| NET)?;
        let rev = revision(res.headers().get("ETag").and_then(|h| h.to_str().ok()))?;
        match (res.status().as_u16(), rev) {
            (204, 0) => Ok(Head { rev, bytes: vec![] }),
            (200, 1..) => {
                let bytes = res
                    .body_mut()
                    .with_config()
                    .limit(16 * 1024 * 1024)
                    .read_to_vec()
                    .map_err(|_| NET)?;
                Ok(Head { rev, bytes })
            }
            _ => Err(NET),
        }
    }
    fn push(&self, parent: u64, bytes: Vec<u8>) -> Result<Head> {
        let res = self
            .agent
            .put(&self.endpoint)
            .header("Authorization", format!("Bearer {}", *self.token))
            .header("If-Match", format!("\"{parent}\""))
            .content_type("application/octet-stream")
            .send(bytes.as_slice())
            .map_err(|_| NET)?;
        if res.status().as_u16() == 409 {
            return Err("Server changed during sync. Sync again to review; your edits were kept.");
        }
        let rev = revision(res.headers().get("ETag").and_then(|h| h.to_str().ok()))?;
        if res.status().as_u16() != 204 || Some(rev) != parent.checked_add(1) {
            return Err(NET);
        }
        Ok(Head { rev, bytes })
    }
}
fn revision(header: Option<&str>) -> Result<u64> {
    header
        .and_then(|s| s.strip_prefix('"')?.strip_suffix('"')?.parse().ok())
        .ok_or(NET)
}
fn fields(url: Signal<String>, token: Signal<String>) -> View {
    view()
        .gap_1()
        .child(named(
            "Vault HTTPS URL",
            field("https://sync.example/v1/vaults/…", url, false),
        ))
        .child(named(
            "Sync token",
            field("Vault-scoped token", token, true),
        ))
}

pub(crate) fn tools(st: Store) -> View {
    let url = signal(String::new());
    let token = signal(String::new());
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
        let remote = match Remote::new(url.get_untracked(), token.get_untracked()) {
            Ok(r) => r,
            Err(e) => {
                st.say(e);
                return;
            }
        };
        pending.set(None);
        busy.set(true);
        spawn(async move {
            let result = blocking(move || {
                let h = remote.get()?;
                Ok::<_, &'static str>((remote, h))
            })
            .await;
            if !busy.try_set(false) || !stamp.valid(st) {
                return;
            }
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
            match step.unwrap() {
                Step::Done(m) => st.say(m),
                Step::Merge(plan) => {
                    pending.set(Some((Ticket::capture(st), remote.endpoint, Rc::from(plan))))
                }
                Step::Push(parent, bytes) => {
                    let stamp = Ticket::capture(st);
                    busy.set(true);
                    let result = blocking(move || {
                        let head = remote.push(parent, bytes)?;
                        Ok::<_, &'static str>((remote.endpoint, head))
                    })
                    .await;
                    if !busy.try_set(false) || !stamp.valid(st) {
                        return;
                    }
                    match result {
                        Ok(Ok((endpoint, head))) => {
                            if st.change(|s| s.remember(&endpoint, &head)) {
                                st.say("Encrypted snapshot uploaded.");
                            }
                        }
                        Ok(Err(e)) => st.say(e),
                        Err(_) => st.say(NET),
                    }
                }
            }
        });
    };
    card().child(title("Encrypted server sync",17.)).child(label("Optional. Only encrypted vault snapshots leave this device. Use the URL and separate token from your server administrator.",14.,MUTED)).child(fields(url,token)).child(action(move||tr(if busy.get(){"Syncing…"}else{"Sync now"}),true,run)).child(review)
}

/// Bootstrap without a file picker on phones. Never write over an existing vault.
pub(crate) fn restore(st: Store, dir: PathBuf, pass: Signal<String>, err: Signal<String>) -> View {
    let url = signal(String::new());
    let token = signal(String::new());
    let busy = signal(false);
    view()
        .child(fields(url, token))
        .child(action("Restore server vault", true, move || {
            if busy.get_untracked() {
                return;
            }
            let remote = match Remote::new(url.get_untracked(), token.get_untracked()) {
                Ok(r) => r,
                Err(e) => {
                    err.set(e.into());
                    return;
                }
            };
            let dir = dir.clone();
            let name = st.vault_name.get_untracked();
            let epoch = st.epoch.get_untracked();
            busy.set(true);
            spawn(async move {
                let result = blocking(move || {
                    let head = remote.get()?;
                    if head.rev == 0 {
                        return Err("The server slot is empty.");
                    }
                    Ok((remote.endpoint, head))
                })
                .await;
                if !busy.try_set(false)
                    || st.epoch.get_untracked() != epoch
                    || st.vault_name.get_untracked() != name
                    || st.session.with_untracked(Option::is_some)
                {
                    return;
                }
                let result =
                    result
                        .map_err(|_| NET)
                        .and_then(|r| r)
                        .and_then(|(endpoint, head)| {
                            let s = Session::restore_bytes(
                                &dir,
                                head.bytes.clone(),
                                &Zeroizing::new(pass.get_untracked()),
                            )?;
                            // If metadata cannot be written, identical ciphertext on the next sync safely rebinds it.
                            let remembered = s.remember(&endpoint, &head);
                            st.begin(s);
                            remembered
                        });
                if let Err(e) = result {
                    err.try_set(e.into());
                }
            });
        }))
}
