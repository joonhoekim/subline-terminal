#!/usr/bin/env bash
# Checks that the work tree is the release a tag names, before packages are made from it:
#
#     tools/release-check.sh TAG          (tools/release-check.sh v0.1.0)
#
# It fails, saying why, when TAG is not v and the workspace's version, when that version is
# one between releases (-dev), or when the release has no day (tools/release.sh sets both).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
if [ $# != 1 ]; then
    echo "usage: tools/release-check.sh TAG" >&2
    exit 2
fi
tag=$1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
date=$(sed -n 's/^date = "\(.*\)"/\1/p' "$root/Cargo.toml")
case $version in
    *-dev)
        echo "no release: the version is $version, one between releases" >&2
        exit 1
        ;;
esac
if [ "$tag" != "v$version" ]; then
    echo "no release: the tag is $tag and the version is $version (its tag is v$version)" >&2
    exit 1
fi
if ! printf '%s\n' "$date" | grep -Eqx '[0-9]{4}-[0-9]{2}-[0-9]{2}'; then
    echo "no release: $version has no day (date under [workspace.metadata.release] in Cargo.toml)" >&2
    exit 1
fi
echo "$version ($date)"
