#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Use nsh run or nsh package to build the native host for this target.");
}
#[cfg(target_os = "macos")]
fn main() -> impl std::process::Termination {
    // Fail explicitly for terminals still using the retired password wrapper.
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--ssh"))
        || std::env::var_os("UPASS_SSH_NONCE").is_some()
    {
        eprintln!(
            "Upass：已移除 SSH 密码代填。请移除旧 Upass shell 函数，或直接使用 /usr/bin/ssh。"
        );
        return std::process::ExitCode::FAILURE;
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
