# shellcheck shell=bash
# The macOS app bundle, for install.sh and package-macos.sh to source.

# bundle OUT.app DIR [NOTICES]: subline-terminal.app at OUT.app from the programs in DIR, with
# its Info.plist, icon and LICENSE.txt, signed by the identity $SUBLINE_TERMINAL_SIGN names (ad
# hoc without one). NOTICES (tools/notices.sh) goes in as THIRD-PARTY-NOTICES.txt: an app given
# to others has it, one built and installed on the same Mac need not.
bundle() {
    local out=$1 bin=$2 notices=${3:-} root version sign=${SUBLINE_TERMINAL_SIGN:--}
    root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
    rm -rf "$out"
    mkdir -p "$out/Contents/MacOS" "$out/Contents/Resources"
    cp "$bin/subline-terminal" "$bin/subline-terminald" "$bin/subline-terminal-gateway" "$out/Contents/MacOS/"
    bundle_icon "$root/tools/io.github.joonhoekim.SublineTerminal.svg" "$out/Contents/Resources/subline-terminal.icns"
    cp "$root/LICENSE" "$out/Contents/Resources/LICENSE.txt"
    if [ -n "$notices" ]; then
        cp "$notices" "$out/Contents/Resources/THIRD-PARTY-NOTICES.txt"
    else
        echo "the app has no THIRD-PARTY-NOTICES.txt: tools/package-macos.sh makes one to give to others" >&2
    fi
    # The numbers only: a version between releases is 0.2.0-dev, which a bundle's cannot be.
    cat > "$out/Contents/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.github.joonhoekim.SublineTerminal</string>
<key>CFBundleName</key><string>subline-terminal</string>
<key>CFBundleExecutable</key><string>subline-terminal</string>
<key>CFBundleIconFile</key><string>subline-terminal</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>${version%%-*}</string>
<key>CFBundleVersion</key><string>${version%%-*}</string>
<key>LSMinimumSystemVersion</key><string>$MACOS_MINIMUM</string>
<key>NSHighResolutionCapable</key><true/>
<key>CFBundleDocumentTypes</key><array><dict>
<key>CFBundleTypeName</key><string>Shell script</string>
<key>CFBundleTypeRole</key><string>Shell</string>
<key>LSHandlerRank</key><string>Alternate</string>
<key>LSItemContentTypes</key><array><string>com.apple.terminal.shell-script</string><string>public.unix-executable</string><string>public.shell-script</string><string>public.bash-script</string><string>public.zsh-script</string><string>public.ksh-script</string><string>public.csh-script</string><string>public.tcsh-script</string></array>
</dict></array>
<key>NSLocalNetworkUsageDescription</key><string>Programs in the terminal's sessions reach machines on the local network.</string>
</dict></plist>
EOF
    # macOS keeps the daemon's local network permission under its signing identifier, ad hoc
    # signatures too; without --identifier a bare program signed ad hoc is named after its own
    # hash, a name no later build has.
    codesign --force --sign "$sign" --identifier subline-terminald "$out/Contents/MacOS/subline-terminald"
    codesign --force --sign "$sign" --identifier subline-terminal-gateway "$out/Contents/MacOS/subline-terminal-gateway"
    codesign --force --sign "$sign" "$out"
}

# The oldest macOS the app runs on; the programs are built for it too.
MACOS_MINIMUM=13.0
export MACOSX_DEPLOYMENT_TARGET=$MACOS_MINIMUM

# The icon from the SVG: Quick Look draws it, sips scales it, iconutil packs it.
bundle_icon() {
    local svg=$1 out=$2 work
    work=$(mktemp -d)
    # Quick Look draws an SVG at its own size: it is made as big as the picture wanted.
    sed 's/width="128" height="128"/width="1024" height="1024"/' "$svg" > "$work/icon.svg"
    qlmanage -t -s 1024 -o "$work" "$work/icon.svg" > /dev/null 2>&1
    mkdir "$work/icon.iconset"
    for size in 16 32 128 256 512; do
        sips -z $size $size "$work/icon.svg.png" --out "$work/icon.iconset/icon_${size}x${size}.png" > /dev/null
        sips -z $((size * 2)) $((size * 2)) "$work/icon.svg.png" --out "$work/icon.iconset/icon_${size}x${size}@2x.png" > /dev/null
    done
    iconutil -c icns "$work/icon.iconset" -o "$out"
    rm -rf "$work"
}
