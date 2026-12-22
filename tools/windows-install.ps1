# Installs the three programs beside this script (or in -From) into -Prefix (default
# %LOCALAPPDATA%\Programs\subline-terminal), on the user's PATH, with a Start menu entry; then a
# daemon running with no sessions gives way to the new one, and one with sessions stays as it is.
# tools/install.sh runs it on a build; package-windows.sh puts it in the zip as install.ps1.
#
#     powershell -ExecutionPolicy Bypass -File install.ps1 [-EndSessions] [-Short NAMES | -NoShort]
#
# The command has a short name too, slt.exe, a copy of subline-terminal.exe beside it. -Short
# NAMES installs those names in its place (-Short slt,st), -NoShort none.
#
# Before anything is replaced the daemon running is asked what it is. One that cannot hand its
# sessions to this version (it is from before the first published protocol) stops the install,
# which replaced nothing and ends with 3; -EndSessions installs, ending that daemon and its
# sessions. An install after which the daemon could not give way says so and ends with 4.
# -Again is what the person is told to run for -EndSessions, when another script ran this one.

param(
    [string]$From = $PSScriptRoot,
    [string]$Prefix = (Join-Path $env:LOCALAPPDATA "Programs\subline-terminal"),
    [switch]$EndSessions,
    [string]$Short = "slt",
    [switch]$NoShort,
    [string]$Again = "powershell -ExecutionPolicy Bypass -File install.ps1 -EndSessions"
)

$ErrorActionPreference = "Stop"
$exes = "subline-terminal", "subline-terminalw", "subline-terminald", "subline-terminal-gateway"
foreach ($exe in $exes) {
    if (-not (Test-Path (Join-Path $From "$exe.exe"))) { throw "no $exe.exe in $From" }
}
$names = @()
if (-not $NoShort) { $names = @($Short -split "," | Where-Object { $_ }) }
foreach ($name in $names) {
    if ($exes -contains $name -or $name -notmatch '^[A-Za-z0-9_][A-Za-z0-9._-]*$') {
        [Console]::Error.WriteLine("-Short takes names with commas between them (slt,st), not '$name'")
        exit 2
    }
}

# Runs subline-terminal: how it ended, and in $said what it wrote, its errors too. What a
# program writes to stderr would end this script while errors stop it.
function Ask([string]$Exe, [string[]]$Words) {
    $before = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try { $script:said = (& $Exe @Words 2>&1 | ForEach-Object { "$_" }) -join "`n" }
    finally { $ErrorActionPreference = $before }
    return $LASTEXITCODE
}

# The daemon on the socket the commands use, asked through the subline-terminal about to be
# installed: nothing is changed.
$kinds = @{ 0 = "same"; 10 = "none"; 11 = "restartable"; 12 = "incompatible"; 13 = "newer" }
$code = Ask (Join-Path $From "subline-terminal.exe") @("daemon", "status")
$found = $said
if (-not $kinds.ContainsKey($code)) {
    [Console]::Error.WriteLine("nothing was installed: the daemon running could not be asked what it is (daemon status ended with $code)")
    exit 1
}
$kind = $kinds[$code]
if ($kind -eq "incompatible" -and -not $EndSessions) {
    [Console]::Error.WriteLine("nothing was installed: the subline-terminald running cannot hand its sessions to this version")
    [Console]::Error.WriteLine("($found; it is from before the first published protocol).")
    [Console]::Error.WriteLine("It and the windows open on it go on as they are. Installing ends that daemon, and its sessions")
    [Console]::Error.WriteLine("end with it:")
    [Console]::Error.WriteLine("    $Again")
    exit 3
}

New-Item -ItemType Directory -Force $Prefix | Out-Null
Get-ChildItem $Prefix -Filter *.old | ForEach-Object { try { Remove-Item $_.FullName -Force } catch {} }
foreach ($exe in $exes) {
    $to = Join-Path $Prefix "$exe.exe"
    # A running program cannot be overwritten, but it can be renamed.
    if (Test-Path $to) { Rename-Item $to "$exe.$PID.old" }
    Copy-Item (Join-Path $From "$exe.exe") $to
    # What a browser downloaded is marked so; SmartScreen would ask at every first start.
    Unblock-File $to
}
foreach ($name in $names) {
    $to = Join-Path $Prefix "$name.exe"
    if (Test-Path $to) { Rename-Item $to "$name.$PID.old" }
    Copy-Item (Join-Path $Prefix "subline-terminal.exe") $to
}

# As written, %USERPROFILE% and all, and written back so.
$path = (Get-Item HKCU:\Environment).GetValue("Path", "", "DoNotExpandEnvironmentNames").TrimEnd(";")
if (-not (($path -split ";" | ForEach-Object { [Environment]::ExpandEnvironmentVariables($_) }) -contains $Prefix)) {
    New-ItemProperty HKCU:\Environment -Name Path -PropertyType ExpandString -Value ((@($path, $Prefix) | Where-Object { $_ }) -join ";") -Force | Out-Null
    # Setting a variable so tells Explorer (WM_SETTINGCHANGE), which reads them all again.
    [Environment]::SetEnvironmentVariable("SUBLINE_TERMINAL_INSTALLING", "1", "User")
    [Environment]::SetEnvironmentVariable("SUBLINE_TERMINAL_INSTALLING", $null, "User")
    Write-Output "added $Prefix to your PATH (new shells see it)"
}
$link = (New-Object -ComObject WScript.Shell).CreateShortcut([Environment]::GetFolderPath("Programs") + "\subline-terminal.lnk")
$link.TargetPath = Join-Path $Prefix "subline-terminalw.exe"
$link.WorkingDirectory = $env:USERPROFILE
$link.Save()
# Explorer keeps the icon it once drew for a path: a build without one left the default.
& "$env:SystemRoot\System32\ie4uinit.exe" -show

# The copies agents have of the skill. An install does not fail for one it cannot write.
[void](Ask (Join-Path $Prefix "subline-terminal.exe") @("skill", "update"))
if ($said) { Write-Output $said }

# A daemon that can give way does when it has no sessions, and stays as it is with them; one
# that cannot hand its sessions over is ended, its sessions with it, and this version's started.
if ($kind -ne "none") {
    $client = Join-Path $Prefix "subline-terminal.exe"
    $words = @("daemon", "restart")
    if ($kind -eq "incompatible") { $words += "--end-sessions" }
    $code = Ask $client $words
    if ($code -ne 0) {
        [Console]::Error.WriteLine("installed, but the running daemon did not give way to the new one: " + ($said -replace "^subline-terminal: ", ""))
        exit 4
    }
    if ($said) { Write-Output $said }
    $code = Ask $client @("daemon", "status")
    if ($code -eq 0) { Write-Output "this version's daemon is running" }
    else { Write-Output "the daemon running has sessions and stays as it is ($said): the new one starts once they have ended" }
}
Write-Output "installed into $Prefix"
