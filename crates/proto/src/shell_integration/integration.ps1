if (($env:TERM_PROGRAM -cin 'subline-terminal', 'subline-terminal+kitty') -and -not $global:__st_on) {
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
