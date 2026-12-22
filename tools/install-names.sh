# shellcheck shell=bash
# The short names an install gives the command, for install.sh and macos-install-app.sh to
# source (a package from tools/package-macos.sh has it beside install-app.sh). A short name is a
# link to subline-terminal in the folder the commands are in: `slt` unless --short names others.

# short_names LIST: checks a list of names with commas between them, and prints them one to a
# line. It fails (2) for a name that could not be a file's name in the commands' folder or that
# is one of the programs' own.
short_names() {
    local name names
    IFS=, read -r -a names <<< "$1"
    for name in ${names[@]+"${names[@]}"}; do
        case $name in
            subline-terminal | subline-terminald | subline-terminalw | subline-terminal-gateway | "" | .* | *[!A-Za-z0-9._-]*)
                echo "--short takes names with commas between them (slt,st), not '$name'" >&2
                return 2
                ;;
        esac
        printf '%s\n' "$name"
    done
}

# link_short_names TARGET DIR NAME...: links each NAME in DIR to TARGET. What is already there
# under a NAME and is not a link to subline-terminal is another program's: it is left, and said.
link_short_names() {
    local target=$1 dir=$2 name
    shift 2
    for name in "$@"; do
        if [ -L "$dir/$name" ] && [ "$(basename "$(readlink "$dir/$name")")" = subline-terminal ]; then
            :
        elif [ -e "$dir/$name" ] || [ -L "$dir/$name" ]; then
            echo "$dir/$name is not subline-terminal's and is left as it is: the short name $name was not installed" >&2
            continue
        fi
        ln -sf "$target" "$dir/$name"
    done
}
