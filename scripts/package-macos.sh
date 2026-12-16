#!/bin/bash
# NSH provides the .app layout and icns. Ship our locked Rust-only host rather
# than the generic runner: the delivered executable is the one cargo tests build.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -s) == Darwin ]] || { echo 'Build this preview on macOS.' >&2; exit 1; }
ai=${UPASS_LOCAL_AI:-0}
if [[ -z ${UPASS_LOCAL_AI:-} && $(uname -m) == arm64 ]]; then ai=1; fi
set -- --no-default-features
if [[ $ai == 1 ]]; then
  [[ $(uname -m) == arm64 ]] || { echo 'local-ai requires Apple Silicon.' >&2; exit 1; }
  set -- "$@" --features nsh-app-upass/local-ai
  export MLX_RS_METAL_PATH="$PWD/target/upass-metal-jit" MACOSX_DEPLOYMENT_TARGET=14.0 CMAKE_OSX_DEPLOYMENT_TARGET=14.0
  mkdir -p "$MLX_RS_METAL_PATH"
fi
if [[ ${UPASS_VAULT_V3:-0} == 1 ]]; then
  set -- "$@" --features nsh-app-upass/vault-v3
fi
if [[ ${UPASS_PQ_SIGNATURES:-0} == 1 ]]; then
  set -- "$@" --features nsh-app-upass/pq-signatures
elif [[ ${UPASS_PQ_SYNC:-0} == 1 ]]; then
  set -- "$@" --features nsh-app-upass/pq-sync
fi
cargo build --locked --release -p nsh-app-upass -p upass-cli --bins "$@"
stage=$(mktemp -d "${TMPDIR:-/tmp}/upass-kit.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
app=dist/Upass.app
builddir=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')
cp "$builddir/release/nsh-app-upass" "$stage/Upass"
nsh package --target macos --out dist
install -m 755 "$stage/Upass" "$app/Contents/MacOS/Upass"
plist="$app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c 'Set :CFBundleDevelopmentRegion zh_CN' "$plist"
/usr/libexec/PlistBuddy -c 'Add :LSApplicationCategoryType string public.app-category.utilities' "$plist" 2>/dev/null || /usr/libexec/PlistBuddy -c 'Set :LSApplicationCategoryType public.app-category.utilities' "$plist"
for unused in NSMicrophoneUsageDescription NSSpeechRecognitionUsageDescription; do
  /usr/libexec/PlistBuddy -c "Delete :$unused" "$plist" 2>/dev/null || :
done
if [[ $ai == 1 ]]; then
  install -m 644 "$MLX_RS_METAL_PATH/mlx.metallib" "$app/Contents/Resources/mlx.metallib"
else
  rm -f "$app/Contents/Resources/mlx.metallib"
fi
install -m 755 "$builddir/release/upass" "$stage/upass"
codesign --force --options runtime --sign - "$stage/upass"
cli_hash=$(codesign -dv --verbose=4 "$stage/upass" 2>&1 | awk -F= '/^CDHash=/{print $2}')
[[ $cli_hash =~ ^[0-9a-f]{40}$ ]]
/usr/libexec/PlistBuddy -c "Delete :UpassCLIHash" "$plist" 2>/dev/null || :
/usr/libexec/PlistBuddy -c "Add :UpassCLIHash string $cli_hash" "$plist"
codesign --force --options runtime --sign - "$app"
codesign --verify --strict --verbose=2 "$app"
arch=$(uname -m)
version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")
zip="Upass-$version-macOS-$arch.zip"
# Ship a standalone, movable folder. Never include runtime state, vault files,
# the source tree or Rust tooling in the distribution.
kit="$stage/Upass-$version"
mkdir -p "$kit/extension/icons"
ditto "$app" "$kit/Upass.app"
install -m 755 "$stage/upass" "$kit/upass"
install -m 644 docs/CLI.md "$kit/CLI.md"
for file in manifest.json popup.html popup.css popup.js background.js bridge.js trust.js site.js forms.js README.md; do
  install -m 644 "extension/$file" "$kit/extension/$file"
done
for size in 16 32 48 128; do install -m 644 "extension/icons/$size.png" "$kit/extension/icons/"; done
install -m 644 docs/START-HERE.txt "$kit/先读我.txt"
install -m 644 docs/START-HERE.en.txt "$kit/START-HERE.en.txt"
ditto -c -k --keepParent "$kit" "dist/$zip"
unzip -tq "dist/$zip"
(cd dist && shasum -a 256 "$zip" > "$zip.sha256" && shasum -a 256 -c "$zip.sha256")
# Publish weights independently from the app ZIP. The fixed local delivery also
# carries a sidecar so opting in works without a model hosting service.
if [[ $ai == 1 ]]; then
  install -m 644 models/field-label-v1.upmodel dist/field-label-v1.upmodel
  install -m 644 models/field-label-v1.upmodel "$kit/field-label-v1.upmodel"
fi
# Fixed delivery folder, preserving browser-managed files in extension/.
ditto "$kit" dist/Upass-0.1.9
if [[ $ai != 1 ]]; then
  rm -f dist/Upass-0.1.9/Upass.app/Contents/Resources/mlx.metallib
fi
# Provide the optional self-host kit locally without copying runtime DBs or tokens.
mkdir -p dist/Upass-0.1.9/server dist/Upass-0.1.9/docs
install -m 644 docs/HOSTED-OFFER.md dist/Upass-0.1.9/docs/HOSTED-OFFER.md
mkdir -p dist/Upass-0.1.9/{server/src,cli/src}
rm -f dist/Upass-0.1.9/server/{sync.py,upass-sync,Cargo.lock,src/main.rs,tests/sync.rs,.dockerignore}
for f in Cargo.toml Cargo.lock cli/Cargo.toml cli/src/{main,project,service}.rs; do
  install -m 644 "$f" "dist/Upass-0.1.9/$f"
done
for f in Cargo.toml src/lib.rs src/accounts.rs src/oidc.rs src/admin.rs src/admin.html src/admin.css src/admin.js src/manage.rs src/names.rs src/db.rs src/http.rs src/schema.sql Dockerfile Dockerfile.dockerignore compose.yaml Caddyfile upass-server.ini.example LICENSE README.md; do
  install -m 644 "server/$f" "dist/Upass-0.1.9/server/$f"
done
codesign --verify --strict dist/Upass-0.1.9/Upass.app
printf 'Ready: %s\n' dist/Upass-0.1.9/Upass.app "dist/$zip"
