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
printf 'Host arch1\n ForwardAgent yes\n StrictHostKeyChecking no\n Compression yes\n ConnectTimeout 35\n ServerAliveInterval 30\n ServerAliveCountMax 4\n TCPKeepAlive no\n ConnectionAttempts 2\n HostName 127.0.0.1\n User qa\n Port %s\nHost wrong-account\n HostName 127.0.0.1\n User other\n Port %s\n BatchMode yes\n UserKnownHostsFile %s/.ssh/known_hosts\n' "$port" "$port" "$t" > "$t/.ssh/config"
login(){ HOME="$t" "$bin" --ssh "${1:-arch1}" </dev/null; }
start
if login >"$t/out" 2>"$t/err"; then echo 'unexpected trust of unknown host'; exit 1; fi
grep -q 'Host key verification failed' "$t/err"
restart(){ kill "$app"; wait "$app" || :; app=''; rm -f "$t/.upass-ssh/agent.sock"; start; }
# A changed pin must also stop the protected connection, even if the alias says 'no'.
/usr/bin/ssh-keygen -q -t ed25519 -N '' -f "$t/obsolete-key"
printf '[127.0.0.1]:%s %s\n' "$port" "$(<"$t/obsolete-key.pub")" > "$t/.ssh/known_hosts"; restart
if login >"$t/out" 2>"$t/err"; then echo 'unexpected trust of changed host key'; exit 1; fi
grep -q 'Host key verification failed' "$t/err"
cp "$t/fixture-pin" "$t/.ssh/known_hosts"; restart
if HOME="$t" "$bin" --ssh wrong-account </dev/null >"$t/out" 2>"$t/err"; then echo 'unexpected wrong-account login'; exit 1; fi
grep -Eq 'Upass：.*batchmode.*userknownhostsfile' "$t/err" || { grep -E 'Upass|ssh:|denied' "$t/err" >&2; exit 1; }; [[ -S "$t/.upass-ssh/agent.sock" ]]
for dest in arch1 qa@arch1; do
  login "$dest" > "$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ ! -S "$t/.upass-ssh/agent.sock" ]]
  kill "$app"; wait "$app" || :; app=''; start
done
for verbose in -v -vv -vvv; do
  HOME="$t" "$bin" --ssh "$verbose" arch1 </dev/null >"$t/out" 2>"$t/err"
  grep -qx SSH_FIXTURE_OK "$t/out"; grep -q 'Upass：已匹配一次性授权' "$t/err"; grep -q 'debug1:' "$t/err"; [[ ! -S "$t/.upass-ssh/agent.sock" ]]
  kill "$app"; wait "$app" || :; app=''; start
done
HOME="$t" "$bin" --ssh -p "$port" qa@127.0.0.1 </dev/null >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ ! -S "$t/.upass-ssh/agent.sock" ]]
# No wrapper or password here: only the real system OpenSSH client and the standard socket.
kill "$app"; wait "$app" || :; app=''
/usr/bin/ssh-keygen -q -t ed25519 -N fixture-only -f "$t/fixture-ed25519"; cp "$t/fixture-ed25519.pub" "$t/agent.pub"
HOME="$t" UPASS_TEST_AGENT=1 "$bin" >"$t/agent.log" 2>&1 & app=$!; wait_file "$t/.upass-ssh/sign.sock"
auth(){ /usr/bin/ssh -F /dev/null -o BatchMode=yes -o PreferredAuthentications=publickey -o IdentitiesOnly=yes -i "$t/agent.pub" -o IdentityAgent="$t/.upass-ssh/sign.sock" -o UserKnownHostsFile="$t/.ssh/known_hosts" -o GlobalKnownHostsFile=/dev/null -o StrictHostKeyChecking=yes -p "$port" qa@127.0.0.1 </dev/null; }
if auth; then echo 'denied request unexpectedly signed'; exit 1; fi
[[ $(<"$t/prompts") == 1 ]]; for expected in 2 3 3; do auth >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ $(<"$t/prompts") == "$expected" ]]; done
touch "$t/lock-now"; for ((i=0;i<100;i++));do [[ ! -S "$t/.upass-ssh/sign.sock" ]] && break; sleep .05; done; [[ ! -S "$t/.upass-ssh/sign.sock" ]]; if auth; then exit 1; fi
touch "$t/unlock-now"; wait_file "$t/.upass-ssh/sign.sock"; for expected in 4 4; do auth >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ $(<"$t/prompts") == "$expected" ]]; done; echo 'PASS: native OpenSSH agent denial, once, timed reuse, lock invalidation and until-lock reuse after unlock.'
kill "$app"; wait "$app" || :; app=''
HOME="$t" UPASS_TEST_PORT="$port" UPASS_TEST_APPROVAL=1 "$bin" >"$t/approval.log" 2>&1 & app=$!; wait_file "$t/.upass-ssh/approve.sock"
if login >"$t/out"; then echo 'denied password approval unexpectedly succeeded'; exit 1; fi
for expected in 2 3 3; do login >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ $(<"$t/count") == "$expected" ]]; done
touch "$t/relock"; for ((i=0;i<100;i++)); do [[ ! -e "$t/relock" ]] && break; sleep .05; done
for expected in 4 4; do login >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ $(<"$t/count") == "$expected" ]]; done
# A different shell must not inherit the previously remembered approval.
HOME="$t" bash -c '"$1" --ssh arch1 </dev/null; exit $?' _ "$bin" >"$t/out"; grep -qx SSH_FIXTURE_OK "$t/out"; [[ $(<"$t/count") == 5 ]]
echo 'PASS: password request denial, combined unlock, once, hours, per-shell reuse and reauthorization after locking.'
printf 'PASS: unknown and changed keys rejected despite StrictHostKeyChecking=no; wrong account denied; timeout/keepalive/compression alias, user@alias and direct IP each completed one authorized login.\n'
