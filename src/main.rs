use nsh_platform_macos as platform;
fn main() -> impl std::process::Termination {
    if let Some(code) = nsh_app_upass::ssh_cli() {
        return code;
    }
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<nsh_app_upass::App>()),
        platform::AppOptions {
            title: "Upass".into(),
            app_id: "app.upass.desktop".into(),
            size: (1040, 700),
            ..Default::default()
        },
    )
}
