#!/usr/bin/env bash
# Builds release and installs, then upgrades a running daemon in place: its sessions go on in
# the new one.
#   Linux: into $PREFIX/bin (default ~/.local), with a desktop entry.
#   macOS: subline-terminal.app into $APPS (default ~/Applications), signed by the identity
#   $SUBLINE_TERMINAL_SIGN names (ad hoc without one), the commands linked into $PREFIX/bin
#   (tools/macos-install-app.sh). tools/package-macos.sh makes one to carry to other Macs.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
prefix=${PREFIX:-$HOME/.local}

if [ "$(uname)" = Darwin ]; then
    source "$root/tools/macos-bundle.sh"
    cargo build --release --manifest-path "$root/Cargo.toml"
    work=$(mktemp -d)
    bundle "$work/subline-terminal.app" "$root/target/release"
    "$root/tools/macos-install-app.sh" "$work/subline-terminal.app"
    rm -rf "$work"
    exit
fi

cargo build --release --manifest-path "$root/Cargo.toml"

data=${XDG_DATA_HOME:-$HOME/.local/share}
install -Dm755 -t "$prefix/bin" "$root/target/release/subline-terminal" "$root/target/release/subline-terminald"
install -Dm644 "$root/tools/io.github.joonhoekim.SublineTerminal.desktop" "$data/applications/io.github.joonhoekim.SublineTerminal.desktop"
install -Dm644 "$root/tools/io.github.joonhoekim.SublineTerminal.svg" "$data/icons/hicolor/scalable/apps/io.github.joonhoekim.SublineTerminal.svg"
if pgrep -u "$(id -u)" -f "bin/subline-terminald" > /dev/null; then
    "$prefix/bin/subline-terminal" upgrade && echo "upgraded the running daemon"
fi
echo "installed into $prefix/bin"
