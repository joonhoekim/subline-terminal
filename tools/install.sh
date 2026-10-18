#!/bin/bash
# Builds release and installs, then upgrades a running daemon in place: its sessions go on in
# the new one.
#   Linux: into $PREFIX/bin (default ~/.local), with a desktop entry.
#   macOS: the app into $APPS (default ~/Applications) as subline-terminal.app, signed by the
#   identity $SUBLINE_TERMINAL_SIGN names (ad hoc without one), and the commands linked into
#   $PREFIX/bin. The new app is made beside the old and renamed into its place: a running one
#   is not written over.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
prefix=${PREFIX:-$HOME/.local}
cargo build --release --manifest-path "$root/Cargo.toml"

macos() {
    local apps=${APPS:-$HOME/Applications} sign=${SUBLINE_TERMINAL_SIGN:--}
    local app="$apps/subline-terminal.app" new="$apps/.subline-terminal.app.new" old="$apps/.subline-terminal.app.old"
    local version
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
    rm -rf "$new" "$old"
    mkdir -p "$new/Contents/MacOS" "$new/Contents/Resources" "$prefix/bin"
    cp "$root/target/release/subline-terminal" "$root/target/release/subline-terminald" "$new/Contents/MacOS/"
    icon "$new/Contents/Resources/subline-terminal.icns"
    cat > "$new/Contents/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.github.joonhoekim.SublineTerminal</string>
<key>CFBundleName</key><string>subline-terminal</string>
<key>CFBundleExecutable</key><string>subline-terminal</string>
<key>CFBundleIconFile</key><string>subline-terminal</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSLocalNetworkUsageDescription</key><string>Programs in the terminal's sessions reach machines on the local network.</string>
</dict></plist>
EOF
    codesign --force --sign "$sign" "$new/Contents/MacOS/subline-terminald"
    codesign --force --sign "$sign" "$new"
    [ -e "$app" ] && mv "$app" "$old"
    mv "$new" "$app"
    rm -rf "$old"
    ln -sf "$app/Contents/MacOS/subline-terminal" "$prefix/bin/subline-terminal"
    ln -sf "$app/Contents/MacOS/subline-terminald" "$prefix/bin/subline-terminald"
    # The daemon on the socket the commands use, when one is there (other daemons, tests' and
    # the like, are not this install's).
    local sock=${SUBLINE_TERMINAL_SOCKET:-${XDG_STATE_HOME:-$HOME/.local/state}/subline-terminal/sock}
    if [ -S "$sock" ] && lsof -t "$sock" > /dev/null 2>&1; then
        "$prefix/bin/subline-terminal" upgrade && echo "upgraded the running daemon"
    fi
    echo "installed $app, the commands linked into $prefix/bin"
}

# The app's icon from the SVG: Quick Look draws it, sips scales it, iconutil packs it.
icon() {
    local out=$1 work
    work=$(mktemp -d)
    # Quick Look draws an SVG at its own size: it is made as big as the picture wanted.
    sed 's/width="128" height="128"/width="1024" height="1024"/' "$root/tools/io.github.joonhoekim.SublineTerminal.svg" > "$work/icon.svg"
    qlmanage -t -s 1024 -o "$work" "$work/icon.svg" > /dev/null 2>&1
    mkdir "$work/icon.iconset"
    for size in 16 32 128 256 512; do
        sips -z $size $size "$work/icon.svg.png" --out "$work/icon.iconset/icon_${size}x${size}.png" > /dev/null
        sips -z $((size * 2)) $((size * 2)) "$work/icon.svg.png" --out "$work/icon.iconset/icon_${size}x${size}@2x.png" > /dev/null
    done
    iconutil -c icns "$work/icon.iconset" -o "$out"
    rm -rf "$work"
}

if [ "$(uname)" = Darwin ]; then
    macos
    exit
fi

data=${XDG_DATA_HOME:-$HOME/.local/share}
install -Dm755 -t "$prefix/bin" "$root/target/release/subline-terminal" "$root/target/release/subline-terminald"
install -Dm644 "$root/tools/io.github.joonhoekim.SublineTerminal.desktop" "$data/applications/io.github.joonhoekim.SublineTerminal.desktop"
install -Dm644 "$root/tools/io.github.joonhoekim.SublineTerminal.svg" "$data/icons/hicolor/scalable/apps/io.github.joonhoekim.SublineTerminal.svg"
if pgrep -u "$(id -u)" -f "bin/subline-terminald" > /dev/null; then
    "$prefix/bin/subline-terminal" upgrade && echo "upgraded the running daemon"
fi
echo "installed into $prefix/bin"
