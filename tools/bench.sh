#!/usr/bin/env bash
# How fast output goes through: tools/bench.sh [MB]
# A daemon of the release build on a socket of its own takes a session's output (plain lines,
# then coloured ones), with no window and, where one can be had behind the others
# ($SUBLINE_TERMINAL_PROBE: macOS, Windows), with one attached. The sessions in use are another
# daemon's. Keys to the screen are not measured: nothing here can press one.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
mb=${1:-64}
cargo build --release --manifest-path "$root/Cargo.toml" -q
bin="$root/target/release/subline-terminal"
dir=$(mktemp -d)
export SUBLINE_TERMINAL_SOCKET="$dir/sock" XDG_CONFIG_HOME="$dir/config"
window=
cleanup() {
    [ -n "$window" ] && kill "$window" 2>/dev/null || true
    "$bin" kill bench >/dev/null 2>&1 || true
    for pid in $(pgrep -f subline-terminald || true); do
        ps eww -p "$pid" 2>/dev/null | grep -q "SUBLINE_TERMINAL_SOCKET=$dir/sock" && kill "$pid" 2>/dev/null || true
    done
    rm -rf "$dir"
}
trap cleanup EXIT

line='the quick brown fox jumps over the lazy dog 다람쥐 헌 쳇바퀴에 타고파 0123456789'
# yes ends on a closed pipe, which is not a failure here.
{ yes "$line" || true; } | head -c $((mb * 1024 * 1024)) >"$dir/plain"
{ yes $'\e[1;31mred \e[0;32mgreen \e[38;5;208morange \e[38;2;90;160;250mtrue \e[4munder\e[0m '"$line" || true; } | head -c $((mb * 1024 * 1024)) >"$dir/coloured"

now() { perl -MTime::HiRes=time -e 'printf "%.3f\n", time'; }
run() { # NAME FILE
    local from to
    rm -f "$dir/done"
    from=$(now)
    "$bin" send bench "cat $2; touch $dir/done"$'\r' >/dev/null
    until [ -e "$dir/done" ]; do perl -e 'select(undef, undef, undef, 0.005)'; done
    to=$(now)
    perl -e 'printf "%-22s %7.1f MB/s  (%d MB in %.2f s)\n", $ARGV[0], $ARGV[1] / ($ARGV[3] - $ARGV[2]), $ARGV[1], $ARGV[3] - $ARGV[2]' "$1" "$mb" "$from" "$to"
}

(cd "$dir" && "$bin" new -d bench >/dev/null)
# The shell takes a moment to come up.
run "(warming up)" /dev/null >/dev/null
run "no window, plain" "$dir/plain"
run "no window, coloured" "$dir/coloured"

case "$(uname -s)" in
Darwin | MINGW* | MSYS*)
    SUBLINE_TERMINAL_PROBE="$dir/probe" "$bin" attach bench >/dev/null 2>&1 &
    window=$!
    for _ in $(seq 1 50); do [ -e "$dir/probe" ] && break; perl -e 'select(undef, undef, undef, 0.1)'; done
    run "a window, plain" "$dir/plain"
    run "a window, coloured" "$dir/coloured"
    ;;
esac
