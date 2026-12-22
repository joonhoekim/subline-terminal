# Takes the setup through install, an update over a daemon with a session, and a quiet uninstall,
# as a product of its own (subline-terminal-test) in a scratch folder with a socket of its own:
# what is installed for the user is not touched, and the user's PATH ends as it began.
#
#     powershell -ExecutionPolicy Bypass -File tools\windows-setup-test.ps1
#
# It takes the release build as it is (tools/package-windows.sh or cargo build --release first).
# ISCC.exe is $env:ISCC or on PATH.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$name = "subline-terminal-test"
$scratch = Join-Path $env:TEMP "$name-setup"
$app = Join-Path $scratch "app"
$iscc = if ($env:ISCC) { $env:ISCC } else { (Get-Command iscc).Source }
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\${name}_is1"
$link = Join-Path ([Environment]::GetFolderPath("Programs")) "$name.lnk"
$failed = 0

function Check($what, $ok) {
    if ($ok) { Write-Output "ok    $what" } else { Write-Output "FAIL  $what"; $script:failed++ }
}
function RawPath { (Get-Item HKCU:\Environment).GetValue("Path", "", "DoNotExpandEnvironmentNames") }
function Ours { @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$app\", "OrdinalIgnoreCase") }) }
function Setup($version) {
    $exe = Join-Path $scratch "$name-$version-setup.exe"
    $p = Start-Process $exe "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=`"$app`" /LOG=`"$scratch\setup-$version.log`"" -Wait -PassThru
    Check "setup $version ends well ($($p.ExitCode))" ($p.ExitCode -eq 0)
}

if (Test-Path $scratch) { Remove-Item -Recurse -Force $scratch }
New-Item -ItemType Directory $scratch | Out-Null
$env:SUBLINE_TERMINAL_SOCKET = Join-Path $scratch "sock"
$pathBefore = RawPath
foreach ($version in "0.1.0", "0.1.1") {
    & $iscc /Q "/DAppName=$name" "/DAppVersion=$version" "/DBinDir=$root\target\release" "/DOutputDir=$scratch" "/DOutputBase=$name-$version-setup" "$root\tools\windows-setup.iss"
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed" }
}

try {
    Setup "0.1.0"
    Check "the programs are in place" (@("subline-terminal.exe", "subline-terminalw.exe", "subline-terminald.exe", "subline-terminal-gateway.exe", "slt.exe", "LICENSE.txt") | ForEach-Object { Test-Path (Join-Path $app $_) }) -notcontains $false
    Check "the short name is the command" ((& "$app\slt.exe" --version) -eq (& "$app\subline-terminal.exe" --version))
    Check "the uninstall entry says 0.1.0" ((Get-ItemProperty $key).DisplayVersion -eq "0.1.0")
    $entries = (RawPath) -split ";" | Where-Object { $_ -eq $app }
    Check "PATH has the folder once" (@($entries).Count -eq 1)
    Check "the rest of PATH is as it was, as written" ((RawPath).StartsWith($pathBefore.TrimEnd(";")))
    Check "the Start menu entry opens subline-terminalw" ((New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -eq "$app\subline-terminalw.exe")

    & "$app\subline-terminal.exe" new -d | Out-Null
    Start-Sleep -Milliseconds 1500
    $daemon = Ours | Where-Object Name -eq "subline-terminald.exe"
    $shells = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $($daemon.ProcessId)")
    Check "a daemon from the folder runs a session" ($daemon -and $shells.Count -gt 0)

    Setup "0.1.1"
    Check "the uninstall entry says 0.1.1" ((Get-ItemProperty $key).DisplayVersion -eq "0.1.1")
    Check "the running daemon was moved aside, not ended" ((Get-Process -Id $daemon.ProcessId -ErrorAction SilentlyContinue) -and (Get-ChildItem $app -Filter *.old))
    Check "the new programs are in place" (Test-Path "$app\subline-terminald.exe")
    Check "PATH still has the folder once" (@((RawPath) -split ";" | Where-Object { $_ -eq $app }).Count -eq 1)
    Check "its session is still listed" ((& "$app\subline-terminal.exe" ls) -match "\S")

    $quiet = (Get-ItemProperty $key).QuietUninstallString
    $p = Start-Process cmd.exe "/c `"$quiet`"" -Wait -PassThru
    $deadline = (Get-Date).AddSeconds(20)
    while ((Test-Path $key) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 200 }
    Check "the uninstall entry is gone" (-not (Test-Path $key))
    Check "the daemon and its shells ended" (-not (Ours) -and -not ($shells | Where-Object { Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue }))
    Check "the folder is gone" (-not (Test-Path $app))
    Check "the Start menu entry is gone" (-not (Test-Path $link))
    Check "PATH is as it was" ((RawPath) -eq $pathBefore)
} finally {
    Ours | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    if ((RawPath) -ne $pathBefore) { New-ItemProperty HKCU:\Environment -Name Path -PropertyType ExpandString -Value $pathBefore -Force | Out-Null }
    if (Test-Path $key) { Remove-Item -Recurse $key }
    if (Test-Path $link) { Remove-Item $link }
}
if ($failed) { throw "$failed failed" }
Write-Output "all well"
