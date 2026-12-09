#!/usr/bin/env bash
# shellcheck disable=SC1010  # `done` is a status here
# Shows Orca's agents as one session: the session's status says whether an agent waits for the
# user or works, its last lines name those agents, and its screen lists every agent.
# Run it in a subline-terminal session, for example:
#
#   subline-terminal run -d --name orca -- examples/orca/summary.sh
#
#   --once                  reads Orca once, tells it and ends.
#   ORCA_CLI_COMMAND        the orca command (Orca gives it to its terminals; default: orca).
#   ORCA_SUMMARY_INTERVAL   the seconds between two reads (default 5).

st=${SUBLINE_TERMINAL_BIN:-subline-terminal}
orca=${ORCA_CLI_COMMAND:-orca}
interval=${ORCA_SUMMARY_INTERVAL:-5}
once=
case ${1:-} in
    --once) once=1 ;;
    '') ;;
    *)
        sed -n '3,/^$/s/^# \{0,1\}//p' "$0" >&2
        exit 2
        ;;
esac

if ! "$st" self >/dev/null 2>&1; then
    echo "orca summary: run it in a subline-terminal session: $st run -d --name orca -- $0" >&2
    exit 1
fi
if ! command -v jq >/dev/null; then
    echo "orca summary: it reads Orca's JSON with jq, and there is no jq" >&2
    exit 1
fi

# One line for each agent, the ones that wait first: its state, workspace and agent, with tabs.
agents='.result.agents
    | map({s: .state, w: (.workspace // .repo // "-"), a: (.agent // "agent"),
           r: ({blocked: 0, waiting: 0, working: 1, done: 2}[.state] // 3)})
    | sort_by(.r, .w) | .[] | "\(.s)\t\(.w)\t\(.a)"'

# The status and the last lines are told only when they change: telling the same again is noise.
# `idle` does not replace a `done` told, so `clear` takes that back first.
told=
said=
tell() {
    [ "$1|$2" = "$told" ] && return
    told="$1|$2"
    [ "$1" = idle ] && "$st" status clear
    "$st" status "$1" "$2"
}
say() {
    [ "$1" = "$said" ] && return
    said=$1
    if [ -n "$1" ]; then "$st" say "$1"; else "$st" say; fi
}

while :; do
    if json=$("$orca" agent list --json 2>/dev/null) && rows=$(jq -r "$agents" <<<"$json" 2>/dev/null); then
        waiting=0 working=0 total=0 lines=
        while IFS=$'\t' read -r state workspace agent; do
            [ -n "$state" ] || continue
            total=$((total + 1))
            case $state in
                blocked | waiting) waiting=$((waiting + 1)) line="$workspace: $agent waits" ;;
                working) working=$((working + 1)) line="$workspace: $agent works" ;;
                *) continue ;;
            esac
            lines=${lines:+$lines$'\n'}$line
        done <<<"$rows"

        printf '\033[H\033[2J'
        echo "Orca agents, $(date +%H:%M:%S)"
        echo
        if [ "$total" -eq 0 ]; then
            echo "none"
        else
            while IFS=$'\t' read -r state workspace agent; do
                printf '%-8s %-28s %s\n' "$state" "$workspace" "$agent"
            done <<<"$rows"
        fi

        if [ "$waiting" -gt 0 ]; then
            tell waiting "$waiting of $total agents wait"
        elif [ "$working" -gt 0 ]; then
            tell busy "$working of $total agents work"
        elif [ "$total" -gt 0 ]; then
            tell done "every agent is done ($total)"
        else
            tell idle "no agents"
        fi
        say "$(head -n 4 <<<"$lines")"
    else
        tell idle "Orca does not answer"
        say "Orca does not answer: is it running?"
    fi
    [ -n "$once" ] && break
    sleep "$interval"
done
