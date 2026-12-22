#!/usr/bin/env python3
"""The tests a change needs: tools/test.py [LEVEL] [--since REF] [--print] [-- nextest's arguments...]

LEVEL is one of
  changed   what the files changed can break (the default): uncommitted, or since REF with --since
  quick     the modules' tests and the core's: no daemon and no window
  sessions  the daemon and the command line
  window    windows in a headless compositor
  full      all of them

Needs cargo-nextest (in the flake's devShell; on NixOS the script enters it by itself).
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LEVELS = ["quick", "sessions", "window"]

QUICK = {p: f"(package({p}) & (kind(lib) | kind(bin)))" for p in
         ["subline-terminal", "subline-terminal-core", "subline-terminald", "subline-terminal-proto", "subline-terminal-testkit", "subline-terminal-surface", "subline-terminal-gateway"]}
DAEMON, CORE, TERMINAL = QUICK["subline-terminald"], QUICK["subline-terminal-core"], QUICK["subline-terminal"]
SESSIONS, CLI, WINDOW = "binary(sessions)", "binary(cli)", "binary(window)"
SERVE = "binary(serve)"
ALL = ["all()"]

# The first pattern that matches a file says which tests it can break. The terminal's tests run
# the daemon's binary, which cargo's dependencies do not tell.
RULES = [
    # A topic of an integration test alone; what a binary's topics share is the whole binary's.
    (r"crates/(?:daemon|terminal)/tests/(sessions|cli|window)/(?!main\.rs|helpers\.rs|rig\.rs)(\w+)\.rs", lambda m: [f"(binary({m[1]}) & test(/^{m[2]}::/))"]),
    (r"crates/(?:daemon|terminal)/tests/(sessions|cli|window)/", lambda m: [f"binary({m[1]})"]),
    (r"crates/core/src/(?:.*/)?tests(?:\.rs|/)", [CORE]),
    (r"crates/daemon/src/(?:.*/)?tests(?:\.rs|/)", [DAEMON]),
    (r"crates/surface/", [QUICK["subline-terminal-surface"], CORE, TERMINAL, CLI, WINDOW]),
    (r"crates/core/", [CORE, TERMINAL, CLI, WINDOW]),
    (r"crates/gateway/", [QUICK["subline-terminal-gateway"], SERVE]),
    (r"crates/daemon/", [DAEMON, SESSIONS, CLI, WINDOW, SERVE]),
    (r"(?:crates/terminal/examples/design-lab/|tools/design-lab\.)", ["binary(design-lab)"] if sys.platform == "darwin" else []),
    (r"crates/terminal/examples/work-map/", ["binary(work-map)"]),
    (r"crates/terminal/src/cli/", [TERMINAL, CLI, SERVE]),
    (r"crates/terminal/src/platform/linux/", [TERMINAL, WINDOW]),
    (r"crates/terminal/src/platform/macos/", [TERMINAL] + ([WINDOW] if sys.platform == "darwin" else [])),
    (r"crates/terminal/src/platform/windows/", [TERMINAL]),
    (r"crates/terminal/", [TERMINAL, CLI, WINDOW]),
    (r"(?:skills|examples)/", [TERMINAL, CLI]),
    (r"(?:docs|site|tools|\.github|local)/|[^/]*\.md$|LICENSE|\.gitignore$|rustfmt\.toml$", []),
]


def tests_of(path):
    """The filters of the tests that `path` can break: all of them when no rule knows it."""
    for pattern, tests in RULES:
        if m := re.match(pattern, path):
            return tests(m) if callable(tests) else tests
    return ALL


def filter_of(paths):
    """One filter for all the files changed, or None when no test reads them."""
    wanted = list(dict.fromkeys(t for p in paths for t in tests_of(p)))
    if ALL[0] in wanted:
        return ALL[0]
    return " | ".join(t for t in wanted if not any(t != w and t.startswith(f"({w} & ") for w in wanted)) or None


def changed(since):
    def git(*args):
        return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout.split("\0")

    base = git("merge-base", since, "HEAD")[0].strip() if since else "HEAD"
    # A file renamed is both its names.
    files = git("diff", "--name-only", "--no-renames", "-z", base) + git("ls-files", "--others", "--exclude-standard", "-z")
    return sorted({f for f in files if f})


def without_subline():
    """Why the window tests would pass without running, or None. nextest shows nothing a passing test prints."""
    if sys.platform != "linux":
        return "they run on Linux" if os.name == "nt" else "those that need subline run on Linux"
    if given := os.environ.get("SUBLINE"):
        return None if Path(given).is_file() else f"$SUBLINE ({given}) is not a file"
    return None if shutil.which("subline") else "$SUBLINE is not set and there is no subline on PATH"


def main():
    own, rest = sys.argv[1:], []
    if "--" in own:
        at = own.index("--")
        own, rest = own[:at], own[at + 1:]
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("level", nargs="?", default="changed", choices=["changed", *LEVELS, "full"])
    parser.add_argument("--since", metavar="REF", help="with changed: everything since the branch left REF, and what is uncommitted")
    parser.add_argument("--print", action="store_true", help="print the command, and run nothing")
    args = parser.parse_args(own)
    if args.since and args.level != "changed":
        parser.error("--since goes with changed")

    # Always the whole workspace, picked from with a filter: cargo then builds the daemon the
    # terminal's tests run, and does not build the dependencies again for another set of features.
    command = ["cargo", "nextest", "run", "--workspace"]
    windows = args.level in ("window", "full")
    if args.level in LEVELS:
        command += ["--profile", args.level]
    elif args.level == "changed":
        files = changed(args.since)
        wanted = filter_of(files)
        if wanted is None:
            print(f"test.py: no test reads what changed ({len(files)} files)", file=sys.stderr)
            return 0
        command += ["-E", wanted]
        windows = wanted == ALL[0] or WINDOW in wanted
    command += rest
    if Path("/etc/NIXOS").exists() and "IN_NIX_SHELL" not in os.environ:
        command = ["nix", "develop", str(ROOT), "-c", *command]
    elif not args.print and not shutil.which("cargo-nextest"):
        print("test.py: cargo-nextest is not installed (https://nexte.st). `cargo test` runs all the tests without it.", file=sys.stderr)
        return 1
    if windows and (why := without_subline()):
        print(f"test.py: window tests SKIPPED, and counted as passed: {why}", file=sys.stderr)
    print("+ " + " ".join(f"'{w}'" if re.search(r"[^\w./=-]", w) else w for w in command), file=sys.stderr)
    return 0 if args.print else subprocess.run(command, cwd=ROOT).returncode


if __name__ == "__main__":
    sys.exit(main())
