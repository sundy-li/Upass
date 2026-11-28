#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Use nsh run or nsh package to build the native host for this target.");
}
#[cfg(target_os = "macos")]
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
