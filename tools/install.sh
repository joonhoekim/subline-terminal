#!/usr/bin/env bash
# Builds release and installs, then upgrades a running daemon in place: its sessions go on in
# the new one.
#   Linux: into $PREFIX/bin (default ~/.local), with a desktop entry.
#   macOS: subline-terminal.app into $APPS (default ~/Applications), signed by the identity
#   $SUBLINE_TERMINAL_SIGN names (ad hoc without one), the commands linked into $PREFIX/bin
#   (tools/macos-install-app.sh). tools/package-macos.sh makes one to carry to other Macs.
#   Windows (Git Bash): see below; there is no upgrade in place.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
prefix=${PREFIX:-$HOME/.local}

if [ "$(uname)" = Darwin ]; then
    source "$root/tools/macos-bundle.sh"
    cargo build --release --manifest-path "$root/Cargo.toml"
    work=$(mktemp -d)
    bundle "$work/subline-terminal.app" "$root/target/release"
    "$root/tools/macos-install-app.sh" "$work/subline-terminal.app"
    rm -rf "$work"
    exit
fi

case "$(uname)" in MINGW* | MSYS* | CYGWIN*)
    # Windows (Git Bash): into $PREFIX (default %LOCALAPPDATA%\Programs\subline-terminal), on
    # the user's PATH, with a Start menu entry. A daemon with sessions running stays as it is.
    prefix=$(cygpath -u "${PREFIX:-$LOCALAPPDATA/Programs/subline-terminal}")
    cargo build --release --manifest-path "$root/Cargo.toml"
    mkdir -p "$prefix"
    rm -f "$prefix"/*.old 2> /dev/null || true
    for exe in subline-terminal subline-terminalw subline-terminald; do
        # A running program cannot be overwritten, but it can be renamed.
        if [ -e "$prefix/$exe.exe" ]; then mv "$prefix/$exe.exe" "$prefix/$exe.$$.old"; fi
        cp "$root/target/release/$exe.exe" "$prefix/"
    done
    PREFIX_WIN=$(cygpath -w "$prefix") powershell.exe -NoProfile -Command '
        $dir = $env:PREFIX_WIN
        # As written, %USERPROFILE% and all, and written back so.
        $path = (Get-Item HKCU:\Environment).GetValue("Path", "", "DoNotExpandEnvironmentNames").TrimEnd(";")
        if (-not (($path -split ";" | ForEach-Object { [Environment]::ExpandEnvironmentVariables($_) }) -contains $dir)) {
            New-ItemProperty HKCU:\Environment -Name Path -PropertyType ExpandString -Value ((@($path, $dir) | Where-Object { $_ }) -join ";") -Force | Out-Null
            # Setting a variable so tells Explorer (WM_SETTINGCHANGE), which reads them all again.
            [Environment]::SetEnvironmentVariable("SUBLINE_TERMINAL_INSTALLING", "1", "User")
            [Environment]::SetEnvironmentVariable("SUBLINE_TERMINAL_INSTALLING", $null, "User")
            Write-Output "added $dir to your PATH (new shells see it)"
        }
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut([Environment]::GetFolderPath("Programs") + "\subline-terminal.lnk")
        $link.TargetPath = "$dir\subline-terminalw.exe"
        $link.WorkingDirectory = $env:USERPROFILE
        $link.Save()'
    if tasklist.exe //FI "IMAGENAME eq subline-terminald.exe" //NH | grep -q subline-terminald; then
        "$prefix/subline-terminal.exe" upgrade || true
    fi
    echo "installed into $(cygpath -w "$prefix")"
    exit
    ;;
esac

cargo build --release --manifest-path "$root/Cargo.toml"

data=${XDG_DATA_HOME:-$HOME/.local/share}
install -Dm755 -t "$prefix/bin" "$root/target/release/subline-terminal" "$root/target/release/subline-terminald"
install -Dm644 "$root/tools/io.github.joonhoekim.SublineTerminal.desktop" "$data/applications/io.github.joonhoekim.SublineTerminal.desktop"
install -Dm644 "$root/tools/io.github.joonhoekim.SublineTerminal.svg" "$data/icons/hicolor/scalable/apps/io.github.joonhoekim.SublineTerminal.svg"
if pgrep -u "$(id -u)" -f "bin/subline-terminald" > /dev/null; then
    "$prefix/bin/subline-terminal" upgrade && echo "upgraded the running daemon"
fi
echo "installed into $prefix/bin"
