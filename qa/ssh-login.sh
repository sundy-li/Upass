#!/bin/bash
# No remote systems, OS accounts, personal vaults, known_hosts or passwords touched.
set -euo pipefail
cd "$(dirname "$0")/.."
t=$(mktemp -d /tmp/upass-ssh-qa.XXXXXXXX); fixture=''; app=''
cleanup(){ [[ -z "$fixture" ]] || kill "$fixture" 2>/dev/null || :; [[ -z "$app" ]] || kill "$app" 2>/dev/null || :; rm -rf "$t"; }; trap cleanup EXIT
mkdir -p "$t/.ssh" "$t/go"; touch "$t/fixture"; cp qa/ssh-password-fixture.go "$t/go/main.go"
(cd "$t/go" && go mod init upass-qa && go get golang.org/x/crypto/ssh@v0.53.0 && go build -o "$t/server" .)
cargo build --offline --locked --release --example ssh-login-probe
bin=$(cargo metadata --offline --locked --no-deps --format-version 1 | python3 -c 'import sys,json; print(json.load(sys.stdin)["target_directory"])')/release/examples/ssh-login-probe
"$t/server" "$t" & fixture=$!
wait_file(){ for ((i=0;i<100;i++));do [[ -e "$1" ]] && return; sleep .05; done; return 1; }; wait_file "$t/port"; port=$(<"$t/port")
start(){ HOME="$t" UPASS_TEST_PORT="$port" "$bin" >"$t/app.log" 2>&1 & app=$!; wait_file "$t/.upass-ssh/agent.sock"; }
printf 'Host arch1\n Compression yes\n HostName 127.0.0.1\n User qa\n Port %s\nHost wrong-account\n HostName 127.0.0.1\n User other\n Port %s\n BatchMode yes\n UserKnownHostsFile %s/.ssh/known_hosts\n' "$port" "$port" "$t" > "$t/.ssh/config"
login(){ HOME="$t" "$bin" --ssh "${1:-arch1}" </dev/null; }
start
if login >"$t/out" 2>"$t/err"; then echo 'unexpected trust of unknown host'; exit 1; fi
grep -q 'Host key verification failed' "$t/err"
kill "$app"; wait "$app" || :; app=''; rm -f "$t/.upass-ssh/agent.sock"; cp "$t/fixture-pin" "$t/.ssh/known_hosts"; start
if HOME="$t" "$bin" --ssh wrong-account </dev/null >"$t/out" 2>"$t/err"; then echo 'unexpected wrong-account login'; exit 1; fi
[[ -S "$t/.upass-ssh/agent.sock" ]]
for dest in arch1 qa@arch1; do
  login "$dest" > "$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ ! -S "$t/.upass-ssh/agent.sock" ]]
  kill "$app"; wait "$app" || :; app=''; start
done
HOME="$t" "$bin" --ssh -p "$port" qa@127.0.0.1 </dev/null >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ ! -S "$t/.upass-ssh/agent.sock" ]]
printf 'PASS: unknown host rejected; wrong account denied; compression-enabled alias, user@alias and direct IP each completed one authorized login.\n'
