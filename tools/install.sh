#!/usr/bin/env bash
# Builds release and installs, then hot restarts a running daemon: its sessions go on in the
# new one.
#   Linux: into $PREFIX/bin (default ~/.local), with a desktop entry.
#   macOS: subline-terminal.app into $APPS (default ~/Applications), signed by the identity
#   $SUBLINE_TERMINAL_SIGN names (ad hoc without one), the commands linked into $PREFIX/bin
#   (tools/macos-install-app.sh). tools/package-macos.sh makes one to carry to other Macs.
#   Windows (Git Bash): see below; there is no hot restart.
#
# Before anything is replaced the daemon running is asked what it is. One that cannot hand its
# sessions to this version (it is from before the first published protocol) stops the install,
# which replaced nothing and ends with 3; --end-sessions installs, ending that daemon and its
# sessions. An install that could not hot restart the daemon says so and ends with 4.
#
# $SUBLINE_TERMINAL_BUILT is a folder of programs already built, to install as they are:
# nothing is built (tools/install-test.sh installs a debug build into a scratch home with it).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
prefix=${PREFIX:-$HOME/.local}
end_sessions=no
for arg in "$@"; do
    case $arg in
        --end-sessions) end_sessions=yes ;;
        *)
            echo "usage: tools/install.sh [--end-sessions]" >&2
            exit 2
            ;;
    esac
done
# The bundle's script sets the macOS the programs are built for.
if [ "$(uname)" = Darwin ]; then source "$root/tools/macos-bundle.sh"; fi
built=${SUBLINE_TERMINAL_BUILT:-$root/target/release}
if [ -z "${SUBLINE_TERMINAL_BUILT:-}" ]; then
    cargo build --release --manifest-path "$root/Cargo.toml"
fi

if [ "$(uname)" = Darwin ]; then
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    bundle "$work/subline-terminal.app" "$built"
    options=()
    if [ $end_sessions = yes ]; then options+=(--end-sessions); fi
    "$root/tools/macos-install-app.sh" --again "$0 --end-sessions" ${options[@]+"${options[@]}"} "$work/subline-terminal.app"
    exit
fi

case "$(uname)" in MINGW* | MSYS* | CYGWIN*)
    # Windows (Git Bash): into $PREFIX (default %LOCALAPPDATA%\Programs\subline-terminal), on
    # the user's PATH, with a Start menu entry. A daemon with sessions running stays as it is.
    # tools/package-windows.sh makes a zip and a setup.exe to carry to other PCs.
    options=()
    if [ $end_sessions = yes ]; then options+=(-EndSessions); fi
    exec powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$root/tools/windows-install.ps1")" \
        -From "$(cygpath -w "$built")" -Prefix "$(cygpath -w "${PREFIX:-$LOCALAPPDATA/Programs/subline-terminal}")" \
        -Again "tools/install.sh --end-sessions" ${options[@]+"${options[@]}"}
    ;;
esac

source "$root/tools/install-daemon.sh"
daemon_before_install "$built/subline-terminal" $end_sessions "$0 --end-sessions"

data=${XDG_DATA_HOME:-$HOME/.local/share}
install -Dm755 -t "$prefix/bin" "$built/subline-terminal" "$built/subline-terminald"
install -Dm644 "$root/tools/io.github.joonhoekim.SublineTerminal.desktop" "$data/applications/io.github.joonhoekim.SublineTerminal.desktop"
install -Dm644 "$root/tools/io.github.joonhoekim.SublineTerminal.svg" "$data/icons/hicolor/scalable/apps/io.github.joonhoekim.SublineTerminal.svg"
daemon_after_install "$prefix/bin/subline-terminal"
echo "installed into $prefix/bin"
