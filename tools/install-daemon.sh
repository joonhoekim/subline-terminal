# shellcheck shell=bash
# What an install does about the daemon running, for install.sh and macos-install-app.sh to
# source (a package from tools/package-macos.sh has it beside install-app.sh). The daemon is the
# one on the socket the commands use: others, tests' and the like, are not this install's.
#
# An install ends with 3 when it replaced nothing because of the daemon running, and with 4
# when it installed and the daemon running is not the new one.

# daemon_before_install CLIENT END_SESSIONS AGAIN: asks the daemon running, through the
# subline-terminal about to be installed (CLIENT), whether this version can take its sessions
# over. Nothing is changed. It fails (3) for a daemon that cannot hand its sessions over unless
# END_SESSIONS is yes; AGAIN is the command that installs and ends that daemon. $daemon_kind is
# what runs (none, same, restartable, incompatible, newer), $daemon_found the line that told it.
daemon_before_install() {
    local client=$1 end_sessions=$2 again=$3 code=0
    daemon_found=$("$client" daemon status) || code=$?
    case $code in
        0) daemon_kind=same ;;
        10) daemon_kind=none ;;
        11) daemon_kind=restartable ;;
        12) daemon_kind=incompatible ;;
        13) daemon_kind=newer ;;
        *)
            echo "nothing was installed: the daemon running could not be asked what it is ($client daemon status ended with $code)" >&2
            return 1
            ;;
    esac
    if [ "$daemon_kind" = incompatible ] && [ "$end_sessions" != yes ]; then
        cat >&2 << EOF
nothing was installed: the subline-terminald running cannot hand its sessions to this version
($daemon_found; it is from before the first published protocol).
It and the windows open on it go on as they are. Installing ends that daemon, and its sessions
end with it:
    $again
EOF
        return 3
    fi
}

# daemon_after_install CLIENT: the daemon daemon_before_install found becomes the one installed,
# through the installed subline-terminal (CLIENT). One that can hand its sessions over is hot
# restarted; one that cannot is ended, its sessions with it, and this version's started. It
# fails (4), saying why, when the daemon running is not the one installed after that.
daemon_after_install() {
    local client=$1 words=(daemon restart) reason now
    case $daemon_kind in
        none) return 0 ;;
        incompatible) words+=(--end-sessions) ;;
    esac
    if ! { reason=$("$client" "${words[@]}" 2>&1 >&3); } 3>&1; then
        echo "installed, but the running daemon was not hot restarted: ${reason#subline-terminal: }" >&2
        return 4
    fi
    if ! now=$("$client" daemon status); then
        echo "installed, but the running daemon was not hot restarted: it is still another build ($now)" >&2
        return 4
    fi
    case $daemon_kind in
        incompatible) echo "this version's daemon is running" ;;
        *) echo "hot restarted the running daemon: its sessions go on" ;;
    esac
}
