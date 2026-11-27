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
ditto -c -k --keepParent "$app" "dist/$zip"
(cd dist && shasum -a 256 "$zip" > "$zip.sha256")
printf 'Ready: %s\n' "$app" "dist/$zip"
