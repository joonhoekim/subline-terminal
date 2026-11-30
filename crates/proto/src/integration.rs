//! The shells' integration the daemon gives the sessions it starts, and what it types to them.

/// bash's integration, which the daemon gives every bash it starts after the user's ~/.bashrc
/// (and `subline-terminal shell-integration bash` prints): prompt marks (OSC 133) and the folder
/// (OSC 7) for jumping between commands and opening new windows there; the prompt itself from
/// `subline-terminal prompt` (the settings' prompt.theme), or as bash had it when that says
/// nothing ("shell"); the last command's status and time for it; a key ([`REDRAW`]) to draw
/// the prompt again; where a command starts and how it ended (133 C, D).
pub const BASH: &str = r#"if [ "$TERM_PROGRAM" = subline-terminal ] && [ "${__st_on:-0}" -lt 3 ]; then
    # Where a command starts and ends, its time and the key to draw the prompt again need bash 5
    # (PS0, EPOCHREALTIME, READLINE_LINE, ${var@P}): an older one (macOS's 3.2) has the marks
    # of its prompts and its folder.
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
        # What a program killed while it ran left on (the mouse, focus and size reports, kitty's
        # keys, a hidden cursor) goes, before the prompt; not bracketed paste, which readline has
        # just turned on.
        PS1='\[\e[?1000l\e[?1002l\e[?1003l\e[?1005l\e[?1006l\e[?1016l\e[?1004l\e[?2048l\e[?2031l\e[<99u\e[?25h\]'
        PS1+='\[\e]133;A'"${__st_full:+;redo}"'\a\]'"${p:-$__st_own}"'\[\e]133;B\a\]'
        __st_set=$PS1
    }
    # The terminal's key to draw the prompt again: the line typed is put aside, an empty line
    # accepted (a new prompt), the line given back where the cursor was.
    __st_aside() { __st_line=$READLINE_LINE __st_point=$READLINE_POINT READLINE_LINE= READLINE_POINT=0 __st_again=1; }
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
"#;

/// What bash reads at the far end of ssh before the integration: what a login bash reads.
const BASH_FAR_START: &str = "[ -f /etc/profile ] && . /etc/profile
if [ -f ~/.bash_profile ]; then . ~/.bash_profile
elif [ -f ~/.bash_login ]; then . ~/.bash_login
elif [ -f ~/.profile ]; then . ~/.profile
fi
";

/// The command the wrapped `ssh` runs at the far end: bash with the integration when bash and
/// base64 are there, else the login shell as ssh would have started it. The integration goes
/// in the command line, as base64 so that no shell's quoting bends it; nothing is written there.
pub fn ssh_command() -> String {
    let rc = base64(format!("{BASH_FAR_START}{BASH}").as_bytes());
    format!(
        "command -v bash >/dev/null 2>&1 && command -v base64 >/dev/null 2>&1 && exec env TERM_PROGRAM=subline-terminal bash -c 'exec bash --rcfile <(echo {rc} | base64 -d) -i'; exec \"${{SHELL:-sh}}\" -l"
    )
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { TABLE[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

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
        # What a program killed while it ran left on (the mouse, focus and size reports, kitty's
        # keys, a hidden cursor) goes.
        $left = "$e[?1000l$e[?1002l$e[?1003l$e[?1005l$e[?1006l$e[?1016l$e[?1004l$e[?2048l$e[?2031l$e[<99u$e[?25h"
        "$out$left$e]133;A$a$own$e]133;B$a"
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

/// What a terminal is put back to before a session is drawn on it as bytes and after: the main
/// screen, no mouse, paste, focus or kitty keyboard reports, normal cursor keys and keypad, the
/// cursor shown, plain text, wrapped and not inserted, ASCII, its own colours.
pub const RESET: &str = "\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1004l\x1b[?1016l\x1b[?2031l\x1b[?2048l\x1b[=0;1u\x1b[?1l\x1b>\x1b[?25h\x1b[0 q\x1b[0m\x1b[?7h\x1b[4l\x1b[20l\x1b[?1005l\x1b(B\x1b)B\x1b*B\x1b+B\x0f\x1b]104\x1b\\\x1b]110\x1b\\\x1b]111\x1b\\\x1b]112\x1b\\";

/// What the daemon types to a shell at its prompt to have the prompt drawn again.
pub const REDRAW: &[u8] = b"\x1b[57400~";

#[cfg(test)]
mod tests {
    #[test]
    fn base64_pads_what_does_not_fill_three_bytes() {
        let text = |s: &str| super::base64(s.as_bytes());
        assert_eq!([text(""), text("f"), text("fo"), text("foo"), text("foob")], ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
    }
}
