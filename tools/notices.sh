#!/usr/bin/env bash
# Writes the notices a package carries for what is built into its programs.
#
#     tools/notices.sh OUT TARGET...
#
# OUT is the dependencies of the programs built for the TARGETs, each with its license's text
# (cargo-about with tools/notices.hbs), then the colour themes' notices
# (LICENSES/colour-themes.txt). A package names its own targets, so the crates of other platforms
# are not in its notices. A crate whose license is not in about.toml's accepted fails it.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
if [ $# -lt 2 ]; then
    echo "usage: tools/notices.sh OUT TARGET..." >&2
    exit 2
fi
if ! cargo about --version > /dev/null 2>&1; then
    echo "first: cargo install cargo-about --features cli" >&2
    exit 1
fi
out=$1
shift
case $out in /* | [A-Za-z]:*) ;; *) out=$PWD/$out ;; esac
targets=()
for target in "$@"; do targets+=(--target "$target"); done
(cd "$root" && cargo about generate --fail "${targets[@]}" tools/notices.hbs -o "$out")
{
    printf '================================================================================\n'
    cat "$root/LICENSES/colour-themes.txt"
} >> "$out"
