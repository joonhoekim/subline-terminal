#!/usr/bin/env bash
# Installs a built subline-terminal.app on this Mac: into $APPS (default ~/Applications), its
# commands linked into $PREFIX/bin (default ~/.local), then upgrades the daemon running on the
# commands' socket, sessions and windows going on in the new one. The new app is put beside
# the old and renamed into its place: a running one is not written over.
#
# A copy from another Mac carries macOS's quarantine, which would have Gatekeeper refuse an
# app not notarised by Apple: it is taken off here. tools/install.sh runs this for its own
# build; a package from tools/package-macos.sh has it as install-app.sh beside the app.
set -euo pipefail
app=${1:-$(cd "$(dirname "$0")" && pwd)/subline-terminal.app}
apps=${APPS:-$HOME/Applications}
prefix=${PREFIX:-$HOME/.local}
[ -d "$app/Contents/MacOS" ] || { echo "no app at $app" >&2; exit 1; }
xattr -dr com.apple.quarantine "$app" 2> /dev/null || true
mkdir -p "$apps" "$prefix/bin"
final="$apps/subline-terminal.app" new="$apps/.subline-terminal.app.new" old="$apps/.subline-terminal.app.old"
rm -rf "$new" "$old"
ditto "$app" "$new"
if [ -e "$final" ]; then mv "$final" "$old"; fi
mv "$new" "$final"
rm -rf "$old"
ln -sf "$final/Contents/MacOS/subline-terminal" "$prefix/bin/subline-terminal"
ln -sf "$final/Contents/MacOS/subline-terminald" "$prefix/bin/subline-terminald"
# The daemon on the socket the commands use, when one is there (other daemons, tests' and the
# like, are not this install's).
sock=${SUBLINE_TERMINAL_SOCKET:-${XDG_STATE_HOME:-$HOME/.local/state}/subline-terminal/sock}
if [ -S "$sock" ] && lsof -t "$sock" > /dev/null 2>&1; then
    "$prefix/bin/subline-terminal" upgrade && echo "upgraded the running daemon"
fi
echo "installed $final, the commands linked into $prefix/bin"
case ":$PATH:" in
    *":$prefix/bin:"*) ;;
    *) echo "$prefix/bin is not on PATH: add it to use subline-terminal from a shell" ;;
esac
