#!/usr/bin/env bash
# Takes tools/release.sh, tools/release-check.sh and tools/release-notes.sh through a scratch
# clone of this repository: what release.sh refuses, the two commits and the tag it makes, that
# the program built at the tag says the release's day and the one after it says none, which
# tags release-check.sh takes, and the notes of a first release and of a later one. The clone
# has no remote, and this repository is not changed. The clone is of the last commit, with the
# three scripts as they are in the work tree.
#
# The programs are built in target/release-test of this repository, so a second run builds
# little.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
repo=$scratch/repo
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$root/target}/release-test
failed=0

check() {
    if [ "$2" = "$3" ]; then echo "ok    $1"; else
        echo "FAIL  $1: $2, not $3"
        failed=$((failed + 1))
    fi
}

# release VERSION: tools/release.sh in the clone, what it said in $said, how it ended in $code.
release() {
    code=0
    said=$("$repo/tools/release.sh" "$@" 2>&1) || code=$?
    printf '%s\n' "$said" | sed 's/^/      | /'
}

# The clone as files and refs: a release that was refused leaves it the same.
state() {
    git -C "$repo" status --porcelain
    git -C "$repo" show-ref
    cat "$repo/Cargo.toml" "$repo/Cargo.lock"
}

# commit SUBJECT: an empty commit in the clone.
commit() { git -C "$repo" commit --quiet --allow-empty --message "$1"; }

version_of() { git -C "$repo" show "$1:Cargo.toml" | sed -n 's/^version = "\(.*\)"/\1/p' | head -1; }
date_of() { git -C "$repo" show "$1:Cargo.toml" | sed -n 's/^date = "\(.*\)"/\1/p'; }
locked_of() { git -C "$repo" show "$1:Cargo.lock" | awk '/^name = "subline-terminal"$/ { getline; print; exit }'; }
# The first two words of --version, and the third when it is a day.
says() {
    cargo build --quiet --manifest-path "$repo/Cargo.toml" -p subline-terminal
    "$CARGO_TARGET_DIR/debug/subline-terminal" --version | sed -E 's/^([^ ]+ [^ ]+) \(([0-9]{4}-[0-9]{2}-[0-9]{2}), .*/\1 (\2)/; s/^([^ ]+ [^ ]+) \(protocol.*/\1/'
}

git clone --quiet "$root" "$repo"
git -C "$repo" remote remove origin
git -C "$repo" config user.name "release test"
git -C "$repo" config user.email "release-test@localhost"
git -C "$repo" checkout --quiet -B main
cp "$root/tools/release.sh" "$root/tools/release-check.sh" "$root/tools/release-notes.sh" "$repo/tools/"
if [ -n "$(git -C "$repo" status --porcelain)" ]; then
    git -C "$repo" add tools
    commit "Release: the scripts of the work tree"
fi

current=$(version_of HEAD)
version=${current%-dev}
IFS=. read -r major minor _ <<< "$version"
next="$major.$((minor + 1)).0-dev"
later=${next%-dev}
today=$(date +%Y-%m-%d)
echo "main carries $current"

echo "what is refused"
before=$(state)
release
check "no version ends with 2" "$code" 2
for word in v$version "$version-dev" "${version%.*}"; do
    release "$word"
    check "$word, which is no MAJOR.MINOR.PATCH, ends with 2" "$code" 2
done
release 0.0.0
check "a version older than main's ends with 1" "$code $(printf '%s\n' "$said" | grep -c "is older than $current")" "1 1"
git -C "$repo" checkout --quiet -b other
release "$version"
check "a branch that is not main ends with 1" "$code $(printf '%s\n' "$said" | grep -c 'a release is made on main')" "1 1"
git -C "$repo" checkout --quiet main
git -C "$repo" branch --quiet -D other
touch "$repo/new-file"
release "$version"
check "a work tree that is not clean ends with 1" "$code $(printf '%s\n' "$said" | grep -c 'the work tree is not clean')" "1 1"
rm "$repo/new-file"
check "nothing was changed" "$(state)" "$before"

