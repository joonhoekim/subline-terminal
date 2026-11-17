//! The shells' integration the daemon gives the sessions it starts, and what it types to them.

/// bash's integration, which the daemon gives every bash it starts after the user's ~/.bashrc
/// (and `subline-terminal shell-integration bash` prints): prompt marks (OSC 133) and the folder
/// (OSC 7) for jumping between commands and opening new windows there; the prompt itself from
/// `subline-terminal prompt` (the settings' prompt.theme), or as bash had it when that says
/// nothing ("shell"); the last command's status and time for it; a key ([`REDRAW`]) to draw
/// the prompt again; where a command starts and how it ended (133 C, D).
pub const BASH: &str = r#"if [ "$TERM_PROGRAM" = subline-terminal ] && [ "${__st_on:-0}" -lt 3 ]; then
    # Over an older integration: its hooks stay, the functions are redefined.
    if [ -z "${__st_on:-}" ]; then
        __st_own=$PS1
        PS0='${PS1:$((__st_t0=${EPOCHREALTIME/./}, 0)):0}'"${PS0:-}"
        PROMPT_COMMAND="__st_status${PROMPT_COMMAND:+;$PROMPT_COMMAND};__st_prompt"
    fi
    # A command starts: its mark, before what it writes.
    [[ ${PS0:-} == *'133;C'* ]] || PS0='\e]133;C\a'"${PS0:-}"
    __st_on=3
    __st_bin=${SUBLINE_TERMINAL_BIN:-subline-terminal}
    __st_status() {
        __st_s=$?
        __st_d=
        if [ -n "${__st_t0:-}" ]; then
            __st_d=$(( (${EPOCHREALTIME/./} - __st_t0) / 1000 ))
            __st_t0=
            printf '\e]133;D;%s\a' "$__st_s"
        fi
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
        PS1='\[\e]133;A;redo\a\]'"${p:-$__st_own}"'\[\e]133;B\a\]'
        __st_set=$PS1
    }
    # The terminal's key to draw the prompt again: the line typed is put aside, an empty line
    # accepted (a new prompt), the line given back where the cursor was.
    __st_aside() { __st_line=$READLINE_LINE __st_point=$READLINE_POINT READLINE_LINE= READLINE_POINT=0 __st_again=1; }
    __st_back() { READLINE_LINE=$__st_line READLINE_POINT=$__st_point; }
    for __st_m in emacs vi-insert; do
        bind -m $__st_m -x '"\e[57401~": __st_aside' 2>/dev/null
        bind -m $__st_m '"\e[57402~": accept-line' 2>/dev/null
        bind -m $__st_m -x '"\e[57403~": __st_back' 2>/dev/null
        bind -m $__st_m '"\e[57400~": "\e[57401~\e[57402~\e[57403~"' 2>/dev/null
    done
fi
"#;

/// PowerShell's integration, which the daemon gives every PowerShell it starts after the user's
/// profile (and `subline-terminal shell-integration powershell` prints): the prompt's marks
/// (OSC 133, with the last command's status, and where a command starts when PSReadLine reads
/// it) and the folder (OSC 7) around the prompt the user has.
pub const POWERSHELL: &str = r#"if ($env:TERM_PROGRAM -eq 'subline-terminal' -and -not $global:__st_on) {
    $global:__st_on = $true
    $global:__st_own = $function:prompt
    function global:prompt {
        $status = if ($?) { 0 } elseif ($global:LASTEXITCODE) { $global:LASTEXITCODE } else { 1 }
        $code = $global:LASTEXITCODE
        $e = [char]27; $a = [char]7
        $out = if ($global:__st_ran) { "$e]133;D;$status$a" } else { '' }
        $global:__st_ran = $true
        $here = $ExecutionContext.SessionState.Path.CurrentLocation
        if ($here.Provider.Name -eq 'FileSystem' -and -not $here.ProviderPath.StartsWith('\\')) {
            $out += "$e]7;file://$env:COMPUTERNAME/" + ($here.ProviderPath -replace '\\', '/' -replace '%', '%25' -replace ' ', '%20') + $a
        }
        $own = & $global:__st_own
        $global:LASTEXITCODE = $code
        "$out$e]133;A$a$own$e]133;B$a"
    }
    if (Test-Path Function:\PSConsoleHostReadLine) {
        $global:__st_read = $function:PSConsoleHostReadLine
        function global:PSConsoleHostReadLine {
            $line = & $global:__st_read
            [Console]::Write("$([char]27)]133;C$([char]7)")
            $line
        }
    }
}
"#;

/// What the daemon types to a shell at its prompt to have the prompt drawn again.
/// What a terminal is put back to before a session is drawn on it as bytes and after: the main
/// screen, no mouse, paste, focus or kitty keyboard reports, normal cursor keys and keypad, the
/// cursor shown, plain text.
pub const RESET: &str = "\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1004l\x1b[?1016l\x1b[?2031l\x1b[?2048l\x1b[=0;1u\x1b[?1l\x1b>\x1b[?25h\x1b[0 q\x1b[0m";

pub const REDRAW: &[u8] = b"\x1b[57400~";
