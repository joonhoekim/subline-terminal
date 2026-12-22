#!/usr/bin/env bash
# Takes tools/install.sh through what it does about a daemon running, on Linux and macOS: none,
# one it hot restarts, one that cannot hand its sessions over (with and without
# --end-sessions), and one that does not hot restart. Everything is in a scratch folder: the
# home, the folders installed into, the daemon's socket. What is installed for the user and the
# daemon in use are not touched.
#
# It also takes the command's short names through: the default, names given, none, and a name
# that is another program's.
#
# It installs the debug build as it is ($SUBLINE_TERMINAL_BUILT), built here first with the
# stub daemon the tests share (crates/testkit).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cargo build --manifest-path "$root/Cargo.toml" -p subline-terminal -p subline-terminald -p subline-terminal-gateway
cargo build --manifest-path "$root/Cargo.toml" -p subline-terminal-testkit --example stub-daemon
built=$root/target/debug

scratch=$(mktemp -d)
export HOME=$scratch/home
export PREFIX=$HOME/.local APPS=$HOME/Applications
export XDG_CONFIG_HOME=$HOME/.config XDG_DATA_HOME=$HOME/.local/share XDG_STATE_HOME=$HOME/.local/state
export SUBLINE_TERMINAL_SOCKET=$scratch/sock SUBLINE_TERMINAL_BUILT=$built
unset CLAUDE_CONFIG_DIR SUBLINE_TERMINAL_SIGN SUBLINE_TERMINAL_ID SUBLINE_TERMINALD
mkdir -p "$HOME"
case $HOME in "$scratch"/*) ;; *) exit 1 ;; esac
echo "home: $HOME"

client=$PREFIX/bin/subline-terminal
failed=0
started=()

check() {
    if [ "$2" = "$3" ]; then echo "ok    $1"; else
        echo "FAIL  $1: $2, not $3"
        failed=$((failed + 1))
    fi
}

# The daemon on the scratch socket, as the installed command finds it: its kind, its process.
kind() { "$client" daemon status | cut -d' ' -f1 || true; }
daemon_pid() { "$client" daemon status | sed -n 's/.* pid=\([0-9]*\).*/\1/p' || true; }

# end PID: ends a process this script started, or the daemon on the scratch socket.
end() {
    kill "$1" 2> /dev/null || true
    wait "$1" 2> /dev/null || true
    while kill -0 "$1" 2> /dev/null; do sleep 0.05; done
}

clean() {
    local pid
    pid=$(daemon_pid 2> /dev/null || true)
    for pid in $pid ${started[@]+"${started[@]}"}; do end "$pid"; done
    rm -rf "$scratch"
}
trap clean EXIT

# install [OPTION...]: tools/install.sh, what it said in $said, how it ended in $code.
install() {
    code=0
    said=$("$root/tools/install.sh" "$@" 2>&1) || code=$?
    printf '%s\n' "$said" | sed 's/^/      | /'
}

# What is installed, as files: an install that replaced nothing leaves it the same.
installed() { find "$PREFIX" "$APPS" "$XDG_DATA_HOME" -exec ls -ldT {} + 2> /dev/null || find "$PREFIX" "$APPS" "$XDG_DATA_HOME" -exec ls -ld --full-time {} + 2> /dev/null || true; }

until_socket() { while [ ! -S "$SUBLINE_TERMINAL_SOCKET" ]; do sleep 0.05; done; }

mkdir -p "$PREFIX" "$APPS" "$XDG_DATA_HOME"

if grep -qsx 'ID="\{0,1\}nixos"\{0,1\}' /etc/os-release; then
    echo "NixOS, outside the development environment"
    code=0
    said=$(env -u IN_NIX_SHELL -u SUBLINE_TERMINAL_BUILT "$root/tools/install.sh" 2>&1) || code=$?
    check "a source install ends before it builds" "$code" 1
    check "it names the flake" "$(printf '%s\n' "$said" | grep -c 'docs/install.md#nixos')" 1
fi

echo "no daemon runs"
install
check "the install ends well" "$code" 0
check "the command is installed" "$("$client" --version | cut -d' ' -f1)" subline-terminal
check "no daemon was started" "$(kind)" none
check "the short name is the command" "$("$PREFIX/bin/slt" --version)" "$("$client" --version)"

