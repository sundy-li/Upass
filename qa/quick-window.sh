#!/bin/bash
# Run a foreground regular macOS app (not the NSH background test host).
# Only its own AppKit views are driven. Its vault and preferences live in a fresh HOME.
set -euo pipefail
cd "$(dirname "$0")/.."
qa=$(mktemp -d "${TMPDIR:-/tmp}/upass-quick.XXXXXXXX")
printf 'QA HOME / demo screenshots: %s\n' "$qa"
mkdir -p "$qa/Library/Application Support/Upass"
printf '%s' '{"hotkey":"ctrl+alt+shift+8","mode":"light","light":"solarized"}' > "$qa/Library/Application Support/Upass/preferences.json"
xcrun clang -fobjc-arc -fblocks -c qa/quick-window.m -o "$qa/probe.o"
cargo rustc --locked --release --example quick-window-probe -- -C "link-arg=$qa/probe.o"
bin=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import sys,json; print(json.load(sys.stdin)["target_directory"])')/release/examples/quick-window-probe
HOME="$qa" "$bin"
