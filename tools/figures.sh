#!/usr/bin/env bash
# The README's screenshots (docs/figures/*.png), taken from the macOS window, apart from
# everything that runs: its own home, config, state and daemon socket. The window opens behind
# the others and takes no keys ($SUBLINE_TERMINAL_PROBE); its frame is drawn off screen, so the
# picture is the window's content alone, without the system's buttons, corners and shadow.
#   cargo build --release && tools/figures.sh [NAME...]
#   NAME: sessions, panes, commands, harness
# BIN: the folder of the binaries (default target/release). OUT: where the PNGs go.
# Needs bash 5 on PATH (the prompt theme and `exec` want its shell integration), git, vim, nc.
# The font is the one the terminal finds first; the committed figures have Noto Sans Mono.
# A tiling window manager gives the window its own size instead of 900×560. TITLE is a title the
# window's session has while the window opens, for a rule of the window manager's that leaves a
# window alone by its title (TITLE=Settings where windows titled so float).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
bin=${BIN:-$root/target/release}
out=${OUT:-$root/docs/figures}
[ "$(uname)" = Darwin ] || { echo "the probe draws a PNG on macOS and Windows; on Linux see tools/shot.sh" >&2; exit 1; }
[ -x "$bin/subline-terminal" ] && [ -x "$bin/subline-terminald" ] || { echo "no binaries in $bin: cargo build --release" >&2; exit 1; }
bash=$(command -v bash)
[ "$("$bash" -c "echo \"\${BASH_VERSINFO[0]}\"")" -ge 5 ] || { echo "the bash on PATH is older than 5" >&2; exit 1; }
[ $# -gt 0 ] || set -- sessions panes commands harness
mkdir -p "$out"

t=$(mktemp -d /tmp/stf.XXXX)
mkdir -p "$t/home/shop" "$t/cfg/subline-terminal" "$t/state"
export HOME=$t/home XDG_CONFIG_HOME=$t/cfg XDG_STATE_HOME=$t/state SHELL=$bash LANG=en_US.UTF-8
export SUBLINE_TERMINAL_SOCKET=$t/sock SUBLINE_TERMINALD=$bin/subline-terminald
export PATH=$bin:$PATH
unset SUBLINE_TERMINAL_ID SUBLINE_TERMINAL_SESSION TERM_PROGRAM
# The hint a window shows the first time it is split was seen.
echo 'split_hint = true' > "$t/cfg/subline-terminal/state.toml"
st=$bin/subline-terminal
app=
first=

close_window() {
    [ -n "$app" ] && kill "$app" 2>/dev/null && wait "$app" 2>/dev/null || true
    app=
}
# The window first: one whose daemon went starts another. Then what is left with this socket in
# its environment (the daemon, the sessions' programs).
cleanup() {
    close_window
    ps eww -Ao pid=,command= | awk -v s="SUBLINE_TERMINAL_SOCKET=$t/sock" -v me=$$ 'index($0, s) && $1 != me { print $1 }' | xargs kill 2>/dev/null || true
    rm -rf "$t"
}
trap cleanup EXIT

# until_ COMMAND...: asks until it holds, ten seconds at most.
until_() {
    for _ in $(seq 100); do "$@" >/dev/null 2>&1 && return; sleep 0.1; done
    echo "waited too long for: $*" >&2; exit 1
}
config() {
    cat > "$t/cfg/subline-terminal/config.toml"
}
# shows TEXT: the window's state, a line of JSON, has it.
shows() {
    echo state | nc -U "$t/probe" | grep -q "$1"
}
# wrote SESSION TEXT: the session's screen or history has it.
wrote() {
    "$st" capture "$1" | grep -q "$2"
}
# ready SESSION...: each shows its first prompt.
ready() {
    for s in "$@"; do until_ wrote "$s" .; done
}
# type_ SESSION LINE: the line typed at the session's prompt, and its command waited for.
type_() {
    "$st" exec "$1" -- "$2" >/dev/null || true
}
# becomes SESSION STATE: waited for.
becomes() {
    "$st" wait "$1" --for "$2" --timeout 10 >/dev/null
}
# open WORDS...: a window on what the words say. With TITLE, the session `first` has that title
# until the window is up, and its screen is wiped after.
open() {
    close_window
    if [ -n "${TITLE:-}" ]; then
        "$st" send "$first" " printf '\\033]2;%s\\007' '$TITLE'; read -r; printf '\\033]2;\\007'"$'\n'
        until_ sh -c "'$st' ls | grep -q '$TITLE'"
    fi
    SUBLINE_TERMINAL_PROBE=$t/probe "$st" "$@" 2>"$t/window.log" &
    app=$!
    until_ shows '"frames"'
    if [ -n "${TITLE:-}" ]; then
        # The window manager reads the title some time after the window is up.
        sleep 2
        "$st" send "$first" $'\n'
        until_ sh -c "! '$st' ls | grep -q '$TITLE'"
        "$st" send "$first" " printf '\\033[H\\033[2J\\033[3J'"$'\n'
        sleep 0.5
    fi
}
shot() {
    sleep 1
    [ "$(echo "png $out/$1.png" | nc -U "$t/probe")" = ok ] || { echo "$1: no frame" >&2; exit 1; }
    echo "$out/$1.png"
}
end() {
    close_window
    for s in "$@"; do "$st" kill "$s" 2>/dev/null || true; done
}

# A folder to work in: a small git repository and the scripts the sessions run.
cd "$t/home/shop"
mkdir -p src
cat > src/store.rs <<'RUST'
use std::collections::HashMap;

/// Keeps the newest `limit` entries.
pub struct Store {
    limit: usize,
    entries: HashMap<String, Entry>,
}

impl Store {
    pub fn new(limit: usize) -> Self {
        Self { limit, entries: HashMap::new() }
    }

    pub fn put(&mut self, key: &str, value: Vec<u8>) {
        if self.entries.len() >= self.limit {
            self.evict_oldest();
        }
        let entry = Entry::new(value);
        self.entries.insert(key.to_owned(), entry);
    }

    pub fn get(&self, key: &str) -> Option<&[u8]> {
        self.entries.get(key).map(Entry::bytes)
    }
}
RUST
cat > test.sh <<'SH'
#!/usr/bin/env bash
ok=$'\e[32m' no=$'\e[31m' dim=$'\e[2m' bold=$'\e[1m' off=$'\e[0m'
for t in parse::reads_a_header parse::skips_comments store::keeps_the_newest; do
    echo "test $t ... ${ok}ok${off}"
done
echo "test store::evicts_the_oldest ... ${no}FAILED${off}"
echo "test route::matches_a_prefix ... ${ok}ok${off}"
echo
echo "${dim}tests/store.rs:41${off}  left: ${bold}3${off}  right: ${bold}4${off}"
echo "test result: ${no}FAILED${off}. 4 passed; 1 failed"
exit 1
SH
cat > build.sh <<'SH'
#!/usr/bin/env bash
# Says what it does to the terminal: busy with a note, and how far it is (OSC 9;4). Stops after
# so many units, to be looked at.
units=(parse lex route store cache index wire auth log cli main link)
n=${#units[@]} stop=${1:-$n}
for i in "${!units[@]}"; do
    [ "$i" -lt "$stop" ] || break
    printf '\e[32m[%2d/%d]\e[0m cc src/%s.c\n' $((i + 1)) "$n" "${units[i]}"
    printf '\e]9;4;1;%d\e\\' $(((i + 1) * 100 / n))
    subline-terminal status busy "building ${units[i]}"
done
exec sleep 600
SH
cat > ask.sh <<'SH'
#!/usr/bin/env bash
# Says it waits for an answer, and what the sidebar shows as its last line.
echo "3 branches are merged into main:"
printf '  \e[33m%s\e[0m\n' fix/header-case feat/prefix-routes chore/bump-deps
subline-terminal status waiting "$1"
subline-terminal say "3 are merged into main"
read -r -p "$1 [y/N] "
SH
cat > deploy.sh <<'SH'
#!/usr/bin/env bash
# Says it is done, and stays.
for step in "build image" "push image" "roll out"; do
    printf '\e[36m==>\e[0m %s\n' "$step"
done
printf '\e[32m✓\e[0m %s is live\n' "$1"
subline-terminal status done "$1 is live"
echo "watching its health, ^C to stop"
exec sleep 600
SH
cat > worker <<'SH'
#!/usr/bin/env bash
# Takes a line of work at a time and says how it stands.
echo "worker: ready"
while read -r -p "> " work; do
    subline-terminal status busy "$work"
    lines=$(($(cat src/* | wc -l)))
    echo "src/ has $lines lines"
    subline-terminal status done "$lines lines in src/"
done
SH
chmod +x ./*.sh worker
export GIT_AUTHOR_NAME=me GIT_AUTHOR_EMAIL=me@host GIT_COMMITTER_NAME=me GIT_COMMITTER_EMAIL=me@host
export GIT_AUTHOR_DATE='2000-01-01T12:00:00' GIT_COMMITTER_DATE='2000-01-01T12:00:00' GIT_CONFIG_NOSYSTEM=1
git init -q -b main .
git add . && git commit -q -m 'Store: the newest entries are kept'
echo '// evicts the oldest' >> src/store.rs
echo 'target/' > .gitignore

# The sidebar: a session shown, one busy, one waiting for an answer, one done, one that ended.
sessions() {
    config <<'TOML'
language = "en"
size = 13
[colors]
theme = "tokyo-night"
[prompt]
theme = "ribbon"
[sessions]
preview_lines = 1
TOML
    first=api
    for s in api build review deploy; do "$st" new -d "$s" >/dev/null; done
    ready api build review deploy
    "$st" send build $'./build.sh 7\n'
    "$st" send review $'./ask.sh "delete 3 branches?"\n'
    "$st" send deploy $'./deploy.sh staging\n'
    "$st" run -d --name migrate -- sh -c 'echo "applying 0007_add_index"; echo "error: the table is locked" >&2; exit 3' >/dev/null
    open attach api
    type_ api "git status -sb"
    type_ api "./test.sh"
    becomes build busy
    becomes review waiting
    becomes deploy "done"
    becomes migrate ended
    shot sessions
    end api build review deploy migrate
}

# A window split in three: an editor, a build, a shell. The text is bigger here and in the next:
# the README shows these two at half the width.
panes() {
    config <<'TOML'
language = "en"
size = 15
[colors]
theme = "tokyo-night"
[prompt]
theme = "ribbon"
[sessions]
sidebar = false
TOML
    first=edit
    for s in edit build shell; do "$st" new -d "$s" >/dev/null; done
    ready edit build shell
    open restore master-stack row 2 620 pane edit 380 column 2 500 pane build 500 pane shell
    "$st" send edit $'vim --clean -n +"syntax on" +"set number laststatus=2" src/store.rs\n'
    "$st" send build $'./build.sh 7\n'
    type_ shell "git status -sb"
    type_ shell "git diff --stat"
    becomes build busy
    until_ shows 'shop · vim'
    shot panes
    end edit build shell
}

# A session drives another with the commands: starts it in a pane beside it, gives it work, waits
# for it to say it is done and reads what it wrote.
commands() {
    config <<'TOML'
language = "en"
size = 15
[colors]
theme = "tokyo-night"
[prompt]
theme = "ribbon"
[sessions]
sidebar = false
[panes]
master = 0.66
TOML
    first=lead
    "$st" new -d lead >/dev/null
    ready lead
    open attach lead
    type_ lead "subline-terminal run --beside -- ./worker"
    until_ wrote worker ready
    type_ lead "subline-terminal send worker \$'count src/\\n'"
    type_ lead "subline-terminal wait worker --for done"
    type_ lead "subline-terminal capture worker -n 2"
    type_ lead "subline-terminal ls"
    shot commands
    end lead worker
}

# The example harness (examples/harness/): an orchestrator and the members it started in the
# panes beside it, while it hands out the work. What it types into the last member is on its way
# along the border, and what it read of that member is on its way back. A mark takes longer here
# than by default, so that both are on their way at once, and their time is held for the picture.
harness() {
    config <<'TOML'
language = "en"
size = 13
[colors]
theme = "tokyo-night"
[prompt]
theme = "ribbon"
[sessions]
preview_lines = 1
[panes]
master = 0.58
flow_duration = 1500
TOML
    mkdir -p "$t/home/depot/api" "$t/home/depot/cli" "$t/home/depot/docs"
    cp -R "$root/examples" "$t/home/depot/"
    (
        cd "$t/home/depot"
        touch api/route.rs api/store.rs api/wire.rs docs/design.md docs/guide.md docs/install.md docs/testing.md
        touch cli/args.rs cli/help.rs cli/list.rs cli/main.rs cli/send.rs cli/wait.rs
        "$st" new -d lead >/dev/null
    )
    first=lead
    ready lead
    open attach lead
    "$st" send lead $'examples/harness/orchestrator.sh\n'
    until_ wrote lead 'member-3 <- '
    [ "$(echo "flow 0.3" | nc -U "$t/probe")" = ok ] || { echo "harness: the marks are not held" >&2; exit 1; }
    shows '"kind":"typed"' || { echo "harness: no mark on its way" >&2; exit 1; }
    # At once, without the rest `shot` takes first: the last member is still at its work.
    [ "$(echo "png $out/harness.png" | nc -U "$t/probe")" = ok ] || { echo "harness: no frame" >&2; exit 1; }
    echo "$out/harness.png"
    end lead member-1 member-2 member-3
}

for name in "$@"; do
    case $name in
        sessions | panes | commands | harness) "$name" ;;
        *) echo "no figure named $name" >&2; exit 1 ;;
    esac
done
