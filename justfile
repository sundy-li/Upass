# List the available project commands.
default:
    @just --list

# Exercise the sync server's authorization, transactions and retention.
sync-test:
    cargo test --locked --release -p upass-server -p upass-cli

# Test two native clients against a temporary loopback HTTPS server.
sync-e2e:
    python3 qa/hosted-sync.py

# Check formatting, lint and run the desktop unit tests.
check:
    cargo fmt --all -- --check
    cargo clippy --locked --release --workspace --all-targets -- -D warnings
    cargo test --locked --release --workspace

# Exercise the native macOS UI with isolated demo vaults.
qa-macos:
    bash qa/run-macos.sh

# Validate the public website offline.
site-check:
    python3 qa/check-site.py

# Serve the website on loopback only.
site: site-check
    python3 -m http.server 8080 --bind 127.0.0.1 --directory site

# Build the Apple Silicon preview and update the fixed local delivery folder.
package-macos:
    bash scripts/package-macos.sh

# Build a Windows preview on a Windows host with MSVC.
package-windows:
    nsh package --target windows --out dist/windows

# Build an unsigned iOS device app and archive it on macOS.
package-ios:
    rustup target add aarch64-apple-ios
    nsh package --target ios --out dist/ios
    ditto -c -k --keepParent dist/ios/Upass.app dist/ios/Upass-ios-unsigned.zip

# Build a debug-signed Android APK (requires SDK 35 and NDK r27).
package-android:
    rustup target add aarch64-linux-android
    python3 scripts/package-android.py --debug

# Build a release-signed APK locally (set NSH_KEYSTORE_PASSWORD before invoking).
package-android-release keystore alias="upass-release":
    rustup target add aarch64-linux-android
    python3 scripts/package-android.py --keystore {{quote(keystore)}} --key-alias {{quote(alias)}}

# Check an existing package: macos, windows, ios or android.
verify target:
    python3 qa/check-package.py {{quote(target)}}

# Publish a preview from main only after all four CI packages pass.
release version:
    gh workflow run ci.yml --ref main -f release_version={{quote(version)}}
