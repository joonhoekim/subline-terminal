# Installs the three programs beside this script (or in -From) into -Prefix (default
# %LOCALAPPDATA%\Programs\subline-terminal), on the user's PATH, with a Start menu entry; then a
# daemon running with no sessions gives way to the new one, and one with sessions stays as it is.
# tools/install.sh runs it on a build; package-windows.sh puts it in the zip as install.ps1.
#
#     powershell -ExecutionPolicy Bypass -File install.ps1

param([string]$From = $PSScriptRoot, [string]$Prefix = (Join-Path $env:LOCALAPPDATA "Programs\subline-terminal"))

$ErrorActionPreference = "Stop"
$exes = "subline-terminal", "subline-terminalw", "subline-terminald"
foreach ($exe in $exes) {
    if (-not (Test-Path (Join-Path $From "$exe.exe"))) { throw "no $exe.exe in $From" }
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

if (Get-Process subline-terminald -ErrorAction SilentlyContinue) {
    & (Join-Path $Prefix "subline-terminal.exe") upgrade
}
Write-Output "installed into $Prefix"
