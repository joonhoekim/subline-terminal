#!/usr/bin/env bash
# Installs subline-terminal's programs, already built, on this Linux: into $PREFIX/bin (default
# ~/.local), the desktop entry and the icon into $XDG_DATA_HOME (default ~/.local/share), then
# hot restarts the daemon running on the commands' socket, sessions and windows going on in the
# new one.
#
#     install.sh [--end-sessions] [--short NAMES | --no-short] [DIR]
#
# DIR is the folder the programs are in: the one this script is in, unless it is given.
#
# Before anything is replaced the daemon running is asked what it is (install-daemon.sh). One
# that cannot hand its sessions to this version stops the install, which replaced nothing and
# ends with 3; --end-sessions installs, ending that daemon and its sessions. An install that
# could not hot restart the daemon says so and ends with 4. --again COMMAND is what the user
# is told to run for --end-sessions, when another script ran this one.
#
# The command has a short name too, `slt`, linked beside it. --short NAMES links those names
# in its place (--short slt,st), --no-short none (install-names.sh).
#
# tools/install.sh runs this for its own build; a package from tools/package-linux.sh has it as
# install.sh beside the programs.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
source "$here/install-names.sh"
end_sessions=no short=slt again="bash $0 --end-sessions" built=$here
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
            echo "usage: $0 [--end-sessions] [--short NAMES | --no-short] [DIR]" >&2
            exit 2
            ;;
        *) built=$1 ;;
    esac
    shift
done
names=()
while IFS= read -r name; do names+=("$name"); done < <(short_names "$short")
short_names "$short" > /dev/null
prefix=${PREFIX:-$HOME/.local}
data=${XDG_DATA_HOME:-$HOME/.local/share}
for program in subline-terminal subline-terminald subline-terminal-gateway; do
    [ -x "$built/$program" ] || { echo "no $program in $built" >&2; exit 1; }
done
source "$here/install-daemon.sh"
daemon_before_install "$built/subline-terminal" $end_sessions "$again"
install -Dm755 -t "$prefix/bin" "$built/subline-terminal" "$built/subline-terminald" "$built/subline-terminal-gateway"
link_short_names subline-terminal "$prefix/bin" ${names[@]+"${names[@]}"}
install -Dm644 -t "$data/applications" "$here/io.github.joonhoekim.SublineTerminal.desktop"
install -Dm644 -t "$data/icons/hicolor/scalable/apps" "$here/io.github.joonhoekim.SublineTerminal.svg"
# The copies agents have of the skill. An install does not fail for one it cannot write.
"$prefix/bin/subline-terminal" skill update || true
daemon_after_install "$prefix/bin/subline-terminal"
echo "installed into $prefix/bin"
case ":$PATH:" in
    *":$prefix/bin:"*) ;;
    *) echo "$prefix/bin is not on PATH: add it to use subline-terminal from a shell" ;;
esac
