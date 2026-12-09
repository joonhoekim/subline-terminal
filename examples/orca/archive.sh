#!/usr/bin/env bash
# Ends the subline-terminal sessions that work in the worktree Orca is removing: those whose git
# work tree (`tree` in `ls --json`) is that worktree. Orca runs it as the archive script of
# orca.yaml (orca.yaml in this folder), in the worktree, before it removes it.
#
#   ORCA_WORKTREE_PATH   the worktree (Orca gives it; default: this folder).
#
# It always ends with 0: Orca does not remove a workspace whose archive script failed, and a
# missing command or daemon is no reason to keep one.

st=${SUBLINE_TERMINAL_BIN:-subline-terminal}
tree=$(cd "${ORCA_WORKTREE_PATH:-.}" 2>/dev/null && pwd -P) || exit 0
if ! command -v "$st" >/dev/null; then
    exit 0
fi
if ! command -v jq >/dev/null; then
    echo "subline-terminal sessions in $tree are left: reading their list needs jq" >&2
    exit 0
fi

# `ls` does not start a daemon: without one the list is empty.
"$st" ls --json 2>/dev/null | jq -r --arg tree "$tree" '.[] | select(.tree == $tree) | .name' |
    while IFS= read -r name; do
        "$st" kill "$name" && echo "ended the subline-terminal session $name"
    done
exit 0
