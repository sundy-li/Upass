// Non-shipping QA binary. Exercise the real Store, broker, launcher and askpass roles
// in one executable (production requires that both peers have the same binary).
#[cfg(target_os = "macos")]
#[link(name = "upass_bio", kind = "static")]
unsafe extern "C" {}
#[cfg(target_os = "macos")]
#[link(name = "upass_privacy", kind = "static")]
unsafe extern "C" {}
#[cfg(target_os = "macos")]
include!("../src/lib.rs");
#[cfg(target_os = "macos")]
#[component]
fn SshProbe() -> impl IntoElement {
    let st = Store::new();
    privacy::start();
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    let pass = "isolated test master password";
    let dir = home.join("agent-vault");
    let mut session = vault::Session::create(&dir, pass).unwrap();
    let mut e = model::Entry::blank(model::Kind::SshKey);
    e.title = "Imported agent fixture".into();
    let id = e.id;
    session.transact(|r| r.put(e)).unwrap();
    let seed = ssh::private_key::read_seed(&home.join("fixture-ed25519"), "fixture-only").unwrap();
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
        if home.join("revoke-trust").is_file() {
            assert!(st.read(|s| s.clear_ssh_trust().is_ok()));
            std::fs::remove_file(home.join("revoke-trust")).unwrap();
        }
        if home.join("edit-note").is_file() {
            let mut note = model::Entry::blank(model::Kind::Note);
            note.title = "Unrelated fixture note".into();
            assert!(st.mutate(|r| r.put(note)));
            std::fs::remove_file(home.join("edit-note")).unwrap();
        }
        if let Some(a) = st.agent.get_untracked() {
            a.poll(st);
        }
        if let Some(p) = st.agent_prompt.get_untracked() {
            let n = prompts.get() + 1;
            prompts.set(n);
            std::fs::write(home.join("prompts"), n.to_string()).unwrap();
            if home.join("con-until-lock").is_file() {
                eprintln!(
                    "fixture-origin: {}",
                    p.detail().lines().next().unwrap_or_default()
                );
                key_agent::approve(st, &p, pass, key_agent::Choice::Lock);
            } else if n == 1 {
                key_agent::deny(st, &p)
            } else {
                use key_agent::Choice;
                key_agent::approve(
                    st,
                    &p,
                    pass,
                    match n {
                        2 => Choice::Once,
                        3 => Choice::Hours(2),
                        5 => Choice::TrustedDestination,
                        _ => Choice::Lock,
                    },
                )
            }
        }
    });
    view()
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("This AppKit QA probe requires macOS.");
}
#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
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
