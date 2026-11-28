fn main() {
    println!("cargo:rerun-if-changed=native/privacy.m");
    println!("cargo:rerun-if-changed=native/recorder.m");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap();
    if os == "ios" || os == "macos" {
        apple_biometry(&os);
    }
    if os == "macos" {
        cc::Build::new()
            .file("native/privacy.m")
            .file("native/recorder.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("upass_privacy");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}

fn apple_biometry(os: &str) {
    use std::{env, path::PathBuf, process::Command};
    println!("cargo:rerun-if-changed=native/biometry.swift");
    let arch = if env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "aarch64" {
        "arm64"
    } else {
        "x86_64"
    };
    let sim = env::var("TARGET").unwrap().ends_with("-sim") || (os == "ios" && arch == "x86_64");
    let (sdk, version) = match (os, sim) {
        ("macos", _) => ("macosx", "macosx14.0"),
        (_, true) => ("iphonesimulator", "ios16.0-simulator"),
        _ => ("iphoneos", "ios16.0"),
    };
    let xcrun = |args: &[&str]| {
        let result = Command::new("xcrun")
            .args(args)
            .output()
            .expect("Xcode required");
        assert!(result.status.success());
        String::from_utf8(result.stdout).unwrap().trim().to_owned()
    };
    let sysroot = xcrun(&["--sdk", sdk, "--show-sdk-path"]);
    let swiftc = PathBuf::from(xcrun(&["--find", "swiftc"]));
    let toolchain = swiftc
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("lib/swift")
        .join(sdk);
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    assert!(
        Command::new(swiftc)
            .args([
                "-sdk",
                &sysroot,
                "-target",
                &format!("{arch}-apple-{version}"),
                "-O",
                "-parse-as-library",
                "-emit-library",
                "-static",
                "native/biometry.swift",
                "-o"
            ])
            .arg(out.join("libupass_bio.a"))
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-search=native={sysroot}/usr/lib/swift");
    println!("cargo:rustc-link-search=native={}", toolchain.display());
    println!("cargo:rustc-link-lib=static=upass_bio");
}
