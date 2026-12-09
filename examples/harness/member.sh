#!/usr/bin/env bash
# shellcheck disable=SC1010  # `done` is a status here
# The member the harness starts when it is given no other: it stands in for an agent.
# It takes a line of work at its prompt, the name of a folder, counts what is in the folder
# and says how it stands. A program of any kind takes its place: see README.md.
st=${SUBLINE_TERMINAL_BIN:-subline-terminal}

# Counts the files and the folders of the folder $1, and leaves a line in $result.
# The pause after each name is there only so that the work takes long enough to be watched.
count() {
    local folder=$1 entry files=0 folders=0
    if [ ! -d "$folder" ]; then
        result="no folder $folder"
        return 1
    fi
    for entry in "$folder"/*; do
        [ -e "$entry" ] || continue
        if [ -d "$entry" ]; then folders=$((folders + 1)); else files=$((files + 1)); fi
        if [ $((files + folders)) -le 6 ]; then
            echo "  $entry"
            sleep 0.3
        fi
    done
    result="$folder: $files files, $folders folders"
}

me=${SUBLINE_TERMINAL_SESSION:-member}
echo "$me: ready"
# At rest, and ready for work: the orchestrator waits for this before it types.
"$st" status idle
while read -r -p '> ' work; do
    [ -n "$work" ] || continue
    # The sidebar shows the status and its note, and `wait` ends on the status.
    "$st" status busy "counting $work"
    count "$work"
    counted=$?
    echo "result: $result"
    # The result goes to a file where the orchestrator named a folder for the results. The
    # screen has it among whatever else was printed, and only as far as the scrollback.
    [ ! -d "${HARNESS_RESULTS:-}" ] || echo "$result" >"$HARNESS_RESULTS/$me"
    if [ "$counted" -eq 0 ]; then
        "$st" status done "$result"
    else
        "$st" status error "$result"
    fi
done
