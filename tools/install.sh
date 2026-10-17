#!/bin/bash
# Builds release and installs into $PREFIX/bin (default ~/.local), with a desktop entry, then
# upgrades a running daemon in place: its sessions go on in the new one.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
prefix=${PREFIX:-$HOME/.local}
data=${XDG_DATA_HOME:-$HOME/.local/share}
cargo build --release --manifest-path "$root/Cargo.toml"
install -Dm755 -t "$prefix/bin" "$root/target/release/subline-terminal" "$root/target/release/subline-terminald"
install -Dm644 "$root/tools/io.github.joonhoekim.SublineTerminal.desktop" "$data/applications/io.github.joonhoekim.SublineTerminal.desktop"
if "$prefix/bin/subline-terminal" ls > /dev/null 2>&1 && [ -S "${SUBLINE_TERMINAL_SOCKET:-${XDG_STATE_HOME:-$HOME/.local/state}/subline-terminal/sock}" ]; then
    "$prefix/bin/subline-terminal" upgrade && echo "upgraded the running daemon"
fi
echo "installed into $prefix/bin"