echo "the release of $version"
head=$(git -C "$repo" rev-parse HEAD)
release "$version"
check "it ends well" "$code" 0
check "it says what to push" "$(printf '%s\n' "$said" | grep -c "git push --atomic origin main v$version$")" 1
check "it made two commits" "$(git -C "$repo" log --format=%s "$head..HEAD" | tr '\n' '|')" "Release: main carries $next|Release: $version|"
check "the tag is the first of them" "$(git -C "$repo" rev-parse "v$version^{commit}")" "$(git -C "$repo" rev-parse HEAD^)"
check "the work tree is clean" "$(git -C "$repo" status --porcelain)" ""
check "the tag's version" "$(version_of "v$version")" "$version"
check "the tag's day is today" "$(date_of "v$version")" "$today"
check "the tag's Cargo.lock has the version" "$(locked_of "v$version")" "version = \"$version\""
check "main's version after it" "$(version_of HEAD)" "$next"
check "main has no day" "$(date_of HEAD)" ""
check "main's Cargo.lock has the version" "$(locked_of HEAD)" "version = \"$next\""
check "the two commits change Cargo.toml and Cargo.lock only" "$(git -C "$repo" diff --name-only "$head" HEAD | tr '\n' ' ')" "Cargo.lock Cargo.toml "
check "and in them the version only" "$(git -C "$repo" diff "$head" HEAD | grep '^[-+][^-+]' | grep -cv '^[-+]version = ' || true)" 0
check "the program after the release says no day" "$(says)" "subline-terminal $next"
git -C "$repo" checkout --quiet "v$version"
check "the program of the release says its day" "$(says)" "subline-terminal $version ($today)"

echo "what a tag has to be (tools/release-check.sh)"
# checked TAG: tools/release-check.sh in the clone, how it ended and what it said.
checked() { "$repo/tools/release-check.sh" "$1" 2>&1 || echo "ended with $?"; }
check "the tag is the release it names" "$(checked "v$version")" "$version ($today)"
check "another tag is not" "$(checked "v$later" | tr '\n' ' ')" "no release: the tag is v$later and the version is $version (its tag is v$version) ended with 1 "
sed '/^date = /d' "$repo/Cargo.toml" > "$repo/Cargo.toml.new"
mv "$repo/Cargo.toml.new" "$repo/Cargo.toml"
check "a release without its day is not" "$(checked "v$version" | tail -1)" "ended with 1"
git -C "$repo" checkout --quiet -- Cargo.toml
git -C "$repo" checkout --quiet main
check "a version between releases is not" "$(checked "v$next" | tr '\n' ' ')" "no release: the version is $next, one between releases ended with 1 "
before=$(state)
release "$version"
check "the same version again ends with 1" "$code $(printf '%s\n' "$said" | grep -c "the tag v$version is there already")" "1 1"
check "nothing was changed" "$(state)" "$before"

echo "the notes"
notes=$("$repo/tools/release-notes.sh" "v$version")
check "the first release has no list" "$(printf '%s\n' "$notes" | head -1)" "The first published version."
check "it has the notes on the packages" "$(printf '%s\n' "$notes" | grep -c 'not notarised\|SmartScreen\|glibc [0-9.]* or newer\|NixOS')" 3
commit "Panes: the first"
commit "a subject that names no area"
commit "Docs: the second"
commit "Panes: the third"
release "$later"
check "the release after it ends well" "$code" 0
notes=$("$repo/tools/release-notes.sh" "v$later")
printf '%s\n' "$notes" | sed 's/^/      | /'
check "a later release lists the subjects since the one before, by area" "$(printf '%s\n' "$notes" | sed -n '1,/^## Packages/p' | grep -v '^$' | tr '\n' '|')" \
    "## Changes since $version|### Docs|- the second|### Panes|- the first|- the third|### Other|- a subject that names no area|## Packages|"

if [ $failed = 0 ]; then echo "all passed"; else
    echo "$failed failed"
    exit 1
fi