echo "the skill"
skill=$HOME/.claude/skills/subline-terminal/SKILL.md
check "no agent was given it" "$([ -e "$HOME/.claude" ] && echo given || echo none)" none
"$client" skill install "$HOME/.claude/skills" > /dev/null
printf -- '---\nname: subline-terminal\n---\n' > "$skill"
install
check "the install ends well" "$code" 0
check "a copy an agent has is this version's" "$(cat "$skill")" "$("$client" skill)"
rm -r "$HOME/.claude"

echo "the short names"
install --short slt,st0
check "a name given is the command" "$("$PREFIX/bin/st0" --version)" "$("$client" --version)"
rm "$PREFIX/bin/slt" "$PREFIX/bin/st0"
install --no-short
check "--no-short installs none" "$(LC_ALL=C ls "$PREFIX/bin" | tr '\n' ' ')" "subline-terminal subline-terminal-gateway subline-terminald "
printf '#!/bin/sh\necho another\n' > "$PREFIX/bin/slt"
chmod +x "$PREFIX/bin/slt"
install
check "the install ends well" "$code" 0
check "another program under the name is left" "$("$PREFIX/bin/slt")" another
check "it says the name was not installed" "$(printf '%s\n' "$said" | grep -c 'the short name slt was not installed')" 1
rm "$PREFIX/bin/slt"
install --short a/b
check "a name that is no file name ends with 2" "$code" 2
install

echo "a daemon of another build runs, with a session"
mkdir "$scratch/before"
cp "$built/subline-terminal" "$built/subline-terminald" "$scratch/before/"
"$scratch/before/subline-terminald" > /dev/null 2>&1 &
daemon=$!
started+=("$daemon")
until_socket
check "a session is made" "$(SUBLINE_TERMINALD=$scratch/before/subline-terminald "$scratch/before/subline-terminal" new -d kept)" kept
check "the installed command would hot restart it" "$(kind)" restartable
install
check "the install ends well" "$code" 0
check "it says the daemon was hot restarted" "$(printf '%s\n' "$said" | grep -c 'hot restarted the running daemon: its sessions go on')" 1
check "the daemon is the installed build" "$(kind)" same
check "it is the same process" "$(daemon_pid)" "$daemon"
check "the session went on" "$("$client" ls | cut -f1)" kept
end "$daemon"
rm -f "$SUBLINE_TERMINAL_SOCKET"

echo "a daemon from before the first published protocol runs"
"$built/examples/stub-daemon" "$SUBLINE_TERMINAL_SOCKET" &
stub=$!
started+=("$stub")
until_socket
check "the installed command cannot take it over" "$(kind)" incompatible
before=$(installed)
install
check "the install ends with 3" "$code" 3
check "it says nothing was installed" "$(printf '%s\n' "$said" | grep -c '^nothing was installed')" 1
check "it names the option" "$(printf '%s\n' "$said" | grep -c 'tools/install.sh --end-sessions$')" 1
check "nothing installed was replaced" "$(installed)" "$before"
check "the daemon runs on" "$(kill -0 "$stub" 2> /dev/null && echo running)" running

echo "the same, with --end-sessions"
install --end-sessions
check "the install ends well" "$code" 0
check "it says which daemon it ended" "$(printf '%s\n' "$said" | grep -c "ended the subline-terminald running (pid $stub) and its sessions")" 1
wait "$stub" 2> /dev/null || true
check "that daemon ended" "$(kill -0 "$stub" 2> /dev/null && echo running || echo ended)" ended
check "this version's daemon runs" "$(kind)" same
if [ "$(installed)" = "$before" ]; then replaced=no; else replaced=yes; fi
check "the install replaced what was installed" "$replaced" yes
end "$(daemon_pid)"
rm -f "$SUBLINE_TERMINAL_SOCKET"

echo "a daemon that does not hot restart runs (a newer protocol)"
"$built/examples/stub-daemon" "$SUBLINE_TERMINAL_SOCKET" 4000000000 &
stub=$!
started+=("$stub")
until_socket
install
check "the install ends with 4" "$code" 4
check "it says the daemon was not hot restarted, and why" "$(printf '%s\n' "$said" | grep -c '^installed, but the running daemon was not hot restarted: the daemon speaks version 4000000000')" 1
check "it does not say plainly that it installed" "$(printf '%s\n' "$said" | grep -c '^installed into\|^installed /')" 0
check "the daemon runs on" "$(kill -0 "$stub" 2> /dev/null && echo running)" running

if [ $failed = 0 ]; then echo "all passed"; else
    echo "$failed failed"
    exit 1
fi
