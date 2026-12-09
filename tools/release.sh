#!/usr/bin/env bash
# Prepares a release in the repository this script is in (docs/releasing.md):
#
#     tools/release.sh VERSION        (tools/release.sh 0.1.0)
#
# It makes two commits on main and a tag between them:
#   "Release: VERSION": the workspace's version is VERSION and its day is today (Cargo.toml,
#   Cargo.lock), tagged vVERSION;
#   "Release: main carries NEXT-dev": the version is the next minor with -dev, and has no day.
# Nothing is pushed: it prints what to push. The pushed tag starts
# .github/workflows/release.yml.
#
# It changes nothing and fails when the work tree is not clean, the branch is not main, the
# tag is there already, or VERSION is not MAJOR.MINOR.PATCH or is older than the version main
# carries. tools/release-test.sh takes it through a scratch clone.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
if [ $# != 1 ] || ! printf '%s\n' "$1" | grep -Eqx '(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)'; then
    echo "usage: tools/release.sh VERSION (MAJOR.MINOR.PATCH, as 0.1.0)" >&2
    exit 2
fi
version=$1
cd "$root"

current=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ "$(git symbolic-ref --short -q HEAD)" != main ]; then
    echo "nothing was changed: a release is made on main" >&2
    exit 1
fi
if [ -n "$(git status --porcelain)" ]; then
    echo "nothing was changed: the work tree is not clean" >&2
    exit 1
fi
if git rev-parse -q --verify "refs/tags/v$version" > /dev/null; then
    echo "nothing was changed: the tag v$version is there already" >&2
    exit 1
fi
case $current in
    *-dev) ;;
    *)
        echo "nothing was changed: main carries $current, not a -dev version" >&2
        exit 1
        ;;
esac
if [ "$(printf '%s\n' "${current%-dev}" "$version" | sort -V | tail -1)" != "$version" ]; then
    echo "nothing was changed: $version is older than $current, which main carries" >&2
    exit 1
fi

# set_version VERSION [DATE]: the workspace's version, and the day of the release (none
# without DATE), in Cargo.toml; Cargo.lock follows.
set_version() {
    awk -v version="$1" -v date="${2:-}" '
        /^version = "/ && !done { print "version = \"" version "\""; done = 1; next }
        /^\[/ { release = ($0 == "[workspace.metadata.release]") }
        release && /^date[ =]/ { next }
        { print }
        release && /^\[/ && date != "" { print "date = \"" date "\"" }
    ' Cargo.toml > Cargo.toml.new
    mv Cargo.toml.new Cargo.toml
    cargo update --quiet --offline --workspace
}

IFS=. read -r major minor _ <<< "$version"
next="$major.$((minor + 1)).0-dev"

set_version "$version" "$(date +%Y-%m-%d)"
git commit --quiet --all --message "Release: $version"
git tag --annotate "v$version" --message "subline-terminal $version"
set_version "$next"
git commit --quiet --all --message "Release: main carries $next"

cat << EOF
made the commit of $version, its tag v$version, and the commit of $next. Nothing was pushed.
To start the release (.github/workflows/release.yml makes the packages and a draft release):
    git push --atomic origin main v$version
EOF
