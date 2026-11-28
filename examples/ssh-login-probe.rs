// Non-shipping QA binary. Exercise the real Store, broker, launcher and askpass roles
// in one executable (production requires that both peers have the same binary).
#[link(name = "upass_bio", kind = "static")]
#[link(name = "upass_privacy", kind = "static")]
unsafe extern "C" {}
include!("../src/lib.rs");
#[component]
fn SshProbe() -> impl IntoElement {
    let st = Store::new();
    privacy::start();
    if std::env::var_os("UPASS_TEST_AGENT").is_some() {
        let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
        let pass = "isolated test master password";
        let dir = home.join("agent-vault");
        let mut session = vault::Session::create(&dir, pass).unwrap();
        let mut e = model::Entry::blank(model::Kind::SshKey);
        e.title = "Imported agent fixture".into();
        let id = e.id;
        session.transact(|r| r.put(e)).unwrap();
        let seed =
            ssh::private_key::read_seed(&home.join("fixture-ed25519"), "fixture-only").unwrap();
        session.store_agent_seed(id, &seed).unwrap();
        let line = key_agent::public(
            &session
                .data
                .get(id)
                .unwrap()
                .agent_key
                .as_ref()
                .unwrap()
                .public,
        );
        let trusted = std::fs::read_to_string(home.join("agent.pub")).unwrap();
        assert_eq!(
            trusted
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" "),
            line
        );
        st.begin(session);
        st.set_pref(|p| p.ssh_agent = true);
        st.refresh_agent();
        let prompts = std::cell::Cell::new(0);
        set_interval(Duration::from_millis(25), move || {
            if home.join("lock-now").is_file() {
                st.lock();
                std::fs::remove_file(home.join("lock-now")).unwrap();
                return;
            }
            if home.join("unlock-now").is_file() {
                st.begin(vault::Session::unlock(&dir, pass).unwrap());
                std::fs::remove_file(home.join("unlock-now")).unwrap();
            }
            if let Some(a) = st.agent.get_untracked() {
                a.poll(st);
            }
            if let Some(p) = st.agent_prompt.get_untracked() {
                let n = prompts.get() + 1;
                prompts.set(n);
                std::fs::write(home.join("prompts"), n.to_string()).unwrap();
                if n == 1 {
                    key_agent::deny(st, &p)
                } else {
                    use ssh_login::approval::Choice;
                    key_agent::approve(
                        st,
                        &p,
                        pass,
                        match n {
                            2 => Choice::Once,
                            3 => Choice::Hours(2),
                            _ => Choice::Lock,
                        },
                    )
                }
            }
        });
        return view();
    }
    if std::env::var_os("UPASS_TEST_APPROVAL").is_some() {
        use ssh_login::approval::{self, Broker, Choice};
        let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
        let dir = home.join("approval-vault");
        let pass = "isolated approval fixture";
        let mut session = vault::Session::create(&dir, pass).unwrap();
        let mut e = model::Entry::blank(model::Kind::Server);
        e.account = "qa".into();
        e.title = "Password fixture".into();
        e.extra = format!("127.0.0.1:{}", std::env::var("UPASS_TEST_PORT").unwrap());
        e.secret = "synthetic-ssh-fixture".into();
        session.transact(|r| r.put(e)).unwrap();
        drop(session);
        let b = std::rc::Rc::new(Broker::start().unwrap());
        st.password_broker.set(Some(b.clone()));
        let n = std::cell::Cell::new(0);
        set_interval(Duration::from_millis(25), move || {
            if home.join("relock").is_file() {
                st.lock();
                std::fs::remove_file(home.join("relock")).unwrap();
            }
            b.poll(st);
            if let Some(g) = st.ssh_grant.get_untracked()
                && g.poll(st)
            {
                st.ssh_grant.set(None);
            }
            if let Some(p) = st.password_prompt.get_untracked() {
                n.set(n.get() + 1);
                std::fs::write(home.join("count"), n.get().to_string()).unwrap();
                if n.get() == 1 {
                    approval::deny(st, &p)
                } else {
                    let session = st
                        .session
                        .with_untracked(Option::is_none)
                        .then(|| vault::Session::unlock(&dir, pass).unwrap());
                    assert!(approval::approve(
                        st,
                        &p,
                        match n.get() {
                            2 => Choice::Once,
                            3 => Choice::Hours(2),
                            _ => Choice::Lock,
                        },
                        session
                    ));
                }
            }
        });
        return view();
    }
    st.begin(vault::Session::demo());
    let port = std::env::var("UPASS_TEST_PORT").unwrap();
    let mut e = model::Entry::blank(model::Kind::Server);
    e.title = "fixture".into();
    e.account = "qa".into();
    e.extra = format!("127.0.0.1:{port}");
    e.secret = "synthetic-ssh-fixture".into();
    assert!(st.mutate(|r| r.put(e.clone())));
    let g = ssh_login::Grant::arm(st, &e).unwrap();
    st.ssh_grant.set(Some(std::rc::Rc::new(g)));
    set_interval(Duration::from_millis(30), move || {
        if let Some(g) = st.ssh_grant.get_untracked()
            && g.poll(st)
        {
            st.ssh_grant.set(None);
        }
    });
    view()
}
fn main() -> std::process::ExitCode {
    let config = std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join(".ssh/config");
    if let Some(code) = ssh_login::cli_with_config(Some(&config)) {
        return code;
    }
    let home = std::env::var("HOME").unwrap();
    assert!(
        home.starts_with("/tmp/upass-ssh-qa.")
            && std::path::Path::new(&home).join("fixture").is_file()
    );
    nsh_platform_macos::run_app(
        nsh_platform_macos::AppSource::Rust(nsh_platform_macos::Root::of::<SshProbe>()),
        nsh_platform_macos::AppOptions {
            title: "Upass SSH QA".into(),
            app_id: "app.upass.ssh-qa".into(),
            background: true,
            ..Default::default()
        },
    )
}
