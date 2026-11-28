fn main() {
    println!("cargo:rerun-if-changed=native/privacy.m");
    println!("cargo:rerun-if-changed=native/recorder.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new()
            .file("native/privacy.m")
            .file("native/recorder.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("upass_privacy");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}
