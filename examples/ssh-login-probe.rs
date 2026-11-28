// Non-shipping QA binary. Exercise the real Store, broker, launcher and askpass roles
// in one executable (production requires that both peers have the same binary).
#[link(name = "upass_privacy", kind = "static")]
unsafe extern "C" {}
include!("../src/lib.rs");
#[component]
fn SshProbe() -> impl IntoElement {
    let st = Store::new();
    privacy::start();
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
