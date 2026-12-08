#!/usr/bin/env bash
# Screenshot of the terminal in a headless subline (GPU), apart from everything that runs:
# its own runtime dir, home, config and daemon socket.
#   tools/shot.sh OUT.png [TEXT...]   each TEXT is sent to the session (a file: a subline touch
#                                     trace, replayed), then a moment's wait
# SUBLINE: the subline binary (default: subline on PATH).
# SIZE: 1200x800. On NixOS: tools/dev-shot.sh, which builds and finds libEGL first.
# CONFIG: a settings file to start with; THEMES: a folder of prompt themes (NAME.toml) for it.
set -euo pipefail
out=$(realpath -m "$1"); shift
root=$(cd "$(dirname "$0")/.." && pwd)
subline=${SUBLINE:-$(command -v subline || true)}
if [ ! -x "$subline" ]; then
    echo "shot.sh: no subline to open the window in: set \$SUBLINE to its binary, or put subline on PATH" >&2
    exit 1
fi
# A build environment may have SIZE for something else (nix's is the size program).
[[ ${SIZE:-} =~ ^[0-9]+x[0-9]+$ ]] || SIZE=1200x800
term=$root/target/debug/subline-terminal
t=$(mktemp -d /tmp/st.XXXX)
mkdir -p "$t/home" "$t/cfg" "$t/state" "$t/data"
# No on-screen keyboard or tour offer over the window in a screenshot.
mkdir -p "$t/cfg/subline" && printf '[shell]\nosk = false\n[tutorial]\noffer = false\n' > "$t/cfg/subline/config.toml"
[ -f "${CONFIG:-}" ] && mkdir -p "$t/cfg/subline-terminal" && cp "$CONFIG" "$t/cfg/subline-terminal/config.toml"
[ -d "${THEMES:-}" ] && mkdir -p "$t/cfg/subline-terminal/themes" && cp "$THEMES"/*.toml "$t/cfg/subline-terminal/themes/"
export HOME=$t/home XDG_CONFIG_HOME=$t/cfg XDG_STATE_HOME=$t/state XDG_DATA_HOME=$t/data XDG_RUNTIME_DIR=$t
SHELL=$(command -v bash)
export SHELL SUBLINE_TERMINAL_SOCKET=$t/st.sock SUBLINE_TERMINALD=$root/target/debug/subline-terminald
cleanup() {
    for p in $(pgrep -u "$(id -u)"); do
        [ "$p" = $$ ] && continue
        { tr "\0" "\n" < /proc/$p/environ; } 2>/dev/null | grep -qx "XDG_RUNTIME_DIR=$t" && kill "$p" 2>/dev/null || true
    done
    sleep 0.5
    rm -rf "$t" 2>/dev/null || true
}
trap cleanup EXIT
"$subline" --headless="$SIZE" --gpu > "$t/subline.log" 2>&1 &
for _ in $(seq 100); do [ -S "$t/wayland-1" ] && break; sleep 0.05; done
WAYLAND_DISPLAY=wayland-1 "$term" new shot > "$t/term.log" 2>&1 &
for _ in $(seq 100); do "$term" ls 2>/dev/null | grep -q '^shot' && break; sleep 0.05; done
sleep 0.5
for text in "$@"; do
    if [ -f "$text" ]; then
        SUBLINE_SOCKET=$(ls "$t"/subline.wayland-1.*.sock) "$subline" msg replay "$text"
    else
        "$term" send shot "$text"
    fi
    sleep 1
done
SUBLINE_SOCKET=$(ls "$t"/subline.wayland-1.*.sock) "$subline" msg screenshot "$out"
cat "$t/term.log" >&2
