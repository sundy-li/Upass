#!/usr/bin/env bash
# Cross-build the NSH-generated Win32 Rust runner with MinGW. On Windows use
# `nsh package --target windows` for native MSVC packaging/icon embedding.
set -euo pipefail
cd "$(dirname "$0")/.."
triple=x86_64-pc-windows-gnu
nsh build
ws=.nsh/rust/Cargo.toml
package=nsh-app-nsh-app-upass-rust-windows
cargo build --locked --manifest-path "$ws" --release --target "$triple" -p "$package"
target=$(cargo metadata --manifest-path "$ws" --locked --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/Upass/nsh" dist/windows
x86_64-w64-mingw32-strip -o "$stage/Upass/Upass.exe" "$target/$triple/release/$package.exe"
python3 - "$stage/Upass/nsh/app.json" <<'PY'
from pathlib import Path
import json,sys
config=json.loads(Path('nsh.json').read_text())
Path(sys.argv[1]).write_text(json.dumps({k:config[k] for k in ('name','id','version','appearance','window')}))
PY
version=$(python3 -c 'import json; print(json.load(open("nsh.json"))["version"])')
archive="Upass-$version-windows-x64.zip"
(cd "$stage" && zip -qr "$archive" Upass)
unzip -tq "$stage/$archive"
mv "$stage/$archive" "dist/windows/$archive"
printf 'Ready: dist/windows/%s\n' "$archive"
