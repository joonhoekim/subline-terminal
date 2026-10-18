#!/bin/bash
# Where can subline-terminald live on macOS? Starts a daemon of its own in one of these ways,
# runs a probe in a session of it, and prints what the session could do:
#   terminal   started from this shell (the terminal app answers for it)
#   app        started by a small app bundle through `open`
#   gui-agent  a LaunchAgent in gui/$UID (the login session's)
#   user-agent a LaunchAgent in user/$UID (the user's background session)
# Run `tools/macos-hosting.sh all` from a terminal; `clean` stops and removes everything.
# macOS may ask for permissions (local network, folders) on the way: whether it asks is part
# of what this measures.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
here="$root/tools/macos-hosting.sh"
state="$HOME/.local/state/subline-terminal-hosting"
bin="$root/target/release"
label=io.github.joonhoekim.subline-terminald.hosting

probe() {
    local out=$1 lan=$2
    check() {
        local name=$1
        shift
        if "$@" > /dev/null 2>&1; then echo "$name ok"; else echo "$name FAILED($?)"; fi
    }
    {
        echo "session $(launchctl managername)"
        check claude-auth sh -c 'claude auth status --json | grep -q "\"loggedIn\": *true"'
        check keychain security find-generic-password -s "Claude Code-credentials" -w
        check lan nc -z -G 3 "$lan" 80
        check internet nc -z -G 3 1.1.1.1 443
        check pasteboard sh -c 'echo hosting-$$ | pbcopy -pboard ruler && [ "$(pbpaste -pboard ruler)" = hosting-$$ ]'
        check open open -g -j -a Calculator
        osascript -e 'quit app "Calculator"' > /dev/null 2>&1 || true
        check documents ls "$HOME/Documents"
        check desktop ls "$HOME/Desktop"
        echo done
    } > "$out.part" 2>&1
    mv "$out.part" "$out"
}

app() {
    local app="$state/app/Hosting.app"
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS"
    cp "$bin/subline-terminal" "$bin/subline-terminald" "$app/Contents/MacOS/"
    cat > "$app/Contents/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$label.app</string>
<key>CFBundleName</key><string>Hosting</string>
<key>CFBundleExecutable</key><string>subline-terminal</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><true/>
<key>NSLocalNetworkUsageDescription</key><string>Sessions reach machines on the local network.</string>
</dict></plist>
EOF
    codesign --force --sign - "$app/Contents/MacOS/subline-terminald" "$app" 2> /dev/null
    echo "$app"
}

agent() {
    local name=$1 domain=$2 dir="$state/$1"
    local plist="$dir/agent.plist"
    cat > "$plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>$label.$name</string>
<key>ProgramArguments</key><array><string>$bin/subline-terminald</string></array>
<key>EnvironmentVariables</key><dict><key>SUBLINE_TERMINAL_SOCKET</key><string>$dir/sock</string></dict>
<key>LimitLoadToSessionType</key><string>$3</string>
<key>RunAtLoad</key><true/>
</dict></plist>
EOF
    launchctl bootstrap "$domain" "$plist"
}

measure() {
    local name=$1 dir="$state/$1" daemon="$bin/subline-terminald"
    mkdir -p "$dir"
    rm -f "$dir/result" "$dir/sock"
    case $name in
        terminal) SUBLINE_TERMINAL_SOCKET="$dir/sock" SUBLINE_TERMINALD="$daemon" "$bin/subline-terminal" upgrade ;;
        app)
            local bundle
            bundle=$(app)
            daemon="$bundle/Contents/MacOS/subline-terminald"
            open -n -g --env "SUBLINE_TERMINAL_SOCKET=$dir/sock" -a "$bundle" --args upgrade
            ;;
        gui-agent) agent "$name" "gui/$(id -u)" Aqua ;;
        user-agent) agent "$name" "user/$(id -u)" Background ;;
        *) echo "unknown: $name" >&2; return 2 ;;
    esac
    for _ in $(seq 100); do [ -S "$dir/sock" ] && break; sleep 0.1; done
    # The daemon's own program, or the client would upgrade it to another.
    SUBLINE_TERMINAL_SOCKET="$dir/sock" SUBLINE_TERMINALD="$daemon" "$bin/subline-terminal" run -d -- "$here" probe "$dir/result" "$lan" > /dev/null
    for _ in $(seq 300); do [ -f "$dir/result" ] && break; sleep 0.1; done
    echo "== $name"
    cat "$dir/result" 2> /dev/null || echo "no result"
}

clean() {
    for name in gui-agent user-agent; do
        launchctl bootout "gui/$(id -u)/$label.$name" 2> /dev/null || true
        launchctl bootout "user/$(id -u)/$label.$name" 2> /dev/null || true
    done
    for sock in "$state"/*/sock; do
        [ -S "$sock" ] || continue
        for pid in $(lsof -t "$sock" 2> /dev/null); do kill "$pid" 2> /dev/null || true; done
    done
    rm -rf "$state"
}

lan=${HOSTING_LAN:-$(route -n get default | awk '/gateway/ { print $2 }')}
case ${1:-} in
    probe) probe "$2" "$3" ;;
    all)
        cargo build --release --manifest-path "$root/Cargo.toml"
        for name in terminal app gui-agent user-agent; do measure "$name"; done
        ;;
    clean) clean ;;
    "") echo "usage: $0 all | terminal | app | gui-agent | user-agent | clean" >&2; exit 2 ;;
    *) measure "$1" ;;
esac
