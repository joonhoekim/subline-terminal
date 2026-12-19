#!/usr/bin/env bash
# What the macOS window sends a program for the keys AppKit gives it otherwise (Cmd+arrows,
# Option+arrows), apart from everything that runs: its own home, config and daemon socket. The
# window comes to the front and takes the keyboard for a few seconds; the keys go to its process
# straight (CGEventPostToPid), past any window manager's hot keys.
#   tools/macos-keys.sh        builds first; TERM_BIN: a subline-terminal to use instead
# Needs swiftc (Xcode Command Line Tools). Posting the keys needs the terminal app this runs in
# (subline-terminal itself when it runs in one of its sessions) allowed to control the computer:
# System Settings → Privacy & Security → Device Control and Data Access (Accessibility before
# macOS 27). The grant holds for the signature it was given to: after a build signed otherwise,
# take the app off the list and add it again.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
if [ -z "${TERM_BIN:-}" ]; then
    cargo build --manifest-path "$root/Cargo.toml" -p subline-terminal -p subline-terminald
    TERM_BIN=$root/target/debug/subline-terminal
fi
t=$(mktemp -d /tmp/stk.XXXX)
mkdir -p "$t/home" "$t/cfg" "$t/state"
export HOME=$t/home XDG_CONFIG_HOME=$t/cfg XDG_STATE_HOME=$t/state
SUBLINE_TERMINALD=$(dirname "$TERM_BIN")/subline-terminald
export SUBLINE_TERMINAL_SOCKET=$t/st.sock SUBLINE_TERMINALD

cat > "$t/post.swift" <<'EOF'
import CoreGraphics
import Foundation
// post PID CODE:FLAGS...: each key pressed and let go, FLAGS in hex (CGEventFlags).
let pid = pid_t(CommandLine.arguments[1])!
let src = CGEventSource(stateID: .privateState)
for arg in CommandLine.arguments.dropFirst(2) {
    let parts = arg.split(separator: ":")
    let code = CGKeyCode(parts[0])!
    let flags = CGEventFlags(rawValue: UInt64(parts.count > 1 ? String(parts[1]) : "0", radix: 16)!)
    for down in [true, false] {
        let e = CGEvent(keyboardEventSource: src, virtualKey: code, keyDown: down)!
        e.flags = flags
        e.postToPid(pid)
        usleep(60000)
    }
    usleep(150000)
}
EOF
swiftc -O "$t/post.swift" -o "$t/post"

cleanup() {
    [ -n "${app:-}" ] && kill "$app" 2>/dev/null || true
    for pid in $(lsof -t "$t/st.sock" 2>/dev/null); do kill "$pid" 2>/dev/null || true; done
    rm -rf "$t"
}
trap cleanup EXIT

"$TERM_BIN" run -- sh -c "stty raw -echo; exec cat -v > '$t/out'" 2>"$t/err" &
app=$!
for _ in $(seq 50); do [ -e "$t/out" ] && break; sleep 0.1; done
sleep 1.5

# Key codes: 36 Return (between the keys: no input source changes it), 123 Left, 124 Right,
# 51 Backspace, 117 Delete (Fn+Backspace on a Mac keyboard). Flags: Cmd 0x100000, the left Option 0x80020 (with its
# device bit), Fn 0x800000 (macOS sets it on the arrows).
sep=36 left=123 right=124 back=51 del=117 cmd=900000 opt=880020 cmd_back=100000 opt_back=80020
"$t/post" "$app" $sep $left:$cmd $sep $right:$cmd $sep $left:$opt $sep $right:$opt $sep \
    $back:$cmd_back $sep $del:$cmd $sep $del:$opt $sep $back:$opt_back $sep

want='^M^[[H^M^[[F^M^[[1;3D^M^[[1;3C^M^U^M^K^M^[[3;3~^M^[^?^M'
deadline=$((SECONDS + 10))
while :; do
    got=$(cat "$t/out")
    [[ $got == *'^M' && ${#got} -gt 2 && $(grep -oF '^M' <<<"$got" | wc -l) -ge 9 ]] && break
    (( SECONDS < deadline )) || break
    sleep 0.05
done
check() { [ "$1" = "$2" ] && echo "ok    $3" || { echo "FAIL  $3: got ${1:-nothing}"; fail=1; }; }
fail=0
{ read -r _; read -r k1; read -r k2; read -r k3; read -r k4; read -r k5; read -r k6; read -r k7; read -r k8; } <<<"${got//^M/$'\n'}" || true
check "${k1:-}" '^[[H' "Cmd+Left     -> Home"
check "${k2:-}" '^[[F' "Cmd+Right    -> End"
check "${k3:-}" '^[[1;3D' "Option+Left  -> Alt+Left"
check "${k4:-}" '^[[1;3C' "Option+Right -> Alt+Right"
check "${k5:-}" '^U' "Cmd+Backspace    -> Ctrl+U"
check "${k6:-}" '^K' "Cmd+Fn+Delete    -> Ctrl+K"
check "${k7:-}" '^[[3;3~' "Option+Fn+Delete -> Alt+Delete"
check "${k8:-}" '^[^?' "Option+Backspace -> Alt+Backspace"
if [ "$fail" != 0 ]; then
    echo "all: want $want, got ${got:-nothing}"
    [ -s "$t/err" ] && cat "$t/err"
    [ -z "$got" ] && echo "(nothing came: the keys were not posted; the terminal app this runs in needs Device Control and Data Access, see the top of $0)"
    exit 1
fi
