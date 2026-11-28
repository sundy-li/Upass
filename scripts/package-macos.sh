#!/bin/bash
# NSH provides the .app layout and icns. Ship our locked Rust-only host rather
# than the generic runner: the delivered executable is the one cargo tests build.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -s) == Darwin ]] || { echo 'Build this preview on macOS.' >&2; exit 1; }
cargo build --locked --release --bin nsh-app-upass
nsh package --target macos --out dist
app=dist/Upass.app
builddir=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')
install -m 755 "$builddir/release/nsh-app-upass" "$app/Contents/MacOS/Upass"
plist="$app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c 'Set :CFBundleDevelopmentRegion zh_CN' "$plist"
/usr/libexec/PlistBuddy -c 'Add :LSApplicationCategoryType string public.app-category.utilities' "$plist" 2>/dev/null || /usr/libexec/PlistBuddy -c 'Set :LSApplicationCategoryType public.app-category.utilities' "$plist"
for unused in NSMicrophoneUsageDescription NSSpeechRecognitionUsageDescription; do
  /usr/libexec/PlistBuddy -c "Delete :$unused" "$plist" 2>/dev/null || :
done
codesign --force --options runtime --sign - "$app"
codesign --verify --strict --verbose=2 "$app"
arch=$(uname -m)
version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")
zip="Upass-$version-macOS-$arch.zip"
# Ship a standalone, movable folder. Never include runtime state, vault files,
# the source tree or Rust tooling in the distribution.
stage=$(mktemp -d "${TMPDIR:-/tmp}/upass-kit.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
kit="$stage/Upass-$version"
mkdir -p "$kit/extension/icons"
ditto "$app" "$kit/Upass.app"
for file in manifest.json popup.html popup.css popup.js background.js bridge.js site.js forms.js README.md; do
  install -m 644 "extension/$file" "$kit/extension/$file"
done
for size in 16 32 48 128; do install -m 644 "extension/icons/$size.png" "$kit/extension/icons/"; done
install -m 644 docs/START-HERE.txt "$kit/先读我.txt"
install -m 644 docs/START-HERE.en.txt "$kit/START-HERE.en.txt"
ditto -c -k --keepParent "$kit" "dist/$zip"
unzip -tq "dist/$zip"
(cd dist && shasum -a 256 "$zip" > "$zip.sha256" && shasum -a 256 -c "$zip.sha256")
# Fixed delivery folder, preserving browser-managed files in extension/.
ditto "$kit" dist/Upass-0.1.9
codesign --verify --strict dist/Upass-0.1.9/Upass.app
printf 'Ready: %s\n' dist/Upass-0.1.9/Upass.app "dist/$zip"
