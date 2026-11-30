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
cp "$t/fixture-pin" "$t/.ssh/known_hosts"
/usr/bin/ssh-keygen -q -t ed25519 -N fixture-only -f "$t/fixture-ed25519"; cp "$t/fixture-ed25519.pub" "$t/agent.pub"
if [[ ${UPASS_QA_CON_TERMINFO:-false} == true ]]; then touch "$t/con-until-lock"; fi
HOME="$t" "$bin" >"$t/agent.log" 2>&1 & app=$!; wait_file "$t/.upass-ssh/sign.sock"
# Optional real Con integration. The fixture rejects remote exec requests and
# has no shell, so the terminfo probe cannot install anything remotely.
client=(/usr/bin/ssh)
if [[ ${UPASS_QA_CON_SSH:-0} == 1 ]]; then
  client=(/Applications/con.app/Contents/MacOS/ghostty +ssh --terminfo="${UPASS_QA_CON_TERMINFO:-false}" --cache=false --ssh=/usr/bin/ssh --)
fi
auth(){ HOME="$t" XDG_CONFIG_HOME="$t" XDG_CACHE_HOME="$t" "${client[@]}" -F /dev/null -o BatchMode=yes -o PreferredAuthentications=publickey -o IdentitiesOnly=yes -i "$t/agent.pub" -o IdentityAgent="$t/.upass-ssh/sign.sock" -o UserKnownHostsFile="$t/.ssh/known_hosts" -o GlobalKnownHostsFile=/dev/null -o StrictHostKeyChecking=yes -p "$port" qa@127.0.0.1 </dev/null; }
if [[ -f "$t/con-until-lock" ]]; then
  [[ ${UPASS_QA_CON_SSH:-0} == 1 ]]; for attempt in 1 2; do auth >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; done
  if [[ $(<"$t/prompts") != 1 ]]; then echo "Expected one until-lock approval, got $(<"$t/prompts")"; grep 'fixture-origin:' "$t/agent.log"; exit 1; fi
  echo 'PASS: Con +ssh terminfo probe and two logins share one until-lock approval.'; exit 0
fi
if auth; then echo 'denied request unexpectedly signed'; exit 1; fi
[[ $(<"$t/prompts") == 1 ]]; for expected in 2 3 3; do auth >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ $(<"$t/prompts") == "$expected" ]]; done
touch "$t/lock-now"; for ((i=0;i<100;i++));do [[ ! -S "$t/.upass-ssh/sign.sock" ]] && break; sleep .05; done; [[ ! -S "$t/.upass-ssh/sign.sock" ]]; if auth; then exit 1; fi
touch "$t/unlock-now"; wait_file "$t/.upass-ssh/sign.sock"; auth >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ $(<"$t/prompts") == 4 ]]
touch "$t/edit-note"; for ((i=0;i<100;i++)); do [[ ! -f "$t/edit-note" ]] && break; sleep .05; done; [[ ! -f "$t/edit-note" ]]
auth >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ $(<"$t/prompts") == 4 ]]
cycle(){
  touch "$t/lock-now"; for ((i=0;i<100;i++)); do [[ ! -S "$t/.upass-ssh/sign.sock" ]] && break; sleep .05; done
  [[ ! -S "$t/.upass-ssh/sign.sock" ]]; if auth; then exit 1; fi
  touch "$t/unlock-now"; wait_file "$t/.upass-ssh/sign.sock"
}
cycle; auth >"$t/out"; [[ $(<"$t/prompts") == 5 ]]
cycle; auth >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ $(<"$t/prompts") == 5 ]]
touch "$t/revoke-trust"; for ((i=0;i<100;i++)); do [[ ! -f "$t/revoke-trust" ]] && break; sleep .05; done
auth >"$t/out"; [[ $(<"$t/prompts") == 6 ]]
echo 'PASS: native OpenSSH denial, scoped reuse, persistent destination trust, lock and revocation.'
