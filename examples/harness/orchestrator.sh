#!/usr/bin/env bash
# shellcheck disable=SC1010  # `done` is a status here
# An orchestrator: it starts a member in a pane beside it for each piece of work, types the
# work into the member, waits for it, reads the result back and prints a summary.
# Run it in a subline-terminal session. README.md says what to watch while it runs.
#
#   orchestrator.sh [--keep] [WORK...]
#
#   WORK            a piece of work for one member. For the member of this folder it is the
#                   name of a folder. Without any: the first three folders of this one.
#   --keep          leaves the members open at the end, to look at and to type into.
#   HARNESS_MEMBER  the command line of the member's program, in place of member.sh.
#   HARNESS_PACE    the seconds it rests between two commands (default 0.7). It is there
#                   for the eye only: 0 runs the same without the rests.
#   HARNESS_TIMEOUT how long it waits for one member (default 5m).

# The session's programs are given the command's path, for when it is not on PATH.
st=${SUBLINE_TERMINAL_BIN:-subline-terminal}
here=$(cd "$(dirname "$0")" && pwd)
pace=${HARNESS_PACE:-0.7}
timeout=${HARNESS_TIMEOUT:-5m}
member=("$here/member.sh")
[ -z "${HARNESS_MEMBER:-}" ] || member=(sh -c "$HARNESS_MEMBER")

keep=
if [ "${1:-}" = --keep ]; then
    keep=1
    shift
fi
case ${1:-} in
    -*)
        sed -n '3,/^$/s/^# \{0,1\}//p' "$0" >&2
        exit 2
        ;;
esac

if ! command -v "$st" >/dev/null; then
    echo "harness: there is no $st command: install subline-terminal first" >&2
    exit 1
fi
# `self` ends with 1 outside a session. There, `status` and `say` fail, a member has no pane
# to be shown in and nothing moves along a border.
if ! "$st" self >/dev/null 2>&1; then
    echo "harness: this is not a subline-terminal session: run it in one of its windows" >&2
    exit 1
fi

if [ $# -eq 0 ]; then
    for folder in */; do
        [ -d "$folder" ] && [ $# -lt 3 ] && set -- "$@" "${folder%/}"
    done
    [ $# -gt 0 ] || set -- .
fi

# A folder the members write their results to, each to a file with its session's name. A
# session started beside this one has this program's environment and folder.
HARNESS_RESULTS=$(mktemp -d) || exit 1
export HARNESS_RESULTS

# Whichever way this ends, the members it started are ended with it: an ended session stays
# in the list until `kill` removes it.
names=()
clean_up() {
    rm -rf "$HARNESS_RESULTS"
    [ -z "$keep" ] || return
    for name in "${names[@]}"; do
        "$st" kill "$name" 2>/dev/null
    done
}
trap clean_up EXIT
trap 'exit 130' INT TERM

# `status` is what the sidebar shows beside this session and what `peers` gives the others.
"$st" status busy "starting $# members"

# 1. A member for each piece of work. `run --beside` opens the session as a pane in this
#    window and leaves the keys here. It prints the name the session got, which is not the
#    name asked for when that one is taken. Where no pane can be shown it says why on stderr
#    and the member runs all the same.
for work in "$@"; do
    name=$("$st" run --beside --name "member-$((${#names[@]} + 1))" -- "${member[@]}") || exit 1
    names+=("$name")
    echo "started $name"
    sleep "$pace"
done

# 2. The work, typed into each member. Each of these three commands is a message between
#    this session and the member's, and shows as a mark along the borders between the two
#    panes: what is typed goes out in one colour, what is read comes back in another.
"$st" status busy "handing out the work"
i=0
for work in "$@"; do
    name=${names[$i]}
    i=$((i + 1))
    # A program that has just started is not ready for keys. It is at rest when it is.
    "$st" wait "$name" --for idle,waiting --timeout 30 >/dev/null
    sleep "$pace"
    # `send` types the text as it is. The Enter at its end is part of the text.
    "$st" send "$name" "$work"$'\r'
    echo "$name <- $work"
    sleep "$pace"
    # The member has the work once it is busy. Waiting for that here keeps the wait of
    # step 3 from ending on the rest the member was at before it got the work. A member
    # that tells `done` or `error` may be there already.
    "$st" wait "$name" --for busy,done,error,ended --timeout 10 >/dev/null
    sleep "$pace"
done

# 3. Each member waited for, and its result read. `wait` prints the state it ended on.
#    The result is the file the member wrote. A member that wrote none has its screen read:
#    `capture` prints the screen's last lines, each as the member printed it however narrow
#    its pane is. The last three that are not empty are taken, as one line.
"$st" status busy "waiting for $# members"
failed=0
summary=
for name in "${names[@]}"; do
    state=$("$st" wait "$name" --for idle,waiting,done,error,ended --timeout "$timeout")
    [ -n "$state" ] || state=timeout
    sleep "$pace"
    if [ -s "$HARNESS_RESULTS/$name" ]; then
        result=$(tail -n 1 "$HARNESS_RESULTS/$name")
    else
        result=$("$st" capture "$name" -n 20 | grep . | tail -n 3 | paste -sd '|' -)
    fi
    case $state in
        error | ended | timeout) failed=$((failed + 1)) ;;
    esac
    line=$(printf '%-9s %-5s %s' "$name" "$state" "$result")
    echo "$name -> $state"
    summary="$summary$line"$'\n'
    # `say` gives the sidebar this session's last line.
    "$st" say "$line"
    sleep "$pace"
done

# 4. The summary. The status told lasts as long as this program does.
echo
printf '%s' "$summary"
if [ "$failed" -eq 0 ]; then
    echo "all $# members are done"
    "$st" status done "$# members are done"
else
    echo "$failed of $# members did not finish"
    "$st" status error "$failed of $# members did not finish"
fi

if [ -n "$keep" ]; then
    echo "the members stay open: type into one"
    echo "to end one: subline-terminal kill NAME"
fi
[ "$failed" -eq 0 ]
