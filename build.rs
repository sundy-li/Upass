fn main() {
    println!("cargo:rerun-if-changed=native/privacy.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new()
            .file("native/privacy.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("upass_privacy");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}
