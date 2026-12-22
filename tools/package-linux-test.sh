#!/usr/bin/env bash
# Checks a package from tools/package-linux.sh on the Linux it is run on:
#
#     tools/package-linux-test.sh subline-terminal-linux-ARCH-VERSION.tar.gz
#
# It installs the package with its own install.sh, starts its daemon and makes a session
# without a window, and reads the programs: every library they need is on this machine and
# has the symbols they need, they need no glibc newer than the one tools/package-linux.sh
# builds for, and they are started by the loader distributions have. Everything is in a
# scratch folder: the home, the folders installed into, the daemon's socket. What is installed
# for the user and the daemon in use are not touched. It needs ldd, objdump and readelf
# (binutils).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
if [ $# != 1 ] || [ ! -f "$1" ]; then
    echo "usage: tools/package-linux-test.sh PACKAGE.tar.gz" >&2
    exit 2
fi
package=$1
glibc=$(sed -n 's/^glibc=//p' "$root/tools/package-linux.sh")
name=$(basename "$package" .tar.gz)
version=${name#subline-terminal-linux-*-}

scratch=$(mktemp -d)
export HOME=$scratch/home
export PREFIX=$HOME/.local
export XDG_CONFIG_HOME=$HOME/.config XDG_DATA_HOME=$HOME/.local/share XDG_STATE_HOME=$HOME/.local/state
export SUBLINE_TERMINAL_SOCKET=$scratch/sock
unset SUBLINE_TERMINAL_ID SUBLINE_TERMINALD
mkdir -p "$HOME"
client=$PREFIX/bin/subline-terminal
failed=0
daemon=

check() {
    if [ "$2" = "$3" ]; then echo "ok    $1"; else
        echo "FAIL  $1: $2, not $3"
        failed=$((failed + 1))
    fi
}

clean() {
    if [ -n "$daemon" ]; then
        kill "$daemon" 2> /dev/null || true
        # Ended, or ended and not yet waited for: a container often has no init that does.
        while kill -0 "$daemon" 2> /dev/null && ! grep -qs '^State:[[:space:]]*Z' "/proc/$daemon/status"; do sleep 0.05; done
    fi
    rm -rf "$scratch"
}
trap clean EXIT

mkdir "$scratch/package"
tar -C "$scratch/package" -xzf "$package"
from=$scratch/package/$name
check "the package is one folder of its own name" "$(ls "$scratch/package" | tr '\n' ' ')" "$name "
check "it holds what a package holds" "$(ls "$from" | LC_ALL=C sort | tr '\n' ' ')" \
    "LICENSE.txt THIRD-PARTY-NOTICES.txt install-daemon.sh install-names.sh install.sh io.github.joonhoekim.SublineTerminal.desktop io.github.joonhoekim.SublineTerminal.svg subline-terminal subline-terminal-gateway subline-terminald 읽어보기.txt "

echo "the programs"
for program in subline-terminal subline-terminald subline-terminal-gateway; do
    needs=$(ldd -r "$from/$program" 2>&1)
    printf '%s\n' "$needs" | sed 's/^/      | /'
    check "$program: every library it needs is here" "$(printf '%s\n' "$needs" | grep -c 'not found' || true)" 0
    check "$program: they have every symbol it needs" "$(printf '%s\n' "$needs" | grep -c 'undefined symbol' || true)" 0
    newest=$(objdump -T "$from/$program" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)
    check "$program: the newest glibc it needs ($newest) is no newer than $glibc" "$(printf '%s\n' "$newest" "$glibc" | sort -V | tail -1)" "$glibc"
    loader=$(readelf -l "$from/$program" | sed -n 's/.*program interpreter: \(.*\)\]/\1/p')
    case $loader in /lib/ld-linux-* | /lib64/ld-linux-*) known=yes ;; *) known=no ;; esac
    check "$program: its loader ($loader) is the one distributions have" "$known" yes
done

echo "the install"
code=0
said=$(bash "$from/install.sh" 2>&1) || code=$?
printf '%s\n' "$said" | sed 's/^/      | /'
check "the install ends well" "$code" 0
check "the command says the package's version" "$("$client" --version | cut -d' ' -f1,2)" "subline-terminal $version"
check "the short name is the command" "$("$PREFIX/bin/slt" --version)" "$("$client" --version)"
check "the desktop entry and the icon are installed" \
    "$(ls "$XDG_DATA_HOME/applications" "$XDG_DATA_HOME/icons/hicolor/scalable/apps" | tr '\n' ' ')" \
    "$XDG_DATA_HOME/applications: io.github.joonhoekim.SublineTerminal.desktop  $XDG_DATA_HOME/icons/hicolor/scalable/apps: io.github.joonhoekim.SublineTerminal.svg "

echo "a session without a window"
check "a session is made" "$("$client" new -d made)" made
source "$from/install-daemon.sh"
daemon_before_install "$client" no "" || true
daemon=$(printf '%s\n' "${daemon_found:-}" | sed -n 's/.* pid=\([0-9]*\).*/\1/p')
check "the daemon running is the installed build" "${daemon_kind:-}" same
check "the session is listed" "$("$client" ls | cut -f1)" made

if [ $failed = 0 ]; then echo "all passed"; else
    echo "$failed failed"
    exit 1
fi
