#!/usr/bin/env bash
# Where can subline-terminald live on macOS? Starts a daemon of its own in one of these ways,
# runs a probe in a session of it, and prints what the session could do:
#   terminal   started from this shell (the terminal app answers for it)
#   app        started by a small app bundle through `open`
#   gui-agent  a LaunchAgent in gui/$UID (the login session's)
#   user-agent a LaunchAgent in user/$UID (the user's background session)
# Run `tools/macos-hosting.sh all` from a terminal; `clean` stops and removes everything.
# Whether each lives through a logout: `before-logout`, log out and in, `after-login`.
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

# Starts the daemon `name` stands for; its program goes into $dir/daemon, its pid $dir/pid.
start() {
    local name=$1 dir="$state/$1" daemon="$bin/subline-terminald"
    mkdir -p "$dir"
    rm -f "$dir/result" "$dir/sock" "$dir/beat"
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
    echo "$daemon" > "$dir/daemon"
    lsof -t "$dir/sock" 2> /dev/null | head -1 > "$dir/pid"
}

# `subline-terminal ARGS` on the daemon `name` started, as its own program (or the client
# would upgrade it to another).
client() {
    local dir="$state/$1"
    shift
    SUBLINE_TERMINAL_SOCKET="$dir/sock" SUBLINE_TERMINALD="$(cat "$dir/daemon")" "$bin/subline-terminal" "$@"
}

# The probe in a session of the daemon `name` started, and what it found.
measure_in() {
    local name=$1 dir="$state/$1"
    rm -f "$dir/result"
    client "$name" run -d -- "$here" probe "$dir/result" "$lan" > /dev/null
    # A permission macOS asks for holds the probe until it is answered.
    for _ in $(seq 1200); do [ -f "$dir/result" ] && break; sleep 0.1; done
    echo "== $name"
    cat "$dir/result" 2> /dev/null || echo "no result"
}

measure() {
    start "$1"
    measure_in "$1"
}

hosts=(terminal app gui-agent user-agent)

# Each daemon with a session writing the time every 5 s, to see after logging in again which
# went on through the logout.
before_logout() {
    for name in "${hosts[@]}"; do
        start "$name"
        client "$name" run -d -- sh -c "while :; do date +%s >> '$state/$name/beat'; sleep 5; done" > /dev/null
        echo "$name: daemon $(cat "$state/$name/pid")"
    done
    date +%s > "$state/logout-from"
    echo "now log out, log in again, and run: $0 after-login"
}

after_login() {
    local from now
    from=$(cat "$state/logout-from")
    for name in "${hosts[@]}"; do
        local dir="$state/$name" pid beats gap
        now=$(date +%s)
        pid=$(cat "$dir/pid")
        if kill -0 "$pid" 2> /dev/null; then echo "== $name: daemon $pid alive"; else echo "== $name: daemon $pid gone"; fi
        # The longest silence after the logout began: 5 s means the session never stopped.
        beats=$(awk -v from="$from" '$1 >= from' "$dir/beat" 2> /dev/null)
        gap=$( (echo "$from"; echo "$beats"; echo "$now") | awk 'NF { if (last) { d = $1 - last; if (d > max) max = d } last = $1 } END { print max }')
        echo "   beats since the logout: $(echo "$beats" | grep -c .), longest silence ${gap}s, last $(( now - $(tail -1 "$dir/beat" 2> /dev/null || echo 0) ))s ago"
        if kill -0 "$pid" 2> /dev/null; then measure_in "$name" | tail -n +2 | sed 's/^/   /'; fi
    done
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
        for name in "${hosts[@]}"; do measure "$name"; done
        ;;
    clean) clean ;;
    before-logout)
        cargo build --release --manifest-path "$root/Cargo.toml"
        before_logout
        ;;
    after-login) after_login ;;
    "") echo "usage: $0 all | terminal | app | gui-agent | user-agent | before-logout | after-login | clean" >&2; exit 2 ;;
    *) measure "$1" ;;
esac
