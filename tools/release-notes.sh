#!/usr/bin/env bash
# Writes the notes of a release to stdout, in Markdown:
#
#     tools/release-notes.sh [REF]        (tools/release-notes.sh v0.2.0; HEAD without REF)
#
# The subjects of the commits since the release before REF (the nearest tag v* before it),
# under the area each begins with ("Panes: ..."), the areas by name, and then the notes that
# every release has: the packages are not signed, and which Linux the package is for. The
# release's own commits ("Release: ...") are left out. The first release has no list.
# It needs the history and the tags (a full clone).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
ref=${1:-HEAD}
cd "$root"
glibc=$(sed -n 's/^glibc=//p' tools/package-linux.sh)

if before=$(git describe --tags --abbrev=0 --match 'v*' "$ref^" 2> /dev/null); then
    echo "## Changes since ${before#v}"
    # Each subject as "AREA<tab>TEXT", sorted by area with the commits of one in their order;
    # a subject that names no area sorts last ("~").
    git log --reverse --format=%s "$before..$ref" | awk '
        /^Release: / { next }
        match($0, /^[A-Z][A-Za-z0-9 ._\/-]*: /) { print substr($0, 1, RLENGTH - 2) "\t" substr($0, RLENGTH + 1); next }
        { print "~\t" $0 }
    ' | LC_ALL=C sort -s -t "$(printf '\t')" -k1,1 | awk -F '\t' '
        $1 != area { area = $1; printf "\n### %s\n\n", (area == "~" ? "Other" : area) }
        { print "- " substr($0, length($1) + 2) }
    '
else
    echo "The first published version."
fi

cat << EOF

## Packages

How to install each is in [Install](https://joonhoekim.github.io/subline-terminal/install/#installing-from-a-release).

- **macOS** (13 or later, Apple silicon and Intel): \`subline-terminal-macos-VERSION.zip\`. The app is signed ad hoc and is not notarised by Apple, so Gatekeeper refuses it as downloaded. \`bash install-app.sh\` in the unpacked folder takes the quarantine off and installs it.
- **Windows** (10 1809 or later, x64): \`subline-terminal-windows-VERSION-setup.exe\`, or the zip with \`install.ps1\`. Neither is signed, so SmartScreen asks once: "More info", then "Run anyway".
- **Linux** (Wayland; x86_64 and aarch64): \`subline-terminal-linux-ARCH-VERSION.tar.gz\`, for distributions with glibc $glibc or newer: Ubuntu 22.04 and later, Debian 12 and later, Arch Linux. \`bash install.sh\` in the unpacked folder installs it. NixOS does not run these programs: install from the flake.
- \`SHA256SUMS\` holds the checksums of the packages.
EOF
