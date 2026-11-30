# Build, test and package Upass

[Home](../../README.md) · [Simplified Chinese](../zh/build.md)

## Build from source

Use the Rust toolchain in [`rust-toolchain.toml`](../../rust-toolchain.toml), the **NSH 0.5.1** CLI, and the platform SDKs. Install [just](https://just.systems/) and run `just` from the repository root to list tasks.

| Target | Command | Output / prerequisites |
|---|---|---|
| macOS 14+ | `just package-macos` | Xcode. Produces `dist/Upass-0.1.9/Upass.app`, a versioned ZIP and its SHA-256. |
| Windows x64 | `just package-windows` | Run on Windows with MSVC Build Tools and Windows SDK; unpack `Upass.zip` and run `Upass.exe`. On a Unix host with MinGW-w64 and the `x86_64-pc-windows-gnu` Rust target, `scripts/package-windows-gnu.sh` makes a portable preview. |
| Android 11+, arm64 | `just package-android` | JDK, SDK Platform 35, build-tools 35.0.0 and NDK r27. Set `ANDROID_HOME` and `ANDROID_NDK_HOME`. Use the final APK in `dist/android/`, not the intermediate NSH APK (which lacks the biometric host). |
| iOS 16+, arm64 | `just package-ios` | Xcode. Produces an unsigned device app. Add `--sign "$IOS_SIGN_IDENTITY" --profile "$IOS_PROFILE"` for an installable IPA; the profile must cover `app.upass.desktop`. |

For an Apple Silicon iOS simulator, install the `aarch64-apple-ios-sim` Rust target and package with `--target ios-simulator`. It is not a substitute for a Secure Enclave hardware test. For an Android release APK, replace `--debug` with `--keystore /path/to/release.keystore --key-alias YOUR_ALIAS` and supply `NSH_KEYSTORE_PASSWORD` through the environment. Do not commit signing material; the script does not produce a Play Store AAB.

## GitHub Actions and local testing

The [workflow](../../.github/workflows/ci.yml) runs on pushes, pull requests and manual dispatch. Build jobs have read-only repository permissions and need no production signing secrets.

| Job | Automated checks | Preview artifact |
|---|---|---|
| macOS | Rust formatting, Clippy and unit tests; private-pasteboard and shortcut probes; AppKit UI, persistence and preferences; bundled extension matches source | Ad-hoc signed ZIP + SHA-256 |
| Windows x64 | Rust formatting, Clippy and unit tests; native MSVC package and ZIP contents | Portable ZIP |
| Android arm64 | Build and verify APK signature, biometric permission, Java host and native library | Debug-signed APK |
| iOS arm64 | Build the device app and verify its identifier, version and Face ID usage description | ZIP of unsigned `.app` |

Open **Actions → Test and package Upass → a run → Artifacts** to download `upass-<platform>-preview`. Artifacts are retained for 14 days. Ordinary runs do not publish. To publish a preview, update `Cargo.toml`, `Cargo.lock`, and the version/build in `nsh.json` on `main`, then run `just release 0.4.1` (substitute the new version). Only after all four packages pass does the release job create a prerelease and tag the tested commit. No store submission is performed. Temporary-vault tests cover wrong keys, cancellation, password rotation and vault isolation; a green build is not proof of successful fingerprint or Face ID authentication on a device.

```sh
just check
just qa-macos      # isolated persistence, UI and preferences
just verify macos  # verify the existing macOS package
just site-check    # validate both website languages
```

The package check also accepts `windows`, `android` (requires `ANDROID_HOME`) and `ios` (expects a ZIP containing the top-level `Upass.app/`, not an IPA). For implementation details see the [security design](../SECURITY.md) and [platform acceptance checklist](../PLATFORMS.md) (Chinese).
