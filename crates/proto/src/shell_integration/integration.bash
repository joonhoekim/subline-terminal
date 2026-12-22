if { [ "${TERM_PROGRAM:-}" = subline-terminal ] || [ "${TERM_PROGRAM:-}" = subline-terminal+kitty ]; } && [ "${__st_on:-0}" -lt 5 ]; then
    # Where a command starts, its time and the key to draw the prompt again need bash 5 (PS0,
    # EPOCHREALTIME, READLINE_LINE, ${var@P}): an older one (macOS's 3.2) has the marks of its
    # prompts, its folder and how each command ended.
    __st_full=
    (( BASH_VERSINFO[0] >= 5 )) && __st_full=1
    # Over an older integration: its hooks stay, the functions are redefined.
    if [ -z "${__st_on:-}" ]; then
        __st_own=$PS1
        [ -n "$__st_full" ] && PS0='${PS1:$((__st_t0=${EPOCHREALTIME/./}, 0)):0}'"${PS0:-}"
        # From 5.1 the hooks may be an array: all of the user's go between.
        if (( BASH_VERSINFO[0] > 5 || (BASH_VERSINFO[0] == 5 && BASH_VERSINFO[1] >= 1) )); then
            PROMPT_COMMAND=(__st_status "${PROMPT_COMMAND[@]}" __st_prompt)
        else
            # On lines of their own: the user's may end in a semicolon or a comment.
            PROMPT_COMMAND="__st_status"$'\n'"${PROMPT_COMMAND:-}"$'\n'"__st_prompt"
        fi
    fi
    # A command starts: its mark, before what it writes.
    [ -z "$__st_full" ] || [[ ${PS0:-} == *'133;C'* ]] || PS0='\e]133;C\a'"${PS0:-}"
    __st_on=5
    __st_bin=${SUBLINE_TERMINAL_BIN:-subline-terminal}
    __st_status() {
        __st_s=$?
        __st_d=
        if [ -n "${__st_t0:-}" ]; then
            __st_d=$(( (${EPOCHREALTIME/./} - __st_t0) / 1000 ))
            __st_t0=
            printf '\e]133;D;%s\a' "$__st_s"
        fi
        # Without PS0 the prompt says whether a command ran: __st_n is the number (\#) of the
        # command the prompt before this one was for, empty before the first.
        __st_end=
        __st_n=${__st_n:-}
        [ -z "$__st_full" ] && [ -n "$__st_n" ] && __st_end=$'\e]133;D;'$__st_s$'\a'
        printf '\e]7;file://%s%s\a' "${HOSTNAME:-}" "${PWD// /%20}"
        return $__st_s
    }
    __st_prompt() {
        local p
        # A prompt the shell's own setup made since (as starship's does each time) is its own.
        [ "$PS1" != "${__st_set:-}" ] && __st_own=$PS1
        # Drawn again (the terminal's key, below): the old prompt's rows go first.
        if [ -n "${__st_again:-}" ]; then
            local old=${__st_set@P}
            local rows=${old//[!$'\n']/}
            printf '\e[%dA\r\e[J' $(( ${#rows} + 1 ))
            __st_again=
        fi
        p=$("$__st_bin" prompt --status "$__st_s" --duration "${__st_d:-}" 2>/dev/null) || p=
        # What a program killed while it ran left on (the mouse, focus and size reports, kitty's
        # keys, a hidden cursor) goes, before the prompt; not bracketed paste, which readline has
        # just turned on.
        PS1='\[\e[?1000l\e[?1002l\e[?1003l\e[?1005l\e[?1006l\e[?1016l\e[?1004l\e[?2048l\e[?2031l\e[<99u\e[?25h\]'
        # How the command ended, when the command's number moved on since the last prompt: an
        # empty line or an interrupted one ran nothing.
        [ -n "$__st_full" ] || PS1+='\[${__st_end:$(( (\# == __st_n) * ${#__st_end} ))}${__st_end:$(( (__st_n = \#) * 0 )):0}\]'
        PS1+='\[\e]133;A'"${__st_full:+;redo}"'\a\]'"${p:-$__st_own}"'\[\e]133;B\a\]'
        __st_set=$PS1
        # A line continued (PS2) says so as its prompt is expanded, until the next prompt.
        __st_two=
        [ -z "$__st_full" ] || [[ ${PS2:-} == *__st_two=* ]] || PS2='${PS2:$((__st_two=1, 0)):0}'"${PS2:-}"
    }
    # The terminal's key to draw the prompt again: the line typed is put aside, an empty line
    # accepted (a new prompt), the line given back where the cursor was. At a line continued
    # nothing is accepted: an empty line would go into the command, and no prompt comes to draw.
    __st_aside() {
        __st_line=$READLINE_LINE __st_point=$READLINE_POINT
        if [ -n "${__st_two:-}" ]; then
            bind '"\e[57402~": ""'
        else
            bind '"\e[57402~": accept-line'
            READLINE_LINE= READLINE_POINT=0 __st_again=1
        fi
    }
    __st_back() { READLINE_LINE=$__st_line READLINE_POINT=$__st_point; }
    [ -n "$__st_full" ] && for __st_m in emacs vi-insert; do
        bind -m $__st_m -x '"\e[57401~": __st_aside' 2>/dev/null
        bind -m $__st_m '"\e[57402~": accept-line' 2>/dev/null
        bind -m $__st_m -x '"\e[57403~": __st_back' 2>/dev/null
        bind -m $__st_m '"\e[57400~": "\e[57401~\e[57402~\e[57403~"' 2>/dev/null
    done
    # The settings ask for the integration over ssh: a plain `ssh HOST` at a terminal starts
    # bash there with it. Anything else (a command, a forward, -N, -T, a RemoteCommand of the
    # user's) is ssh as it is; so is a line this cannot read for certain.
    if [ "${SUBLINE_TERMINAL_SSH:-}" = 1 ]; then
        ssh() {
            local a skip= host= plain=1 there=
            [ -t 0 ] && [ -t 1 ] || plain=
            for a in "$@"; do
                if [ -n "$skip" ]; then skip=; continue; fi
                case $a in
                    -*[NTfGVQOsW]*) plain= ;;
                    -*[BbcDEeFIiJLlmopRSw]) skip=1 ;;
                    -*) ;;
                    *) if [ -z "$host" ]; then host=$a; else plain=; fi ;;
                esac
            done
            [ -n "$host" ] || plain=
            if [ -n "$plain" ] && command ssh -G "$@" 2>/dev/null | grep -qi '^remotecommand '; then plain=; fi
            [ -n "$plain" ] && there=$("$__st_bin" shell-integration ssh 2>/dev/null)
            if [ -n "$there" ]; then command ssh -t "$@" "$there"; else command ssh "$@"; fi
        }
    fi
fi
