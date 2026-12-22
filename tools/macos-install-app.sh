#!/usr/bin/env bash
# Installs a built subline-terminal.app on this Mac: into $APPS (default ~/Applications), its
# commands linked into $PREFIX/bin (default ~/.local), then hot restarts the daemon running on
# the commands' socket, sessions and windows going on in the new one. The new app is put beside
# the old and renamed into its place: a running one is not written over.
#
#     install-app.sh [--end-sessions] [--short NAMES | --no-short] [APP]
#
# Before anything is replaced the daemon running is asked what it is (install-daemon.sh). One
# that cannot hand its sessions to this version stops the install, which replaced nothing and
# ends with 3; --end-sessions installs, ending that daemon and its sessions. An install that
# could not hot restart the daemon says so and ends with 4. --again COMMAND is what the person
# is told to run for --end-sessions, when another script ran this one.
#
# The command has a short name too, `slt`, linked beside it. --short NAMES links those names
# in its place (--short slt,st), --no-short none (install-names.sh).
#
# A copy from another Mac carries macOS's quarantine, which would have Gatekeeper refuse an
# app not notarised by Apple: it is taken off here. tools/install.sh runs this for its own
# build; a package from tools/package-macos.sh has it as install-app.sh beside the app.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
source "$here/install-names.sh"
end_sessions=no short=slt again="bash $0 --end-sessions" app=$here/subline-terminal.app
while [ $# -gt 0 ]; do
    case $1 in
        --end-sessions) end_sessions=yes ;;
        --again)
            again=${2:?--again takes a command}
            shift
            ;;
        --no-short) short= ;;
        --short)
            [ $# -gt 1 ] || { echo "--short takes names" >&2; exit 2; }
            short=$2
            shift
            ;;
        -*)
            echo "usage: $0 [--end-sessions] [--short NAMES | --no-short] [APP]" >&2
            exit 2
            ;;
        *) app=$1 ;;
    esac
    shift
done
names=()
while IFS= read -r name; do names+=("$name"); done < <(short_names "$short")
short_names "$short" > /dev/null
apps=${APPS:-$HOME/Applications}
prefix=${PREFIX:-$HOME/.local}
[ -d "$app/Contents/MacOS" ] || { echo "no app at $app" >&2; exit 1; }
xattr -dr com.apple.quarantine "$app" 2> /dev/null || true
source "$here/install-daemon.sh"
daemon_before_install "$app/Contents/MacOS/subline-terminal" $end_sessions "$again"
mkdir -p "$apps" "$prefix/bin"
final="$apps/subline-terminal.app" new="$apps/.subline-terminal.app.new" old="$apps/.subline-terminal.app.old"
rm -rf "$new" "$old"
ditto "$app" "$new"
if [ -e "$final" ]; then mv "$final" "$old"; fi
mv "$new" "$final"
rm -rf "$old"
ln -sf "$final/Contents/MacOS/subline-terminal" "$prefix/bin/subline-terminal"
ln -sf "$final/Contents/MacOS/subline-terminald" "$prefix/bin/subline-terminald"
ln -sf "$final/Contents/MacOS/subline-terminal-gateway" "$prefix/bin/subline-terminal-gateway"
link_short_names "$final/Contents/MacOS/subline-terminal" "$prefix/bin" ${names[@]+"${names[@]}"}
# The copies agents have of the skill. An install does not fail for one it cannot write.
"$prefix/bin/subline-terminal" skill update || true
daemon_after_install "$prefix/bin/subline-terminal"
echo "installed $final, the commands linked into $prefix/bin"
case ":$PATH:" in
    *":$prefix/bin:"*) ;;
    *) echo "$prefix/bin is not on PATH: add it to use subline-terminal from a shell" ;;
esac
